//! Remote files opened with the default application (D16): FileDeck downloads a copy into
//! ~/.cache/filedeck/open/ and watches it. When the application saves it, the interface offers
//! "changed – upload?"; nothing goes back without that click. A copy whose change was not uploaded is
//! kept when FileDeck ends.

use crate::error::{Error, ErrorKind, Result};
use crate::model::{Locator, SourceId};
use notify::Watcher;
use serde::Serialize;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OpenedFile {
    pub key: String,
    pub source: SourceId,
    pub locator: Locator,
    pub name: String,
    pub local: PathBuf,
    /// The remote file's time when it was opened: if it differs at upload, someone else changed it.
    pub remote_modified: Option<chrono::DateTime<chrono::Utc>>,
    pub changed: bool,
}

type OnChange = Box<dyn Fn(OpenedFile) + Send + Sync>;

pub struct Opened {
    dir: PathBuf,
    files: Arc<Mutex<HashMap<PathBuf, OpenedFile>>>,
    watcher: Mutex<Option<notify::RecommendedWatcher>>,
}

/// A stable folder name for a source (ids contain ":" and "/").
fn folder_of(source: &SourceId) -> String {
    source.0.chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' { c } else { '_' }).collect()
}

impl Opened {
    /// `on_change` hears of every save of an opened copy.
    pub fn new(dir: PathBuf, on_change: impl Fn(OpenedFile) + Send + Sync + 'static) -> Result<Self> {
        std::fs::create_dir_all(&dir)?;
        let files: Arc<Mutex<HashMap<PathBuf, OpenedFile>>> = Arc::default();
        let seen = files.clone();
        let on_change: OnChange = Box::new(on_change);
        let watcher = notify::recommended_watcher(move |event: notify::Result<notify::Event>| {
            let Ok(event) = event else { return };
            if !(event.kind.is_modify() || event.kind.is_create()) {
                return;
            }
            let mut files = seen.lock().unwrap_or_else(|p| p.into_inner());
            for path in &event.paths {
                // Editors save beside and rename: the event may name the folder's file anew
                if let Some(f) = files.get_mut(path)
                    && !f.changed
                {
                    f.changed = true;
                    on_change(f.clone());
                }
            }
        })
        .map_err(|e| Error::new(ErrorKind::Io, e.to_string()))?;
        Ok(Self { dir, files, watcher: Mutex::new(Some(watcher)) })
    }

    /// Where the copy of `locator` goes; its folder is made.
    pub fn place(&self, source: &SourceId, locator: &Locator, name: &str) -> Result<PathBuf> {
        let hash = {
            use sha2::{Digest, Sha256};
            data_encoding::HEXLOWER.encode(&Sha256::digest(locator.as_str().as_bytes()))[..12].to_owned()
        };
        let dir = self.dir.join(folder_of(source)).join(hash);
        std::fs::create_dir_all(&dir)?;
        Ok(dir.join(name))
    }

    /// Starts watching a downloaded copy.
    pub fn watch(&self, file: OpenedFile) -> Result<()> {
        let dir = file.local.parent().map(Path::to_owned).unwrap_or_default();
        if let Some(w) = self.watcher.lock().unwrap_or_else(|p| p.into_inner()).as_mut() {
            w.watch(&dir, notify::RecursiveMode::NonRecursive).map_err(|e| Error::new(ErrorKind::Io, e.to_string()))?;
        }
        self.files.lock().unwrap_or_else(|p| p.into_inner()).insert(file.local.clone(), file);
        Ok(())
    }

    pub fn get(&self, key: &str) -> Option<OpenedFile> {
        self.files.lock().unwrap_or_else(|p| p.into_inner()).values().find(|f| f.key == key).cloned()
    }

    /// After the upload (or "keep local"): watch for the next change again.
    pub fn settle(&self, key: &str, remote_modified: Option<chrono::DateTime<chrono::Utc>>) {
        if let Some(f) = self.files.lock().unwrap_or_else(|p| p.into_inner()).values_mut().find(|f| f.key == key) {
            f.changed = false;
            f.remote_modified = remote_modified;
        }
    }

    pub fn changed(&self) -> Vec<OpenedFile> {
        self.files.lock().unwrap_or_else(|p| p.into_inner()).values().filter(|f| f.changed).cloned().collect()
    }

    /// At the end: copies without unsaved changes go, the others stay for next time.
    pub fn tidy(&self) {
        for f in self.files.lock().unwrap_or_else(|p| p.into_inner()).values().filter(|f| !f.changed) {
            if let Some(dir) = f.local.parent() {
                let _ = std::fs::remove_dir_all(dir);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn notices_a_save() {
        let dir = tempfile::tempdir().unwrap();
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
        let opened = Opened::new(dir.path().to_owned(), move |f| {
            let _ = tx.send(f);
        })
        .unwrap();
        let src = SourceId::new("ssh:box");
        let local = opened.place(&src, &Locator::new("/srv/a.txt"), "a.txt").unwrap();
        std::fs::write(&local, "alt").unwrap();
        opened
            .watch(OpenedFile {
                key: "k".into(),
                source: src,
                locator: Locator::new("/srv/a.txt"),
                name: "a.txt".into(),
                local: local.clone(),
                remote_modified: None,
                changed: false,
            })
            .unwrap();
        std::fs::write(&local, "neu").unwrap();
        let f = tokio::time::timeout(std::time::Duration::from_secs(5), rx.recv()).await.unwrap().unwrap();
        assert!(f.changed);
        assert_eq!(opened.changed().len(), 1);
        opened.settle("k", None);
        assert!(opened.changed().is_empty());
    }
}
