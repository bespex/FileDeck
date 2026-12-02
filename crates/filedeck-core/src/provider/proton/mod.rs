//! Proton Drive through its CLI (M4, docs/proton-cli.md). Every operation is one call of the CLI;
//! transfers go through local files, as the CLI only knows files. Deleting goes into the Proton trash
//! (D8); copies and moves within Proton happen on the server.

pub mod cli;
mod node;

use super::*;
use cli::{Cli, QUICK};
use futures::StreamExt;
use node::{RawNode, child, split};
use std::ffi::OsString;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

/// Where the user's own files start.
pub const ROOT: &str = "/my-files";

pub struct ProtonProvider {
    id: SourceId,
    cli: Arc<Cli>,
    status: watch::Sender<SourceStatus>,
    /// At most two up- or downloads at once.
    transfers: tokio::sync::Semaphore,
}

fn args<I: IntoIterator<Item = S>, S: Into<OsString>>(items: I) -> Vec<OsString> {
    items.into_iter().map(Into::into).collect()
}

/// A folder next to `near` for files on their way; removed in every case by `Drop`.
struct Staging(PathBuf);

impl Staging {
    fn new(near: &Path) -> Result<Self> {
        let dir = near.join(part_name("proton"));
        std::fs::create_dir(&dir)?;
        Ok(Self(dir))
    }
}

impl Drop for Staging {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

impl ProtonProvider {
    pub fn new(id: SourceId, cli: PathBuf) -> Self {
        Self {
            id,
            cli: Arc::new(Cli::new(cli)),
            status: watch::Sender::new(SourceStatus::NotConnected),
            transfers: tokio::sync::Semaphore::new(2),
        }
    }

    pub fn cli(&self) -> &Cli {
        &self.cli
    }

    /// Every answer tells something about the sign-in: the source bar shows it.
    fn note<T>(&self, r: Result<T>) -> Result<T> {
        match &r {
            Ok(_) => {
                if !matches!(*self.status.borrow(), SourceStatus::Ready) {
                    self.status.send_replace(SourceStatus::Ready);
                }
            }
            Err(e) if e.is(ErrorKind::AuthRequired) => {
                self.status.send_replace(SourceStatus::NeedsUser { reason: NeedsUser::Login });
            }
            Err(e) if e.is(ErrorKind::Unreachable) || e.is(ErrorKind::Timeout) => {
                self.status.send_replace(SourceStatus::Failed { error: e.clone() });
            }
            Err(_) => {}
        }
        r
    }

    async fn call(&self, a: Vec<OsString>, about: &Locator) -> Result<String> {
        let r = self.cli.run(&a, Some(QUICK), None, about.as_str()).await;
        self.note(r)
    }

    async fn info(&self, at: &Locator) -> Result<FileEntry> {
        if at.as_str() == "/" {
            return Ok(FileEntry {
                name: "/".into(),
                path: "/".into(),
                locator: at.clone(),
                kind: EntryKind::Dir,
                size: None,
                modified: None,
                source: self.id.clone(),
                flags: EntryFlags::default(),
            });
        }
        let out = self.call(args(["filesystem", "info", "--json"]).into_iter().chain([at.as_str().into()]).collect(), at).await?;
        let raw: RawNode = serde_json::from_str(&out).map_err(|e| Error::new(ErrorKind::Protocol, format!("fs info: {e}")))?;
        Ok(raw.entry(&split(at).0, Some(at), &self.id))
    }

    async fn exists(&self, at: &Locator) -> Result<bool> {
        match self.info(at).await {
            Ok(_) => Ok(true),
            Err(e) if e.is(ErrorKind::NotFound) => Ok(false),
            Err(e) => Err(e),
        }
    }

    async fn list_all(&self, dir: &Locator) -> Result<Vec<FileEntry>> {
        let out = self.call(args(["filesystem", "list", "--json"]).into_iter().chain([dir.as_str().into()]).collect(), dir).await?;
        let raw: Vec<RawNode> = serde_json::from_str(&out).map_err(|e| Error::new(ErrorKind::Protocol, format!("fs list: {e}")))?;
        Ok(raw.iter().map(|n| n.entry(dir, None, &self.id)).collect())
    }
}

#[async_trait]
impl StorageProvider for ProtonProvider {
    fn id(&self) -> &SourceId {
        &self.id
    }

    fn capabilities(&self) -> Capabilities {
        Capabilities {
            local_paths: false,
            server_copy: true,
            server_move: true,
            trash: true,
            dir_size: true,
            checksum: false,
            terminal: false,
            versions: true,
        }
    }

    fn status(&self) -> SourceStatus {
        self.status.borrow().clone()
    }

    fn watch_status(&self) -> watch::Receiver<SourceStatus> {
        self.status.subscribe()
    }

    /// Checks the sign-in: the CLI has no command for it, so it lists the user's root.
    async fn connect(&self) -> Result<()> {
        self.status.send_replace(SourceStatus::Connecting);
        let r = self.cli.run(&args(["filesystem", "list", "--json", ROOT]), Some(Duration::from_secs(20)), None, ROOT).await;
        if let Err(e) = &r
            && !e.is(ErrorKind::AuthRequired)
        {
            self.status.send_replace(SourceStatus::Failed { error: e.clone() });
            return r.map(|_| ());
        }
        self.note(r).map(|_| ())
    }

    async fn disconnect(&self) {
        self.status.send_replace(SourceStatus::NotConnected);
    }

    async fn root(&self) -> Result<Locator> {
        Ok(Locator::new(ROOT))
    }

    fn list(&self, dir: &Locator) -> BoxStream<'_, Result<Vec<FileEntry>>> {
        let dir = dir.clone();
        futures::stream::once(async move { self.list_all(&dir).await })
            .flat_map(|r| {
                let batches: Vec<Result<Vec<FileEntry>>> = match r {
                    Ok(all) if all.is_empty() => vec![Ok(all)],
                    Ok(all) => all.chunks(LIST_BATCH).map(|c| Ok(c.to_vec())).collect(),
                    Err(e) => vec![Err(e)],
                };
                futures::stream::iter(batches)
            })
            .boxed()
    }

    async fn stat(&self, at: &Locator) -> Result<FileEntry> {
        self.info(at).await
    }

    async fn mkdir(&self, parent: &Locator, name: &str) -> Result<FileEntry> {
        check_name(name)?;
        let target = child(parent, &node::escape(name));
        if self.exists(&target).await? {
            return Err(exists_error(name));
        }
        self.call(args(["filesystem", "create-folder"]).into_iter().chain([parent.as_str().into(), name.into()]).collect(), parent).await?;
        self.info(&target).await
    }

    async fn rename(&self, at: &Locator, new_name: &str) -> Result<()> {
        check_name(new_name)?;
        let target = child(&split(at).0, &node::escape(new_name));
        if self.exists(&target).await? {
            return Err(exists_error(new_name));
        }
        self.call(args(["filesystem", "rename"]).into_iter().chain([at.as_str().into(), new_name.into()]).collect(), at).await.map(|_| ())
    }

    async fn delete(&self, at: &Locator, mode: DeleteMode) -> Result<()> {
        // The CLI deletes for good only what is in the trash: trash first, then the node there
        let uid = match mode {
            DeleteMode::Permanent => {
                let out = self.call(args(["filesystem", "info", "--json"]).into_iter().chain([at.as_str().into()]).collect(), at).await?;
                let raw: RawNode = serde_json::from_str(&out).map_err(|e| Error::new(ErrorKind::Protocol, e.to_string()))?;
                Some(raw.uid.ok_or_else(|| Error::new(ErrorKind::Protocol, "node without uid"))?)
            }
            DeleteMode::Trash => None,
        };
        // The trash finds a node by its name only, and the same name may be there several times
        // (earlier deletions): give the node a name of its own first, so the one delete reaches it
        let mut at = at.clone();
        if let (Some(uid), Some(parent)) = (&uid, at.parent()) {
            let own = format!(".filedeck-delete-{}", uid.chars().filter(|c| c.is_ascii_alphanumeric()).take(16).collect::<String>());
            let renamed = child(&parent, &own);
            if self
                .call(args(["filesystem", "rename"]).into_iter().chain([at.as_str().into(), own.as_str().into()]).collect(), &at)
                .await
                .is_ok()
            {
                at = renamed;
            }
        }
        let at = &at;
        self.call(args(["filesystem", "trash"]).into_iter().chain([at.as_str().into()]).collect(), at).await?;
        if let Some(uid) = uid {
            // In the trash the CLI wants the name; the UID only where the name is not readable or
            // several trashed nodes share it (seen on the real CLI: `/trash/<uid>` is "not found")
            let trash = Locator::new("/trash");
            let out = self.call(args(["filesystem", "list", "--json", "/trash"]), &trash).await?;
            let listed: Vec<RawNode> = serde_json::from_str(&out).map_err(|e| Error::new(ErrorKind::Protocol, e.to_string()))?;
            let name_of = |n: &RawNode| n.name.as_ref().filter(|n| n.ok).and_then(|n| n.value.as_str()).map(str::to_owned);
            let ours = listed.iter().find(|n| n.uid.as_deref() == Some(uid.as_str()));
            let part = match ours.and_then(name_of) {
                Some(name) if listed.iter().filter(|n| name_of(n).as_deref() == Some(name.as_str())).count() == 1 => node::escape(&name),
                _ => uid,
            };
            let trashed = child(&trash, &part);
            self.call(args(["filesystem", "delete"]).into_iter().chain([trashed.as_str().into()]).collect(), at).await?;
        }
        Ok(())
    }

    async fn download(&self, at: &Locator, to: &Path, progress: Progress, cancel: CancellationToken) -> Result<()> {
        let entry = self.info(at).await?;
        if entry.flags.not_transferable {
            return Err(Error::new(ErrorKind::NotTransferable, format!("{} is a Proton document", entry.name))
                .hint("“{name}” is a Proton Docs document. It can only be opened in Proton Drive itself.", &[("name", &entry.name)]));
        }
        let _slot = self.transfers.acquire().await.map_err(|_| Error::cancelled())?;
        let total = entry.size;
        progress(0, total);
        let staging = Staging::new(to.parent().unwrap_or(Path::new(".")))?;
        let a: Vec<OsString> =
            args(["filesystem", "download", "--file-conflict-strategy", "rename", "--folder-conflict-strategy", "merge"])
                .into_iter()
                .chain([at.as_str().into(), staging.0.as_os_str().to_owned()])
                .collect();
        // The CLI reports no progress: the file growing in the staging folder does
        let watch_dir = staging.0.clone();
        let watching = {
            let progress = progress.clone();
            async move {
                loop {
                    tokio::time::sleep(Duration::from_millis(300)).await;
                    let grown: u64 = std::fs::read_dir(&watch_dir)
                        .into_iter()
                        .flatten()
                        .flatten()
                        .filter_map(|e| e.metadata().ok())
                        .map(|m| m.len())
                        .sum();
                    progress(grown, total);
                }
            }
        };
        let run = self.cli.run(&a, None, Some(&cancel), at.as_str());
        let r = tokio::select! {
            r = run => r,
            _ = watching => unreachable!(),
        };
        self.note(r)?;
        let file = std::fs::read_dir(&staging.0)?.flatten().map(|e| e.path()).find(|p| p.is_file()).ok_or_else(|| {
            Error::new(ErrorKind::NotTransferable, format!("{at}: nothing was downloaded"))
                .hint("Proton Drive delivered no file for “{name}”.", &[("name", &entry.name)])
        })?;
        std::fs::rename(&file, to)?;
        let done = std::fs::metadata(to).map(|m| m.len()).unwrap_or(0);
        progress(done, Some(done));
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
        let mut name = name.to_owned();
        let mut strategy = "skip";
        let existing = match self.info(&child(parent, &node::escape(&name))).await {
            Ok(e) => Some(e),
            Err(e) if e.is(ErrorKind::NotFound) => None,
            Err(e) => return Err(e),
        };
        if let Some(existing) = existing {
            match on_conflict {
                Conflict::Fail => return Err(exists_error(&name)),
                // A file gets a new version, so the old one stays in its history; "replace" would
                // put it into the Proton trash. Only a folder in the way is replaced (D35).
                Conflict::Overwrite => strategy = if existing.kind == EntryKind::File { "create-new-revision" } else { "replace" },
                Conflict::Rename => {
                    let taken: std::collections::HashSet<String> = self.list_all(parent).await?.into_iter().map(|e| e.name).collect();
                    name = (2..1000).map(|n| numbered_name(&name, n)).find(|n| !taken.contains(n)).ok_or_else(|| exists_error(&name))?;
                }
            }
        }
        let _slot = self.transfers.acquire().await.map_err(|_| Error::cancelled())?;
        let total = std::fs::metadata(from)?.len();
        progress(0, Some(total));
        // The CLI names the upload after the local file: give it the wanted name if it differs
        let staging;
        let source = if from.file_name().is_some_and(|n| n.to_string_lossy() == name) {
            from.to_owned()
        } else {
            // Beside the file, where a hard link works; /tmp may be RAM and would need a copy
            staging = Staging::new(from.parent().unwrap_or(Path::new("."))).or_else(|_| Staging::new(&std::env::temp_dir()))?;
            let named = staging.0.join(&name);
            if std::fs::hard_link(from, &named).is_err() {
                std::fs::copy(from, &named)?;
            }
            named
        };
        let a: Vec<OsString> = args(["filesystem", "upload", "--file-conflict-strategy", strategy, "--folder-conflict-strategy", "merge"])
            .into_iter()
            .chain([source.as_os_str().to_owned(), parent.as_str().into()])
            .collect();
        let r = self.cli.run(&a, None, Some(&cancel), parent.as_str()).await;
        self.note(r)?;
        progress(total, Some(total));
        self.info(&child(parent, &node::escape(&name))).await
    }

    async fn server_copy(&self, at: &Locator, parent: &Locator, name: &str) -> Result<()> {
        check_name(name)?;
        if self.exists(&child(parent, &node::escape(name))).await? {
            return Err(exists_error(name));
        }
        let a = args(["filesystem", "copy", "--name", name]).into_iter().chain([at.as_str().into(), parent.as_str().into()]).collect();
        self.call(a, at).await.map(|_| ())
    }

    async fn server_move(&self, at: &Locator, parent: &Locator) -> Result<()> {
        let (_, last) = split(at);
        if self.exists(&child(parent, &last)).await? {
            return Err(exists_error(&last.replace("\\/", "/")));
        }
        self.call(args(["filesystem", "move"]).into_iter().chain([at.as_str().into(), parent.as_str().into()]).collect(), at)
            .await
            .map(|_| ())
    }

    /// Includes what of the folder is in the trash (as the CLI counts).
    async fn dir_size(&self, at: &Locator) -> Result<u64> {
        let out = self.call(args(["filesystem", "size", "--json"]).into_iter().chain([at.as_str().into()]).collect(), at).await?;
        let v: serde_json::Value = serde_json::from_str(&out).map_err(|e| Error::new(ErrorKind::Protocol, e.to_string()))?;
        v["size"].as_u64().ok_or_else(|| Error::new(ErrorKind::Protocol, "fs size without size"))
    }
}
