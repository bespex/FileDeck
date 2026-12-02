//! Local folders: the reference provider. Blocking file system work runs on Tokio's blocking pool, so
//! nothing stalls the interface.

use super::*;
use chrono::{DateTime, Utc};
use futures::StreamExt;
use std::fs::Metadata;
use std::path::PathBuf;
use std::sync::Arc;

pub struct LocalProvider {
    id: SourceId,
    root: PathBuf,
    status: watch::Sender<SourceStatus>,
}

impl LocalProvider {
    /// A source that starts at `root` (for `local:home`, the home directory).
    pub fn new(id: SourceId, root: impl Into<PathBuf>) -> Self {
        Self { id, root: root.into(), status: watch::Sender::new(SourceStatus::Ready) }
    }

    fn entry(&self, path: &Path, meta: &Metadata) -> FileEntry {
        let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "/".to_owned());
        let file_type = meta.file_type();
        let kind = if file_type.is_symlink() {
            let target = std::fs::metadata(path).ok().map(|m| {
                if m.is_dir() {
                    LinkTarget::Dir
                } else if m.is_file() {
                    LinkTarget::File
                } else {
                    LinkTarget::Other
                }
            });
            EntryKind::Symlink { target }
        } else if file_type.is_dir() {
            EntryKind::Dir
        } else if file_type.is_file() {
            EntryKind::File
        } else {
            EntryKind::Other
        };
        let path_str = path.to_string_lossy().into_owned();
        FileEntry {
            flags: EntryFlags { hidden: name.starts_with('.'), read_only: meta.permissions().readonly(), ..Default::default() },
            name,
            locator: Locator::new(path_str.clone()),
            path: path_str,
            size: (kind == EntryKind::File).then_some(meta.len()),
            modified: meta.modified().ok().map(DateTime::<Utc>::from),
            kind,
            source: self.id.clone(),
        }
    }

    async fn entry_of(&self, path: &Path) -> Result<FileEntry> {
        let meta = tokio::fs::symlink_metadata(path).await?;
        Ok(self.entry(path, &meta))
    }

    /// The target for an upload under the conflict rule.
    async fn target_for(&self, parent: &Path, name: &str, on_conflict: Conflict) -> Result<PathBuf> {
        let wanted = parent.join(name);
        if !exists(&wanted).await {
            return Ok(wanted);
        }
        match on_conflict {
            Conflict::Fail => Err(exists_error(name)),
            Conflict::Overwrite => Ok(wanted),
            Conflict::Rename => {
                for n in 2..1000 {
                    let candidate = parent.join(numbered_name(name, n));
                    if !exists(&candidate).await {
                        return Ok(candidate);
                    }
                }
                Err(exists_error(name))
            }
        }
    }
}

async fn exists(path: &Path) -> bool {
    tokio::fs::symlink_metadata(path).await.is_ok()
}

fn path_of(locator: &Locator) -> PathBuf {
    PathBuf::from(&locator.0)
}

/// Copies a file or a whole folder, never over something that exists.
fn copy_tree(from: &Path, to: &Path) -> std::io::Result<()> {
    let meta = std::fs::symlink_metadata(from)?;
    if meta.file_type().is_symlink() {
        std::os::unix::fs::symlink(std::fs::read_link(from)?, to)
    } else if meta.is_dir() {
        std::fs::create_dir(to)?;
        for child in std::fs::read_dir(from)? {
            let child = child?;
            copy_tree(&child.path(), &to.join(child.file_name()))?;
        }
        Ok(())
    } else {
        let mut src = std::fs::File::open(from)?;
        let mut dst = std::fs::OpenOptions::new().write(true).create_new(true).open(to)?;
        std::io::copy(&mut src, &mut dst)?;
        dst.set_permissions(meta.permissions())
    }
}

fn tree_size(path: &Path) -> std::io::Result<u64> {
    let meta = std::fs::symlink_metadata(path)?;
    if meta.is_dir() {
        let mut sum = 0;
        for child in std::fs::read_dir(path)? {
            sum += tree_size(&child?.path())?;
        }
        Ok(sum)
    } else if meta.is_file() {
        Ok(meta.len())
    } else {
        Ok(0)
    }
}

async fn blocking<T: Send + 'static>(f: impl FnOnce() -> std::io::Result<T> + Send + 'static) -> Result<T> {
    tokio::task::spawn_blocking(f).await.map_err(|e| Error::new(ErrorKind::Io, e.to_string()))?.map_err(Error::from)
}

#[async_trait]
impl StorageProvider for LocalProvider {
    fn id(&self) -> &SourceId {
        &self.id
    }

    fn capabilities(&self) -> Capabilities {
        Capabilities {
            local_paths: true,
            server_copy: true,
            server_move: true,
            trash: true,
            dir_size: true,
            checksum: true,
            terminal: true,
            versions: false,
        }
    }

    fn status(&self) -> SourceStatus {
        self.status.borrow().clone()
    }

    fn watch_status(&self) -> watch::Receiver<SourceStatus> {
        self.status.subscribe()
    }

    async fn connect(&self) -> Result<()> {
        Ok(())
    }

    async fn disconnect(&self) {}

    async fn root(&self) -> Result<Locator> {
        Ok(Locator::new(self.root.to_string_lossy().into_owned()))
    }

    fn list(&self, dir: &Locator) -> BoxStream<'_, Result<Vec<FileEntry>>> {
        let dir = path_of(dir);
        enum State {
            Start(PathBuf),
            Reading(tokio::fs::ReadDir),
            Done,
        }
        futures::stream::unfold(State::Start(dir), move |state| async move {
            let mut reader = match state {
                State::Done => return None,
                State::Reading(r) => r,
                State::Start(dir) => match tokio::fs::read_dir(&dir).await {
                    Ok(r) => r,
                    Err(e) => return Some((Err(Error::from(e)), State::Done)),
                },
            };
            let mut batch = Vec::new();
            loop {
                match reader.next_entry().await {
                    Ok(Some(e)) => {
                        let name = e.file_name();
                        if is_part_name(&name.to_string_lossy()) {
                            continue;
                        }
                        match tokio::fs::symlink_metadata(e.path()).await {
                            Ok(meta) => batch.push(self.entry(&e.path(), &meta)),
                            // Gone between listing and looking: leave it out
                            Err(_) => continue,
                        }
                        if batch.len() >= LIST_BATCH {
                            return Some((Ok(batch), State::Reading(reader)));
                        }
                    }
                    Ok(None) => return Some((Ok(batch), State::Done)),
                    Err(e) => return Some((Err(Error::from(e)), State::Done)),
                }
            }
        })
        .boxed()
    }

    async fn stat(&self, at: &Locator) -> Result<FileEntry> {
        self.entry_of(&path_of(at)).await
    }

    async fn mkdir(&self, parent: &Locator, name: &str) -> Result<FileEntry> {
        check_name(name)?;
        let path = path_of(parent).join(name);
        tokio::fs::create_dir(&path)
            .await
            .map_err(|e| if e.kind() == std::io::ErrorKind::AlreadyExists { exists_error(name) } else { Error::from(e) })?;
        self.entry_of(&path).await
    }

    async fn create_file(&self, parent: &Locator, name: &str) -> Result<FileEntry> {
        check_name(name)?;
        let path = path_of(parent).join(name);
        tokio::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)
            .await
            .map_err(|e| if e.kind() == std::io::ErrorKind::AlreadyExists { exists_error(name) } else { Error::from(e) })?;
        self.entry_of(&path).await
    }

    async fn read_link(&self, at: &Locator) -> Result<String> {
        Ok(tokio::fs::read_link(path_of(at)).await?.to_string_lossy().into_owned())
    }

    fn shell_at(&self, dir: &Locator) -> Option<ShellAt> {
        Some(ShellAt { cwd: Some(path_of(dir)), command: Vec::new() })
    }

    async fn rename(&self, at: &Locator, new_name: &str) -> Result<()> {
        check_name(new_name)?;
        let from = path_of(at);
        let to = from.with_file_name(new_name);
        // std's rename replaces the target; renaming must not
        if exists(&to).await {
            return Err(exists_error(new_name));
        }
        tokio::fs::rename(&from, &to).await?;
        Ok(())
    }

    async fn delete(&self, at: &Locator, mode: DeleteMode) -> Result<()> {
        let path = path_of(at);
        match mode {
            DeleteMode::Trash => blocking(move || trash::delete(&path).map_err(std::io::Error::other)).await,
            DeleteMode::Permanent => {
                let meta = tokio::fs::symlink_metadata(&path).await?;
                if meta.is_dir() {
                    tokio::fs::remove_dir_all(&path).await?;
                } else {
                    tokio::fs::remove_file(&path).await?;
                }
                Ok(())
            }
        }
    }

    async fn download(&self, at: &Locator, to: &Path, progress: Progress, cancel: CancellationToken) -> Result<()> {
        let from = path_of(at);
        let mut src = tokio::fs::File::open(&from).await?;
        let total = src.metadata().await?.len();
        let mut dst = tokio::fs::File::create(to).await?;
        let copied = copy_with_progress(&mut src, &mut dst, Some(total), &progress, &cancel).await;
        drop(dst);
        if let Err(e) = copied {
            let _ = tokio::fs::remove_file(to).await;
            return Err(e);
        }
        Ok(())
    }

    async fn upload(
        &self,
        from: &Path,
        parent: &Locator,
        name: &str,
        on_conflict: Conflict,
        progress: Progress,
        cancel: CancellationToken,
    ) -> Result<FileEntry> {
        check_name(name)?;
        let dir = path_of(parent);
        let target = self.target_for(&dir, name, on_conflict).await?;
        let part = dir.join(part_name(name));
        let mut src = tokio::fs::File::open(from).await?;
        let total = src.metadata().await?.len();
        let mut dst = tokio::fs::OpenOptions::new().write(true).create_new(true).open(&part).await?;
        let copied = copy_with_progress(&mut src, &mut dst, Some(total), &progress, &cancel).await;
        drop(dst);
        let finished = match copied {
            Ok(_) => tokio::fs::rename(&part, &target).await.map_err(Error::from),
            Err(e) => Err(e),
        };
        if let Err(e) = finished {
            let _ = tokio::fs::remove_file(&part).await;
            return Err(e);
        }
        self.entry_of(&target).await
    }

    async fn server_copy(&self, at: &Locator, parent: &Locator, name: &str) -> Result<()> {
        check_name(name)?;
        let from = path_of(at);
        let to = path_of(parent).join(name);
        if exists(&to).await {
            return Err(exists_error(name));
        }
        blocking(move || copy_tree(&from, &to)).await
    }

    async fn server_move(&self, at: &Locator, parent: &Locator) -> Result<()> {
        let from = path_of(at);
        let to = path_of(parent).join(at.name());
        if exists(&to).await {
            return Err(exists_error(at.name()));
        }
        // Across file systems this fails with `Unsupported` (EXDEV): the engine copies and deletes instead
        tokio::fs::rename(&from, &to).await?;
        Ok(())
    }

    async fn dir_size(&self, at: &Locator) -> Result<u64> {
        let path = path_of(at);
        blocking(move || tree_size(&path)).await
    }

    async fn checksum(&self, at: &Locator) -> Result<String> {
        use sha2::{Digest, Sha256};
        let path = path_of(at);
        blocking(move || {
            use std::io::Read;
            let mut file = std::fs::File::open(&path)?;
            let mut hasher = Sha256::new();
            let mut buf = vec![0u8; CHUNK];
            loop {
                let n = file.read(&mut buf)?;
                if n == 0 {
                    break;
                }
                hasher.update(&buf[..n]);
            }
            Ok(data_encoding::HEXLOWER.encode(&hasher.finalize()))
        })
        .await
    }
}

/// The home source every source bar has.
pub fn home() -> Arc<LocalProvider> {
    let home = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("/"));
    Arc::new(LocalProvider::new(SourceId::new("local:home"), home))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn lists_in_batches() {
        let dir = tempfile::tempdir().unwrap();
        for i in 0..1200 {
            std::fs::write(dir.path().join(format!("f{i}")), b"x").unwrap();
        }
        std::fs::write(dir.path().join(".x.filedeck-part-12345678"), b"x").unwrap();
        let p = LocalProvider::new(SourceId::new("local:test"), dir.path());
        let batches: Vec<_> = p.list(&Locator::new(dir.path().to_string_lossy())).collect().await;
        let sizes: Vec<usize> = batches.iter().map(|b| b.as_ref().unwrap().len()).collect();
        assert_eq!(sizes.iter().sum::<usize>(), 1200, "part files stay hidden");
        assert!(sizes.len() >= 3 && sizes.iter().all(|&n| n <= LIST_BATCH));
    }
}
