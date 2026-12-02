//! The CLI's JSON (docs/proton-cli.md): nodes with `uid`, a name that is a result (`{ok, value}`:
//! names that cannot be decrypted), times in ISO 8601, sizes. Paths are POSIX; a `/` in a name is
//! escaped with `\`, and a node's UID can stand for its name.

use crate::model::*;
use chrono::{DateTime, Utc};
use serde::Deserialize;

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct RawName {
    pub ok: bool,
    #[serde(default)]
    pub value: serde_json::Value,
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct RawRevision {
    pub claimed_size: Option<u64>,
    pub claimed_modification_time: Option<String>,
    pub storage_size: Option<u64>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct RawNode {
    pub uid: Option<String>,
    /// Only the sections of `/` come with a path and nothing else.
    pub path: Option<String>,
    pub name: Option<RawName>,
    #[serde(rename = "type")]
    pub kind: Option<String>,
    pub media_type: Option<String>,
    pub modification_time: Option<String>,
    pub total_storage_size: Option<u64>,
    pub active_revision: Option<RawRevision>,
}

/// Escapes a name for a path: `/` becomes `\/`.
pub(crate) fn escape(name: &str) -> String {
    name.replace('/', "\\/")
}

/// The child `name` (escaped) or UID of `dir`.
pub(crate) fn child(dir: &Locator, part: &str) -> Locator {
    let base = dir.as_str().trim_end_matches('/');
    Locator::new(format!("{base}/{part}"))
}

/// Splits at the last `/` that is not escaped: parent and the last part (still escaped).
pub(crate) fn split(at: &Locator) -> (Locator, String) {
    let s = at.as_str().trim_end_matches('/');
    let bytes = s.as_bytes();
    let mut cut = None;
    for i in (0..bytes.len()).rev() {
        if bytes[i] == b'/' && (i == 0 || bytes[i - 1] != b'\\') {
            cut = Some(i);
            break;
        }
    }
    match cut {
        Some(0) => (Locator::new("/"), s[1..].to_owned()),
        Some(i) => (Locator::new(&s[..i]), s[i + 1..].to_owned()),
        None => (Locator::new("/"), s.to_owned()),
    }
}

fn time(s: &Option<String>) -> Option<DateTime<Utc>> {
    s.as_deref().and_then(|t| DateTime::parse_from_rfc3339(t).ok()).map(|t| t.with_timezone(&Utc))
}

/// Proton Docs, Sheets and the like: the CLI skips them on download.
pub(crate) fn is_proton_document(media_type: Option<&str>) -> bool {
    media_type.is_some_and(|m| m.starts_with("application/vnd.proton."))
}

impl RawNode {
    /// The entry for a node listed in `dir`, or for `at` itself (`stat`), then `dir` is its parent
    /// and `at` its locator.
    pub(crate) fn entry(&self, dir: &Locator, at: Option<&Locator>, source: &SourceId) -> FileEntry {
        // A section of "/": `{ "path": "/my-files" }`
        if let (Some(path), None) = (&self.path, &self.uid) {
            return FileEntry {
                name: path.trim_start_matches('/').to_owned(),
                path: path.clone(),
                locator: Locator::new(path),
                kind: EntryKind::Dir,
                size: None,
                modified: None,
                source: source.clone(),
                flags: EntryFlags::default(),
            };
        }
        let uid = self.uid.clone().unwrap_or_default();
        let readable = self.name.as_ref().filter(|n| n.ok).and_then(|n| n.value.as_str()).map(str::to_owned);
        let locator = at.cloned().unwrap_or_else(|| child(dir, &readable.as_deref().map(escape).unwrap_or_else(|| uid.clone())));
        let shown = readable.clone().unwrap_or_else(|| uid.clone());
        let kind = match self.kind.as_deref() {
            Some("folder") | Some("album") => EntryKind::Dir,
            Some("file") | Some("photo") => EntryKind::File,
            _ => EntryKind::Other,
        };
        let revision = self.active_revision.as_ref();
        let exact = revision.and_then(|r| r.claimed_size);
        let size = match kind {
            EntryKind::File => exact.or(revision.and_then(|r| r.storage_size)).or(self.total_storage_size),
            _ => None,
        };
        let modified = time(&revision.and_then(|r| r.claimed_modification_time.clone())).or_else(|| time(&self.modification_time));
        let parent_path = if dir.as_str() == "/" { String::new() } else { dir.as_str().trim_end_matches('/').to_owned() };
        FileEntry {
            flags: EntryFlags {
                hidden: shown.starts_with('.'),
                name_unreadable: readable.is_none(),
                not_transferable: is_proton_document(self.media_type.as_deref()),
                size_estimated: kind == EntryKind::File && exact.is_none(),
                read_only: false,
                same_name: false,
            },
            path: format!("{parent_path}/{shown}"),
            name: shown,
            locator,
            kind,
            size,
            modified,
            source: source.clone(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nodes_and_paths() {
        let src = SourceId::new("proton:default");
        let dir = Locator::new("/my-files");
        let listed: RawNode = serde_json::from_str(
            r#"{"uid":"A~1","name":{"ok":true,"value":"a/b.txt"},"type":"file","mediaType":"text/plain",
               "modificationTime":"2026-04-15T20:57:56.000Z","totalStorageSize":1200,"activeRevision":{"storageSize":1100}}"#,
        )
        .unwrap();
        let e = listed.entry(&dir, None, &src);
        assert_eq!((e.name.as_str(), e.locator.as_str(), e.size), ("a/b.txt", "/my-files/a\\/b.txt", Some(1100)));
        assert!(e.flags.size_estimated && !e.flags.not_transferable);
        assert_eq!(split(&e.locator), (dir.clone(), "a\\/b.txt".to_owned()));

        let doc: RawNode = serde_json::from_str(
            r#"{"uid":"D~2","name":{"ok":false,"value":{"error":"x"}},"type":"file","mediaType":"application/vnd.proton.doc",
               "activeRevision":{"claimedSize":5,"claimedModificationTime":"2026-01-01T00:00:00Z"}}"#,
        )
        .unwrap();
        let e = doc.entry(&dir, None, &src);
        assert!(e.flags.name_unreadable && e.flags.not_transferable && !e.flags.size_estimated);
        assert_eq!((e.locator.as_str(), e.size), ("/my-files/D~2", Some(5)));

        let section: RawNode = serde_json::from_str(r#"{"path":"/my-files"}"#).unwrap();
        let e = section.entry(&Locator::new("/"), None, &src);
        assert_eq!((e.name.as_str(), e.kind), ("my-files", EntryKind::Dir));
        assert_eq!(split(&Locator::new("/my-files")), (Locator::new("/"), "my-files".to_owned()));
    }
}
