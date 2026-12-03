//! The Tauri side of FileDeck: thin, it only translates between the window and `filedeck-core`
//! (docs/architektur.md, section 7).

mod apps;
mod clipboard;
mod deck;
mod settings;

use filedeck_core::ask::{Answer, AskHub, Resolution};
use filedeck_core::config::{Override, OwnServer, Target};
use filedeck_core::discovery::ssh_config::{self, BlockPreview, HostBlock};
use filedeck_core::discovery::ssh_input::{self, ParsedInput};
use filedeck_core::open::Providers;
use filedeck_core::opened::Opened;
use filedeck_core::paths::Paths;
use filedeck_core::provider::StorageProvider;
use filedeck_core::provider::proton::ProtonProvider;
use filedeck_core::provider::sftp::diagnose::{self, DiagnoseOptions, StepReport};
use filedeck_core::provider::sftp::keys::{self, KeyReport};
use filedeck_core::provider::sftp::keysetup::{self, KeySetupPlan, KeySetupTexts};
use filedeck_core::provider::sftp::{SshTarget, TargetSpec};
use filedeck_core::secrets::SecretCache;
use filedeck_core::sources::{Registry, SourceInfo};
use filedeck_core::transfer::{Engine, Event};
use filedeck_core::{Error, ErrorKind, SourceId, SourceStatus};
use secrecy::SecretString;
use serde::Deserialize;
use serde_json::{Map, Value};
use settings::Store;
use std::sync::Arc;
use tauri::ipc::Channel;
use tauri::{Emitter, Manager, State};
use tokio_util::sync::CancellationToken;

pub(crate) struct App {
    config: Store,
    state: Store,
    asks: Arc<AskHub>,
    secrets: Arc<SecretCache>,
    sources: Arc<Registry>,
    paths: Paths,
    /// A running `auth login`, to cancel it.
    login: std::sync::Mutex<Option<CancellationToken>>,
    providers: Arc<Providers>,
    engine: Engine,
    opened: Arc<Opened>,
    /// Sources whose status the window already follows.
    watched: std::sync::Mutex<std::collections::HashSet<SourceId>>,
    /// Running folder statistics by the window's number for them, to stop them.
    stats: std::sync::Mutex<std::collections::HashMap<u64, CancellationToken>>,
    /// Running downloads for "open with" by the window's number for them, to stop them.
    fetches: std::sync::Mutex<std::collections::HashMap<u64, CancellationToken>>,
}

#[tauri::command]
fn settings(app: State<'_, App>) -> Map<String, Value> {
    app.config.all()
}

#[tauri::command]
fn set_setting(app: State<'_, App>, key: String, value: Value) -> Result<(), String> {
    app.config.set(&key, value)
}

#[tauri::command]
fn ui_state(app: State<'_, App>) -> Map<String, Value> {
    app.state.all()
}

#[tauri::command]
fn set_ui_state(app: State<'_, App>, key: String, value: Value) -> Result<(), String> {
    app.state.set(&key, value)
}

/// The answer to a question from the core (event `ask`). Secrets arrive as plain strings over IPC
/// and become `SecretString` at once.
#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
enum AnswerIn {
    Yes,
    No,
    Secret {
        value: String,
    },
    Responses {
        values: Vec<String>,
    },
    #[serde(rename_all = "camelCase")]
    Resolve {
        resolution: Resolution,
        for_all: bool,
    },
    Cancel,
}

/// F12 in a development build: the web inspector (the window has no right-click menu of its own).
/// A release build has none.
#[tauri::command]
fn toggle_devtools(window: tauri::WebviewWindow) {
    #[cfg(debug_assertions)]
    if window.is_devtools_open() {
        window.close_devtools();
    } else {
        window.open_devtools();
    }
    #[cfg(not(debug_assertions))]
    let _ = window;
}

#[tauri::command]
fn answer(app: State<'_, App>, id: u64, answer: AnswerIn) -> bool {
    let answer = match answer {
        AnswerIn::Yes => Answer::Yes,
        AnswerIn::No => Answer::No,
        AnswerIn::Secret { value } => Answer::Secret(SecretString::from(value)),
        AnswerIn::Responses { values } => Answer::Responses(values.into_iter().map(SecretString::from).collect()),
        AnswerIn::Resolve { resolution, for_all } => Answer::Resolve { resolution, for_all },
        AnswerIn::Cancel => Answer::Cancel,
    };
    app.asks.answer(id, answer)
}

// ---- Sources (M3) ----

#[tauri::command]
fn sources(app: State<'_, App>) -> Vec<SourceInfo> {
    app.sources.list()
}

/// The user saw these sources; without ids: took over the whole source list (welcome window).
#[tauri::command]
fn mark_seen(app: State<'_, App>, ids: Option<Vec<SourceId>>) -> Result<(), Error> {
    app.sources.mark_seen(ids.as_deref())
}

#[tauri::command]
async fn set_source_override(app: State<'_, App>, id: SourceId, change: Map<String, Value>) -> Result<(), Error> {
    // Only the fields sent change; the rest of what the user set stays
    let mut current = serde_json::to_value(app.sources.override_of(&id)).unwrap_or_default();
    // A new name or hiding needs no new connection; dropping it would only cost a reconnect
    let fresh = change.contains_key("shell") || change.contains_key("start");
    if let Value::Object(fields) = &mut current {
        for (k, v) in change {
            fields.insert(k, v);
        }
    }
    let merged: Override = serde_json::from_value(current).map_err(|e| Error::new(ErrorKind::Protocol, e.to_string()))?;
    app.sources.set_override(&id, merged)?;
    // "Allow shell commands" and the start folder take effect with a fresh provider
    if fresh {
        app.providers.forget(&id).await;
        app.watched.lock().unwrap_or_else(|p| p.into_inner()).remove(&id);
    }
    Ok(())
}

#[tauri::command]
fn set_source_order(app: State<'_, App>, ids: Vec<SourceId>) -> Result<(), Error> {
    app.sources.set_order(&ids)
}

/// The targets (D48), in the user's order.
#[tauri::command]
fn targets(app: State<'_, App>) -> Vec<Target> {
    app.sources.targets()
}

#[tauri::command]
fn set_targets(app: State<'_, App>, targets: Vec<Target>) -> Result<(), Error> {
    app.sources.set_targets(targets)
}

#[tauri::command]
fn add_server(app: State<'_, App>, server: OwnServer) -> Result<SourceId, Error> {
    app.sources.add_own(server)
}

#[tauri::command]
fn remove_source(app: State<'_, App>, id: SourceId) -> Result<(), Error> {
    app.sources.remove(&id)
}

/// The cheap test at start (D10); every result comes as event `source_reach` { id, reach }.
#[tauri::command]
async fn check_reachability(app: State<'_, App>, window: tauri::Window) -> Result<(), Error> {
    app.sources
        .reachability(|id, reach| {
            let _ = window.emit("source_reach", serde_json::json!({ "id": id, "reach": reach }));
        })
        .await;
    Ok(())
}

async fn target_of(app: &App, id: &SourceId) -> Result<SshTarget, Error> {
    match app.sources.target(id).await?.0 {
        TargetSpec::Alias(alias) => SshTarget::resolve(&alias).await,
        TargetSpec::Fixed(t) => Ok(*t),
    }
}

#[tauri::command]
async fn check_keys(app: State<'_, App>, id: SourceId) -> Result<KeyReport, Error> {
    Ok(keys::check(&target_of(&app, &id).await?).await)
}

/// What the connection assistant's field understood.
#[tauri::command]
fn parse_connection_input(app: State<'_, App>, text: String) -> Option<ParsedInput> {
    let configured: Vec<String> = ssh_config::read(&app.paths.ssh_config, &app.paths.home).hosts.into_iter().map(|h| h.alias).collect();
    ssh_input::parse(&text, &configured)
}

/// What to diagnose: a source in the source bar, or what was typed into the assistant.
#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
enum DiagnoseTarget {
    Source {
        id: SourceId,
    },
    #[serde(rename_all = "camelCase")]
    Input {
        name: String,
        input: ParsedInput,
    },
}

/// The host behind a diagnosis target, and its alias where the ssh-config knows it.
async fn resolve_target(app: &App, target: DiagnoseTarget) -> Result<(SourceId, SshTarget, Option<String>), Error> {
    match target {
        DiagnoseTarget::Source { id } => match app.sources.target(&id).await?.0 {
            TargetSpec::Alias(alias) => Ok((id, SshTarget::resolve(&alias).await?, Some(alias))),
            TargetSpec::Fixed(t) => Ok((id, *t, None)),
        },
        DiagnoseTarget::Input { name, input } => match &input.alias {
            Some(alias) => Ok((SourceId::new(format!("ssh-new:{name}")), SshTarget::resolve(alias).await?, Some(alias.clone()))),
            None => {
                let t = SshTarget::from_parts(
                    &name,
                    &input.host,
                    input.port,
                    input.user.as_deref(),
                    input.identity_file.as_deref(),
                    input.proxy_jump.as_deref(),
                )
                .await?;
                Ok((SourceId::new(format!("ssh-new:{name}")), t, None))
            }
        },
    }
}

/// The diagnosis chain; every step comes through `steps` as it starts and ends.
#[tauri::command]
async fn diagnose(
    app: State<'_, App>,
    target: DiagnoseTarget,
    write_test: bool,
    check_shell: bool,
    steps: Channel<StepReport>,
) -> Result<bool, Error> {
    let (id, t, _) = resolve_target(&app, target).await?;
    let report = move |r: StepReport| {
        let _ = steps.send(r);
    };
    let options = DiagnoseOptions { write_test, check_shell };
    Ok(diagnose::diagnose(&id, &t, app.asks.clone(), &app.secrets, options, &report).await)
}

/// "Set up a key" (D37): what the run in the terminal will do, for the panel to show first.
#[tauri::command]
async fn key_setup_plan(app: State<'_, App>, target: DiagnoseTarget, name: String) -> Result<KeySetupPlan, Error> {
    let (_, t, alias) = resolve_target(&app, target).await?;
    Ok(keysetup::plan(&t, alias.as_deref(), &name, &app.paths.home))
}

/// Starts the run in a terminal; returns its job, whose step `key_setup_state` tells.
#[tauri::command]
async fn key_setup_start(app: State<'_, App>, target: DiagnoseTarget, name: String, texts: KeySetupTexts) -> Result<String, Error> {
    let (_, t, alias) = resolve_target(&app, target).await?;
    let plan = keysetup::plan(&t, alias.as_deref(), &name, &app.paths.home);
    let dir = terminal_dir(&app);
    std::fs::create_dir_all(&dir)?;
    // Status files of earlier runs (the scripts remove themselves): gone after a day
    if let Ok(old) = std::fs::read_dir(&dir) {
        let day = std::time::Duration::from_secs(86_400);
        for f in old.flatten() {
            if f.metadata().and_then(|m| m.modified()).is_ok_and(|t| t.elapsed().is_ok_and(|e| e > day)) {
                let _ = std::fs::remove_file(f.path());
            }
        }
    }
    // A name of its own for the script and status file: the time in nanoseconds is enough here
    let job = format!("k{}", std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0));
    let status = dir.join(format!("{job}.status"));
    let script = dir.join(format!("{job}.sh"));
    // Written before the terminal starts: "waiting" until the script runs
    std::fs::write(&status, "waiting")?;
    std::fs::write(&script, keysetup::script(&t, alias.as_deref(), &plan, &texts, &status))?;
    let shell =
        filedeck_core::provider::ShellAt { cwd: Some(app.paths.home.clone()), command: vec!["sh".into(), script.display().to_string()] };
    let choice = app.config.all().get("terminal").and_then(|v| v.as_str()).map(str::to_owned);
    tauri::async_runtime::spawn_blocking(move || filedeck_core::terminal::launch(choice.as_deref(), &shell))
        .await
        .map_err(|e| Error::new(ErrorKind::Io, e.to_string()))??;
    Ok(job)
}

/// Where the run is: `waiting`, `keygen`, `copy`, `agent`, `done` or `failed:<step>`.
#[tauri::command]
fn key_setup_state(app: State<'_, App>, job: String) -> Result<String, Error> {
    if !job.chars().all(|c| c.is_ascii_alphanumeric()) {
        return Err(Error::new(ErrorKind::InvalidName, job));
    }
    Ok(std::fs::read_to_string(terminal_dir(&app).join(format!("{job}.status"))).unwrap_or_default())
}

/// Scripts and status files of runs in a terminal (key setup), in FileDeck's cache.
fn terminal_dir(app: &App) -> std::path::PathBuf {
    app.paths.cache_dir.join("terminal")
}

/// Changes an own server; it reconnects with the new data.
#[tauri::command]
async fn update_server(app: State<'_, App>, id: SourceId, server: OwnServer) -> Result<(), Error> {
    app.sources.update_own(&id, server)?;
    app.providers.forget(&id).await;
    app.watched.lock().unwrap_or_else(|p| p.into_inner()).remove(&id);
    Ok(())
}

#[tauri::command]
fn ssh_config_preview(app: State<'_, App>, block: HostBlock) -> Result<BlockPreview, Error> {
    ssh_config::preview(&app.paths.ssh_config, &app.paths.home, &block)
}

/// Adds the host to ~/.ssh/config (D6); returns the backup's path.
#[tauri::command]
async fn ssh_config_append(app: State<'_, App>, block: HostBlock) -> Result<Option<String>, Error> {
    let backup = ssh_config::append(&app.paths.ssh_config, &app.paths.home, &block).await?;
    app.sources.rescan();
    Ok(backup.map(|p| p.display().to_string()))
}

// ---- Proton Drive (M4) ----

/// Where the CLI is and whether it is signed in: `cli` null means none found.
#[derive(serde::Serialize)]
struct ProtonState {
    cli: Option<String>,
    status: SourceStatus,
}

#[tauri::command]
async fn proton_status(app: State<'_, App>) -> Result<ProtonState, Error> {
    let Some(cli) = app.sources.proton_cli() else {
        return Ok(ProtonState { cli: None, status: SourceStatus::NotConnected });
    };
    let p = ProtonProvider::new(SourceId::new("proton:default"), cli.clone());
    let _ = p.connect().await;
    Ok(ProtonState { cli: Some(cli.display().to_string()), status: p.status() })
}

/// `auth login`: the CLI opens the browser; its lines come through `lines` (a link for another
/// device, hints). Ends when the sign-in is done, failed or was cancelled.
#[tauri::command]
async fn proton_login(app: State<'_, App>, lines: Channel<String>) -> Result<(), Error> {
    let cli = app.sources.proton_cli().ok_or_else(|| Error::new(ErrorKind::Unsupported, "no proton-drive CLI"))?;
    let cancel = CancellationToken::new();
    if let Some(old) = app.login.lock().unwrap_or_else(|p| p.into_inner()).replace(cancel.clone()) {
        old.cancel();
    }
    let p = ProtonProvider::new(SourceId::new("proton:default"), cli);
    p.cli()
        .login(
            |line| {
                let _ = lines.send(line);
            },
            &cancel,
        )
        .await
}

#[tauri::command]
fn proton_login_cancel(app: State<'_, App>) {
    if let Some(c) = app.login.lock().unwrap_or_else(|p| p.into_inner()).take() {
        c.cancel();
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .setup(|app| {
            let handle = app.handle().clone();
            let asks = Arc::new(AskHub::new(move |request| {
                let _ = handle.emit("ask", request);
            }));
            let paths = Paths::from_env();
            let sources = Registry::new(paths.clone());
            // Watching and telling the window: inside Tauri's runtime
            let watched = sources.clone();
            let emitter = app.handle().clone();
            tauri::async_runtime::spawn(async move {
                if let Err(e) = watched.watch() {
                    tracing::warn!("cannot watch the sources: {e}");
                }
                let mut changes = watched.subscribe();
                while changes.changed().await.is_ok() {
                    let list = changes.borrow_and_update().clone();
                    let _ = emitter.emit("sources_changed", list);
                }
            });
            // Targets change by the window or by an edit of sources.toml
            let mut targets = sources.subscribe_targets();
            let emitter = app.handle().clone();
            tauri::async_runtime::spawn(async move {
                while targets.changed().await.is_ok() {
                    let list = targets.borrow_and_update().clone();
                    let _ = emitter.emit("targets_changed", list);
                }
            });
            let secrets = Arc::new(SecretCache::new());
            let providers = Arc::new(Providers::new(sources.clone(), asks.clone(), secrets.clone(), paths.open_dir()));
            let events = app.handle().clone();
            // setup() runs outside the runtime: hand the engine Tauri's own
            let runtime = tauri::async_runtime::handle().inner().clone();
            let engine = Engine::new(providers.clone(), asks.clone(), paths.bridge_dir(), runtime, move |event| {
                let _ = match &event {
                    Event::Job { job } => events.emit("job_updated", job),
                    Event::DirChanged { .. } => events.emit("dir_changed", &event),
                };
            });
            let changes = app.handle().clone();
            let opened = Arc::new(Opened::new(paths.open_dir(), move |f| {
                let _ = changes.emit("opened_changed", f);
            })?);
            app.manage(App {
                config: Store::open(settings::config_file()),
                state: Store::open(settings::state_file()),
                asks,
                secrets,
                sources,
                paths,
                login: std::sync::Mutex::new(None),
                providers,
                engine,
                opened,
                watched: std::sync::Mutex::new(std::collections::HashSet::new()),
                stats: std::sync::Mutex::new(std::collections::HashMap::new()),
                fetches: std::sync::Mutex::new(std::collections::HashMap::new()),
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            settings,
            set_setting,
            ui_state,
            set_ui_state,
            answer,
            toggle_devtools,
            sources,
            mark_seen,
            set_source_override,
            set_source_order,
            targets,
            set_targets,
            add_server,
            remove_source,
            check_reachability,
            check_keys,
            parse_connection_input,
            diagnose,
            key_setup_plan,
            key_setup_start,
            key_setup_state,
            update_server,
            ssh_config_preview,
            ssh_config_append,
            proton_status,
            proton_login,
            proton_login_cancel,
            clipboard::clipboard_set,
            clipboard::clipboard_read,
            deck::source_capabilities,
            deck::connect_source,
            deck::source_root,
            deck::list_dir,
            deck::stat_entry,
            deck::make_folder,
            deck::make_file,
            deck::open_in_file_manager,
            deck::open_terminal,
            deck::dir_stats,
            deck::dir_stats_cancel,
            deck::open_entry_cancel,
            deck::rename_entry,
            deck::delete_entries,
            deck::open_entry,
            deck::file_apps,
            deck::choose_file_app,
            deck::upload_opened,
            deck::keep_opened,
            deck::opened_changed,
            deck::transfer,
            deck::cancel_job,
            deck::retry_job,
            deck::jobs,
            deck::clear_jobs
        ])
        .build(tauri::generate_context!())
        .expect("error while building FileDeck")
        .run(|handle, event| {
            // Copies of opened remote files go, unless they hold a change not uploaded (D16)
            if let tauri::RunEvent::Exit = event {
                handle.state::<App>().opened.tidy();
            }
        });
}
