//! Which program views and which edits a file (D35), in `~/.config/filedeck/apps.json`.
//!
//! The desktop knows only one default program per file type. FileDeck keeps two choices of its own,
//! for viewing and for editing, per file kind: `*.md` by extension, or the whole name for files
//! without one (`Makefile`, `.gitignore`). Without a choice the system's default is used. The
//! programs on offer are those installed for the file type (`.desktop` files via GIO). The same
//! scheme as in CodeDeck, so both programs behave alike.

use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

use gio::prelude::*;
use serde::{Deserialize, Serialize};

#[derive(Deserialize, Clone, Copy, PartialEq, Debug)]
#[serde(rename_all = "camelCase")]
pub enum Role {
    View,
    Edit,
}

/// The stored choices: file kind → desktop file id, e.g. `"*.md" → "typora.desktop"`.
#[derive(Serialize, Deserialize, Default)]
struct Stored {
    #[serde(default)]
    view: BTreeMap<String, String>,
    #[serde(default)]
    edit: BTreeMap<String, String>,
}

fn file() -> PathBuf {
    crate::settings::config_file().with_file_name("apps.json")
}

impl Stored {
    fn load() -> Self {
        fs::read(file()).ok().and_then(|bytes| serde_json::from_slice(&bytes).ok()).unwrap_or_default()
    }

    fn of(&mut self, role: Role) -> &mut BTreeMap<String, String> {
        match role {
            Role::View => &mut self.view,
            Role::Edit => &mut self.edit,
        }
    }
}

#[derive(Serialize, Clone)]
pub struct App {
    /// Desktop file id, e.g. `org.gnome.TextEditor.desktop`
    id: String,
    name: String,
    /// Claims exactly this type, not just a broader one such as `text/plain`
    recommended: bool,
    /// Chosen in FileDeck before, for any kind of file
    used: bool,
}

impl App {
    fn of(info: &gio::AppInfo) -> Option<App> {
        Some(App { id: info.id()?.to_string(), name: info.display_name().to_string(), recommended: false, used: false })
    }
}

/// The program for one role and whether the user chose it (else it is the system's default).
#[derive(Serialize)]
pub struct Pick {
    app: Option<App>,
    chosen: bool,
}

#[derive(Serialize)]
pub struct FileApps {
    /// The file kind a choice is remembered for, e.g. `*.md`
    kind: String,
    /// MIME type, e.g. `text/markdown`
    mime: String,
    /// The system's default for the type
    system: Option<App>,
    view: Pick,
    edit: Pick,
    /// Every program installed for the type, the system's default first
    candidates: Vec<App>,
}

/// `*.md` for `README.MD`, the whole name for `Makefile` or `.gitignore`.
fn kind_of(name: &str) -> String {
    match Path::new(name).extension() {
        Some(ext) => format!("*.{}", ext.to_string_lossy().to_lowercase()),
        None => name.to_owned(),
    }
}

/// From the content where there is a local file and the name says little, as the file manager does;
/// a remote file is not here yet, so only its name tells.
fn mime_of(name: &str, local: Option<&Path>) -> String {
    local
        .and_then(|path| {
            gio::File::for_path(path)
                .query_info("standard::content-type", gio::FileQueryInfoFlags::NONE, gio::Cancellable::NONE)
                .ok()
                .and_then(|info| info.content_type())
                .map(|t| t.to_string())
        })
        .unwrap_or_else(|| gio::content_type_guess(Some(name), &[]).0.to_string())
}

fn system_default(mime: &str) -> Option<gio::AppInfo> {
    gio::AppInfo::default_for_type(mime, false)
}

/// A stored choice, as long as the program is still installed.
fn chosen(stored: &mut Stored, role: Role, kind: &str) -> Option<gio::AppInfo> {
    let id = stored.of(role).get(kind)?;
    gio::DesktopAppInfo::new(id).map(|app| app.upcast())
}

pub fn for_file(name: &str, local: Option<&Path>) -> FileApps {
    let kind = kind_of(name);
    let mime = mime_of(name, local);
    let system = system_default(&mime);
    let mut stored = Stored::load();
    let pick = |stored: &mut Stored, role| match chosen(stored, role, &kind) {
        Some(app) => Pick { app: App::of(&app), chosen: true },
        None => Pick { app: system.as_ref().and_then(App::of), chosen: false },
    };
    let view = pick(&mut stored, Role::View);
    let edit = pick(&mut stored, Role::Edit);

    // "All programs" for a source file include every text editor, browser and e-book reader that
    // takes `text/plain`; the ones registered for the type itself are the short list
    let recommended: HashSet<String> =
        gio::AppInfo::recommended_for_type(&mime).iter().filter_map(|app| app.id()).map(|id| id.to_string()).collect();
    let mut candidates: Vec<App> = system.iter().chain(&gio::AppInfo::all_for_type(&mime)).filter_map(App::of).collect();
    let mut seen = HashSet::new();
    candidates.retain(|app| seen.insert(app.id.clone()));
    let used: HashSet<&String> = stored.view.values().chain(stored.edit.values()).collect();
    candidates.iter_mut().for_each(|app| {
        app.recommended = recommended.contains(&app.id);
        app.used = used.contains(&app.id);
    });

    FileApps { kind, mime, system: system.as_ref().and_then(App::of), view, edit, candidates }
}

/// Remembers a program for this kind of file, or forgets the choice (`None`: system default).
pub fn choose(name: &str, role: Role, app: Option<String>) -> Result<(), String> {
    let kind = kind_of(name);
    let mut stored = Stored::load();
    match app {
        Some(id) => {
            gio::DesktopAppInfo::new(&id).ok_or_else(|| format!("{id}: not installed"))?;
            stored.of(role).insert(kind, id)
        }
        None => stored.of(role).remove(&kind),
    };
    let file = file();
    if let Some(dir) = file.parent() {
        fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    fs::write(&file, serde_json::to_vec_pretty(&stored).map_err(|e| e.to_string())?).map_err(|e| e.to_string())
}

/// Opens the file in the program for the role: the chosen one, else the system's default.
/// `Ok(false)`: there is none, the caller falls back to the plain opener.
pub fn open(path: &Path, role: Role) -> Result<bool, String> {
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let app = chosen(&mut Stored::load(), role, &kind_of(&name)).or_else(|| system_default(&mime_of(&name, Some(path))));
    let Some(app) = app else { return Ok(false) };
    app.launch(&[gio::File::for_path(path)], gio::AppLaunchContext::NONE).map(|_| true).map_err(|e| format!("{}: {e}", app.display_name()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kind_by_extension_or_whole_name() {
        assert_eq!(kind_of("README.MD"), "*.md");
        assert_eq!(kind_of("Makefile"), "Makefile");
        assert_eq!(kind_of(".gitignore"), ".gitignore");
        assert_eq!(kind_of("a.tar.gz"), "*.gz");
    }
}
