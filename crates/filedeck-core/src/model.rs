//! The data model shared by every provider (docs/architektur.md, section 2).

use crate::error::Error;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::fmt;
use std::sync::Arc;

/// A source in the source bar: `local:home`, `ssh:<alias>`, `ssh-own:<uuid>`, `proton:default`.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct SourceId(pub String);

impl SourceId {
    pub fn new(id: impl Into<String>) -> Self {
        Self(id.into())
    }
}

impl fmt::Display for SourceId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// How a provider addresses a node. For local and SFTP sources it is the absolute POSIX path; Proton
/// may put a node's UID where its name cannot be read. Only the provider interprets it.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Locator(pub String);

impl Locator {
    pub fn new(path: impl Into<String>) -> Self {
        Self(path.into())
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// The child `name` of this directory.
    pub fn join(&self, name: &str) -> Locator {
        if self.0.ends_with('/') { Locator(format!("{}{name}", self.0)) } else { Locator(format!("{}/{name}", self.0)) }
    }

    /// The last part of the path; empty for the root.
    pub fn name(&self) -> &str {
        self.0.trim_end_matches('/').rsplit('/').next().unwrap_or("")
    }

    /// The directory that holds this node; `None` for the root.
    pub fn parent(&self) -> Option<Locator> {
        let trimmed = self.0.trim_end_matches('/');
        let cut = trimmed.rfind('/')?;
        Some(Locator(if cut == 0 { "/".to_owned() } else { trimmed[..cut].to_owned() }))
    }
}

impl fmt::Display for Locator {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// What a symbolic link points at; `None` in `EntryKind::Symlink` when the target is gone.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum LinkTarget {
    File,
    Dir,
    Other,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum EntryKind {
    File,
    Dir,
    Symlink { target: Option<LinkTarget> },
    Other,
}

impl EntryKind {
    /// A directory, or a link to one: something a pane can open.
    pub fn is_dir_like(&self) -> bool {
        matches!(self, EntryKind::Dir | EntryKind::Symlink { target: Some(LinkTarget::Dir) })
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EntryFlags {
    pub hidden: bool,
    pub name_unreadable: bool,
    pub not_transferable: bool,
    pub read_only: bool,
    /// The size is close but not exact (Proton lists the encrypted size; `stat` has the exact one).
    pub size_estimated: bool,
    /// Several entries of the folder have this name (Google Drive allows it): the path cannot tell
    /// them apart, so nothing is done with them.
    pub same_name: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FileEntry {
    /// The name as shown ("(Name nicht lesbar)" falls back where Proton cannot decrypt it).
    pub name: String,
    /// The POSIX path, for display and breadcrumbs.
    pub path: String,
    pub locator: Locator,
    pub kind: EntryKind,
    /// `None` where unknown: folders, Proton without plain size.
    pub size: Option<u64>,
    pub modified: Option<DateTime<Utc>>,
    pub source: SourceId,
    pub flags: EntryFlags,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum DeleteMode {
    /// Into the trash where the source has one (D8).
    Trash,
    Permanent,
}

/// What an upload does when the target name is taken. "Skip" is the transfer engine's business: it
/// never starts the upload.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Conflict {
    Fail,
    Overwrite,
    /// Keep both: the new file gets the first free name "name (2).ext".
    Rename,
}

/// Why a source waits for the user.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum NeedsUser {
    Password,
    HostKey,
    Login,
}

/// docs/architektur.md, section 4.
#[derive(Clone, Debug, Serialize)]
#[serde(tag = "state", rename_all = "camelCase")]
pub enum SourceStatus {
    NotConnected,
    Reachable,
    Unreachable,
    Connecting,
    Ready,
    NeedsUser { reason: NeedsUser },
    Failed { error: Error },
}

/// Called with bytes done and, where known, the total.
pub type Progress = Arc<dyn Fn(u64, Option<u64>) + Send + Sync>;

pub fn no_progress() -> Progress {
    Arc::new(|_, _| {})
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn locator_parts() {
        let l = Locator::new("/home/fdtest/docs");
        assert_eq!(l.name(), "docs");
        assert_eq!(l.parent(), Some(Locator::new("/home/fdtest")));
        assert_eq!(Locator::new("/home").parent(), Some(Locator::new("/")));
        assert_eq!(Locator::new("/").parent(), None);
        assert_eq!(Locator::new("/").join("x"), Locator::new("/x"));
        assert_eq!(l.join("a b.txt"), Locator::new("/home/fdtest/docs/a b.txt"));
    }
}
