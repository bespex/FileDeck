//! What FileDeck keeps about sources (docs/einrichtung.md, section 4). `sources.toml` holds only what
//! the user changed: names, hidden, start folders, order, "Allow shell commands" (D7), and the servers
//! made in FileDeck, and the targets (folders things are often copied or moved to, D48, hideable D49). Discovered hosts are read anew on every start; ~/.ssh/config stays the one truth
//! for their data (D6). `seen.json` in the state folder remembers which sources the user has seen, so
//! new ones get their mark "new".

use crate::error::{Error, ErrorKind, Result};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

fn is_false(b: &bool) -> bool {
    !*b
}

/// Changes to one source, discovered or own.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Override {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(skip_serializing_if = "is_false")]
    pub hidden: bool,
    /// Shown although FileDeck hides it by itself (a Git host, D17).
    #[serde(skip_serializing_if = "is_false")]
    pub shown: bool,
    /// Start folder instead of the source's own (home, /my-files).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub start: Option<String>,
    /// D7: shell commands allowed on this host.
    #[serde(skip_serializing_if = "is_false")]
    pub shell: bool,
}

impl Override {
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }
}

/// A server made in FileDeck, not in ~/.ssh/config. No secrets, ever.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct OwnServer {
    pub name: String,
    pub hostname: String,
    #[serde(default = "ssh_port")]
    pub port: u16,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub user: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub identity_file: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub proxy_jump: Option<String>,
}

fn ssh_port() -> u16 {
    22
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct SourcesFile {
    /// Order in the source bar, by source id; sources not named keep their place behind.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub order: Vec<String>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub source: BTreeMap<String, Override>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub own: BTreeMap<String, OwnServer>,
    /// Targets in the user's order (D48). Last: TOML puts arrays of tables after the plain keys.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub target: Vec<Target>,
}

/// A folder on a source that is often the target of a copy or move, like a document inbox (D48).
/// It only points at the source: how to reach it stays with the source.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Target {
    pub source: String,
    pub path: String,
    /// The user's name for it; without one the folder's name shows.
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub name: Option<String>,
    /// Out of the source bar and the menus, until "Show hidden" (like a hidden source).
    #[serde(skip_serializing_if = "is_false", default)]
    pub hidden: bool,
}

/// Writes `text` beside `path` and moves it into place: a crash never leaves half a file.
fn write_atomic(path: &Path, text: &str) -> Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let part = path.with_extension("filedeck-part");
    std::fs::write(&part, text)?;
    std::fs::rename(&part, path)?;
    Ok(())
}

impl SourcesFile {
    /// A missing file is empty. A file that cannot be read is an error: saving over it would lose
    /// what the user wrote.
    pub fn load(path: &Path) -> Result<Self> {
        match std::fs::read_to_string(path) {
            Ok(text) => toml::from_str(&text).map_err(|e| {
                Error::new(ErrorKind::Protocol, format!("{}: {e}", path.display())).hint(
                    "“{path}” has an error and is not changed by FileDeck until it is fixed.",
                    &[("path", &path.display().to_string())],
                )
            }),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),
            Err(e) => Err(e.into()),
        }
    }

    pub fn save(&self, path: &Path) -> Result<()> {
        let text = toml::to_string_pretty(self).map_err(|e| Error::new(ErrorKind::Protocol, e.to_string()))?;
        let head = "# FileDeck: your changes to sources. Hosts from ~/.ssh/config are read from there.\n\n";
        write_atomic(path, &format!("{head}{text}"))
    }

    pub fn shell_allowed(&self, id: &str) -> bool {
        self.source.get(id).is_some_and(|o| o.shell)
    }
}

/// Which sources the user has seen.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Seen {
    /// False until the user took over the source bar once (welcome window): until then everything is new.
    pub initialized: bool,
    pub ids: BTreeSet<String>,
}

impl Seen {
    pub fn load(path: &Path) -> Self {
        std::fs::read_to_string(path).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
    }

    pub fn save(&self, path: &Path) -> Result<()> {
        write_atomic(path, &serde_json::to_string_pretty(self).map_err(|e| Error::new(ErrorKind::Protocol, e.to_string()))?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip_keeps_only_changes() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("sources.toml");
        assert_eq!(SourcesFile::load(&path).unwrap(), SourcesFile::default());
        let mut f = SourcesFile { order: vec!["ssh:box".into(), "local:home".into()], ..Default::default() };
        f.source.insert("ssh:box".into(), Override { shell: true, start: Some("/srv".into()), ..Default::default() });
        f.own.insert(
            "ssh-own:1".into(),
            OwnServer {
                name: "Storage".into(),
                hostname: "u1.your-storagebox.de".into(),
                port: 23,
                user: Some("u1".into()),
                identity_file: None,
                proxy_jump: None,
            },
        );
        f.target.push(Target { source: "ssh:box".into(), path: "/srv/inbox".into(), name: Some("Inbox".into()), hidden: true });
        f.target.push(Target { source: "local:home".into(), path: "/home/kai/Scans".into(), name: None, hidden: false });
        f.save(&path).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        // Only what was set: one hidden target, no hidden source, no empty identity file
        assert_eq!(text.matches("hidden").count(), 1, "{text}");
        assert!(!text.contains("identity_file"), "{text}");
        assert_eq!(SourcesFile::load(&path).unwrap(), f);
        std::fs::write(&path, "order = [").unwrap();
        assert!(SourcesFile::load(&path).is_err(), "a broken file is not taken as empty");
    }
}
