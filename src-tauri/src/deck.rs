//! Commands for the Deck and the transfers (M5, M6): listing, the basic actions, opening with the
//! default application (D16), jobs. Every provider is made by `Providers` on first use; its status
//! reaches the window as event `source_status`.

use crate::App;
use crate::apps::{self, Role};
use filedeck_core::ask::Resolution;
use filedeck_core::open::{OPENED, ProviderSource};
use filedeck_core::opened::OpenedFile;
use filedeck_core::provider::{Capabilities, StorageProvider};
use filedeck_core::stats::DirStats;
use filedeck_core::transfer::{Endpoint, JobInfo, JobKind, JobRequest};
use filedeck_core::{DeleteMode, Error, ErrorKind, FileEntry, Locator, Progress, SourceId};
use std::path::PathBuf;
use std::sync::Arc;
use tauri::ipc::Channel;
use tauri::{AppHandle, Emitter, State};
use tauri_plugin_opener::OpenerExt;
use tokio_util::sync::CancellationToken;

/// The provider of a source; the first time also starts telling its status to the window.
pub async fn provider(app: &App, handle: &AppHandle, id: &SourceId) -> Result<Arc<dyn StorageProvider>, Error> {
    let p = app.providers.provider(id).await?;
    let first = app.watched.lock().unwrap_or_else(|e| e.into_inner()).insert(id.clone());
    if first {
        let mut status = p.watch_status();
        let (handle, id) = (handle.clone(), id.clone());
        tauri::async_runtime::spawn(async move {
            loop {
                let now = status.borrow_and_update().clone();
                let _ = handle.emit("source_status", serde_json::json!({ "id": id, "status": now }));
                if status.changed().await.is_err() {
                    break;
                }
            }
        });
    }
    Ok(p)
}

#[tauri::command]
pub async fn source_capabilities(app: State<'_, App>, handle: AppHandle, id: SourceId) -> Result<Capabilities, Error> {
    Ok(provider(&app, &handle, &id).await?.capabilities())
}

#[tauri::command]
pub async fn connect_source(app: State<'_, App>, handle: AppHandle, id: SourceId) -> Result<(), Error> {
    provider(&app, &handle, &id).await?.connect().await
}

/// Where a source starts: its own start folder (`sources.toml`) or the provider's.
#[tauri::command]
pub async fn source_root(app: State<'_, App>, handle: AppHandle, id: SourceId) -> Result<Locator, Error> {
    if let Some(start) = app.sources.list().into_iter().find(|s| s.id == id).and_then(|s| s.start) {
        return Ok(Locator::new(start));
    }
    provider(&app, &handle, &id).await?.root().await
}

/// The entries of `dir`, batch by batch through `batches`.
#[tauri::command]
pub async fn list_dir(
    app: State<'_, App>,
    handle: AppHandle,
    id: SourceId,
    dir: Locator,
    batches: Channel<Vec<FileEntry>>,
) -> Result<(), Error> {
    use futures::StreamExt;
    let p = provider(&app, &handle, &id).await?;
    let mut stream = p.list(&dir);
    while let Some(batch) = stream.next().await {
        if batches.send(batch?).is_err() {
            break; // the window navigated on
        }
    }
    Ok(())
}

#[tauri::command]
pub async fn stat_entry(app: State<'_, App>, handle: AppHandle, id: SourceId, at: Locator) -> Result<FileEntry, Error> {
    provider(&app, &handle, &id).await?.stat(&at).await
}

fn changed(handle: &AppHandle, id: &SourceId, dir: Option<Locator>) {
    if let Some(dir) = dir {
        let _ = handle.emit("dir_changed", serde_json::json!({ "source": id, "dir": dir }));
    }
}

#[tauri::command]
pub async fn make_folder(app: State<'_, App>, handle: AppHandle, id: SourceId, parent: Locator, name: String) -> Result<FileEntry, Error> {
    let entry = provider(&app, &handle, &id).await?.mkdir(&parent, &name).await?;
    changed(&handle, &id, Some(parent));
    Ok(entry)
}

#[tauri::command]
pub async fn make_file(app: State<'_, App>, handle: AppHandle, id: SourceId, parent: Locator, name: String) -> Result<FileEntry, Error> {
    let entry = provider(&app, &handle, &id).await?.create_file(&parent, &name).await?;
    changed(&handle, &id, Some(parent));
    Ok(entry)
}

#[tauri::command]
pub async fn rename_entry(app: State<'_, App>, handle: AppHandle, id: SourceId, at: Locator, name: String) -> Result<(), Error> {
    provider(&app, &handle, &id).await?.rename(&at, &name).await?;
    changed(&handle, &id, at.parent());
    Ok(())
}

/// Deletes one after the other; stops at the first error (the rest stays).
#[tauri::command]
pub async fn delete_entries(
    app: State<'_, App>,
    handle: AppHandle,
    id: SourceId,
    items: Vec<Locator>,
    mode: DeleteMode,
) -> Result<(), Error> {
    let p = provider(&app, &handle, &id).await?;
    for at in &items {
        let r = p.delete(at, mode).await;
        changed(&handle, &id, at.parent());
        r?;
    }
    Ok(())
}

/// How far the copy of a remote file for "open with" is.
#[derive(Clone, serde::Serialize)]
pub struct FetchProgress {
    done: u64,
    total: Option<u64>,
}

/// Opens a file in the program for `role` (D35). A remote file is copied into the cache first
/// (D16); returns whether it was such a copy. Viewing is a plain copy; an edited one is watched, so
/// the window can offer "changed – upload?". The copy reports through `progress` and stops with
/// `open_entry_cancel`; `job` is the window's number for this run.
#[tauri::command]
pub async fn open_entry(
    app: State<'_, App>,
    handle: AppHandle,
    id: SourceId,
    at: Locator,
    role: Role,
    job: u64,
    progress: Channel<FetchProgress>,
) -> Result<bool, Error> {
    let p = provider(&app, &handle, &id).await?;
    let open = |path: PathBuf| {
        let handle = handle.clone();
        async move {
            let failed = |m: String| Error::new(ErrorKind::Unsupported, m).hint("No application opens this file.", &[]);
            let by_role = tokio::task::spawn_blocking({
                let path = path.clone();
                move || apps::open(&path, role)
            })
            .await
            .map_err(|e| failed(e.to_string()))?
            .map_err(failed)?;
            if !by_role {
                handle.opener().open_path(path.to_string_lossy(), None::<&str>).map_err(|e| failed(e.to_string()))?;
            }
            Ok::<(), Error>(())
        }
    };
    if p.capabilities().local_paths {
        open(PathBuf::from(at.as_str())).await?;
        return Ok(false);
    }
    let key = format!("{id}|{at}");
    // A copy with a change not uploaded yet is the user's work: never fetch over it, open it
    if let Some(f) = app.opened.get(&key)
        && f.changed
    {
        open(f.local).await?;
        return Ok(true);
    }
    let entry = p.stat(&at).await?;
    let local = app.opened.place(&id, &at, &entry.name)?;
    let token = CancellationToken::new();
    app.fetches.lock().unwrap_or_else(|e| e.into_inner()).insert(job, token.clone());
    // A download reports after every chunk; the window needs a few updates a second, not thousands
    let last = std::sync::Mutex::new(None::<std::time::Instant>);
    let size = entry.size;
    let report: Progress = Arc::new(move |done, total| {
        let mut last = last.lock().unwrap_or_else(|e| e.into_inner());
        if last.is_some_and(|t| t.elapsed() < std::time::Duration::from_millis(120)) {
            return;
        }
        *last = Some(std::time::Instant::now());
        drop(progress.send(FetchProgress { done, total: total.or(size) }));
    });
    let got = p.download(&at, &local, report, token).await;
    app.fetches.lock().unwrap_or_else(|e| e.into_inner()).remove(&job);
    got?;
    if role == Role::Edit {
        app.opened.watch(OpenedFile {
            key,
            source: id.clone(),
            locator: at.clone(),
            name: entry.name.clone(),
            local: local.clone(),
            remote_modified: entry.modified,
            changed: false,
        })?;
    }
    open(local).await?;
    Ok(true)
}

/// The programs for a file kind: `path` is given for local files, so the content can tell the type.
#[tauri::command]
pub async fn file_apps(name: String, path: Option<String>) -> Result<apps::FileApps, Error> {
    tokio::task::spawn_blocking(move || apps::for_file(&name, path.as_deref().map(std::path::Path::new)))
        .await
        .map_err(|e| Error::new(ErrorKind::Io, e.to_string()))
}

#[tauri::command]
pub async fn choose_file_app(name: String, role: Role, app: Option<String>) -> Result<(), Error> {
    tokio::task::spawn_blocking(move || apps::choose(&name, role, app))
        .await
        .map_err(|e| Error::new(ErrorKind::Io, e.to_string()))?
        .map_err(|e| Error::new(ErrorKind::Io, e))
}

#[tauri::command]
pub fn open_entry_cancel(app: State<'_, App>, job: u64) {
    if let Some(token) = app.fetches.lock().unwrap_or_else(|e| e.into_inner()).remove(&job) {
        token.cancel();
    }
}

/// Shows a folder in the system's file manager; for sources whose locators are local paths.
#[tauri::command]
pub async fn open_in_file_manager(app: State<'_, App>, handle: AppHandle, id: SourceId, dir: Locator) -> Result<(), Error> {
    if !provider(&app, &handle, &id).await?.capabilities().local_paths {
        return Err(Error::unsupported("a file manager for this source"));
    }
    handle
        .opener()
        .open_path(dir.as_str(), None::<&str>)
        .map_err(|e| Error::new(ErrorKind::Unsupported, e.to_string()).hint("No file manager opens this folder.", &[]))
}

/// "Terminal here": a terminal window with a shell in `dir` (over ssh for a server). The terminal is
/// the one from the settings, else found (filedeck_core::terminal).
#[tauri::command]
pub async fn open_terminal(app: State<'_, App>, handle: AppHandle, id: SourceId, dir: Locator) -> Result<(), Error> {
    let shell = provider(&app, &handle, &id).await?.shell_at(&dir).ok_or_else(|| Error::unsupported("a terminal for this source"))?;
    let choice = app.config.all().get("terminal").and_then(|v| v.as_str()).map(str::to_owned);
    // Looking through PATH and starting a process: off the async threads
    tauri::async_runtime::spawn_blocking(move || filedeck_core::terminal::launch(choice.as_deref(), &shell))
        .await
        .map_err(|e| Error::new(ErrorKind::Io, e.to_string()))?
}

/// Folder statistics: the counts so far through `progress`, the whole result at the end. `job` is the
/// window's number for this run, for `dir_stats_cancel`.
#[tauri::command]
pub async fn dir_stats(
    app: State<'_, App>,
    handle: AppHandle,
    id: SourceId,
    dir: Locator,
    job: u64,
    progress: Channel<DirStats>,
) -> Result<DirStats, Error> {
    let p = provider(&app, &handle, &id).await?;
    let token = CancellationToken::new();
    app.stats.lock().unwrap_or_else(|e| e.into_inner()).insert(job, token.clone());
    let result = filedeck_core::stats::scan(&*p, &dir, |s| drop(progress.send(s.clone())), token).await;
    app.stats.lock().unwrap_or_else(|e| e.into_inner()).remove(&job);
    result
}

#[tauri::command]
pub fn dir_stats_cancel(app: State<'_, App>, job: u64) {
    if let Some(token) = app.stats.lock().unwrap_or_else(|e| e.into_inner()).remove(&job) {
        token.cancel();
    }
}

/// "Changed – upload?": a job back to where the file came from. Overwrites without asking unless
/// the remote file changed since it was opened; then the conflict dialog asks.
#[tauri::command]
pub async fn upload_opened(app: State<'_, App>, handle: AppHandle, key: String) -> Result<u64, Error> {
    let f = app.opened.get(&key).ok_or_else(|| Error::new(ErrorKind::NotFound, key.clone()))?;
    let p = provider(&app, &handle, &f.source).await?;
    let now = p.stat(&f.locator).await.ok().and_then(|e| e.modified);
    let untouched = now == f.remote_modified;
    let dir = f.locator.parent().ok_or_else(|| Error::new(ErrorKind::InvalidName, "no folder"))?;
    let id = app.engine.submit(JobRequest {
        kind: JobKind::Copy,
        items: vec![Endpoint { source: SourceId::new(OPENED), locator: Locator::new(f.local.to_string_lossy()) }],
        target: Endpoint { source: f.source.clone(), locator: dir },
        on_conflict: untouched.then_some(Resolution::Overwrite),
    });
    let engine = app.engine.clone();
    let opened = app.opened.clone();
    let p2 = p.clone();
    tauri::async_runtime::spawn(async move {
        let info = engine.wait(id).await;
        if matches!(info.state, filedeck_core::transfer::JobState::Done) {
            opened.settle(&key, p2.stat(&f.locator).await.ok().and_then(|e| e.modified));
        }
    });
    Ok(id)
}

/// "Keep only here": no upload, watch for the next change.
#[tauri::command]
pub fn keep_opened(app: State<'_, App>, key: String) {
    let modified = app.opened.get(&key).and_then(|f| f.remote_modified);
    app.opened.settle(&key, modified);
}

#[tauri::command]
pub fn opened_changed(app: State<'_, App>) -> Vec<OpenedFile> {
    app.opened.changed()
}

#[tauri::command]
pub fn transfer(app: State<'_, App>, request: JobRequest) -> u64 {
    app.engine.submit(request)
}

#[tauri::command]
pub fn cancel_job(app: State<'_, App>, id: u64) {
    app.engine.cancel(id)
}

#[tauri::command]
pub fn retry_job(app: State<'_, App>, id: u64) -> Result<(), Error> {
    app.engine.retry(id)
}

#[tauri::command]
pub fn jobs(app: State<'_, App>) -> Vec<JobInfo> {
    app.engine.jobs()
}

#[tauri::command]
pub fn clear_jobs(app: State<'_, App>) {
    app.engine.clear_finished()
}
