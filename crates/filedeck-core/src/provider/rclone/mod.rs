//! Cloud storage through rclone (M6c): every remote of the user's rclone.conf is a source; all of them
//! share one `rclone rcd` (rcd.rs). FileDeck keeps no credentials: rclone's configuration has them.
//! Locators are POSIX paths below the remote's root ("/" is the root); rclone wants them without the
//! leading slash, next to the remote as "NAME:".

pub mod rcd;

use super::*;
use chrono::{DateTime, Utc};
use futures::StreamExt;
use rcd::{QUICK, Rcd};
use serde_json::{Value, json};
use std::sync::{Arc, Mutex};

pub struct RcloneProvider {
    id: SourceId,
    /// The remote's name in rclone.conf, without the colon.
    remote: String,
    /// Its type ("drive", "s3", "onedrive" …): decides about the trash.
    kind: String,
    rcd: Arc<Rcd>,
    status: watch::Sender<SourceStatus>,
    /// What the remote can do on its own (`operations/fsinfo`), known after the first contact.
    features: Mutex<Option<Value>>,
    transfers: tokio::sync::Semaphore,
}

/// A Google Docs, Sheets … file: lives only in the browser; copying would export it, moving lose it.
fn is_google_document(mime: &str) -> bool {
    mime.starts_with("application/vnd.google-apps.") && mime != "application/vnd.google-apps.folder"
}

/// Between path and ID in the locator of an entry whose name is not unique in its folder. NUL is in
/// no file name anywhere, so such a locator never meets a real path.
const SAME_NAME: char = '\0';

/// `/a/b` → `a/b`, as rclone wants paths below a remote.
fn rel(at: &Locator) -> String {
    at.as_str().trim_matches('/').to_owned()
}

fn local_fs(dir: &Path) -> String {
    // ":local:" so that a colon in a local path never reads as a remote's name
    format!(":local:{}", dir.display())
}

impl RcloneProvider {
    pub fn new(id: SourceId, remote: String, kind: String, rcd: Arc<Rcd>) -> Self {
        Self {
            id,
            remote,
            kind,
            rcd,
            status: watch::Sender::new(SourceStatus::NotConnected),
            features: Mutex::new(None),
            transfers: tokio::sync::Semaphore::new(4),
        }
    }

    fn fs(&self) -> String {
        format!("{}:", self.remote)
    }

    /// The remote with its trash bypassed, for deleting for good; `None` where it has no trash.
    fn fs_without_trash(&self) -> Option<String> {
        match self.kind.as_str() {
            "drive" => Some(format!("{},use_trash=false:", self.remote)),
            "onedrive" => Some(format!("{},hard_delete=true:", self.remote)),
            _ => None,
        }
    }

    fn feature(&self, name: &str) -> bool {
        self.features.lock().unwrap_or_else(|p| p.into_inner()).as_ref().is_some_and(|f| f[name].as_bool() == Some(true))
    }

    /// Fills in the remote's name where rclone says to sign in again.
    fn explain(&self, e: Error) -> Error {
        if e.is(ErrorKind::AuthRequired) && e.hint.is_none() {
            let r = self.remote.as_str();
            return e
                .hint("The sign-in to {remote} has run out. Renew it in a terminal: rclone config reconnect {remote}:", &[("remote", r)]);
        }
        e
    }

    /// Every answer tells something about the sign-in and the connection: the source bar shows it.
    fn note<T>(&self, r: Result<T>) -> Result<T> {
        let r = r.map_err(|e| self.explain(e));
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

    async fn call(&self, method: &str, input: Value) -> Result<Value> {
        let r = self.rcd.call(method, input, QUICK).await;
        self.note(r)
    }

    /// Learns what the remote can do; also the first proof that the sign-in works.
    async fn learn(&self) -> Result<()> {
        if self.features.lock().unwrap_or_else(|p| p.into_inner()).is_some() {
            return Ok(());
        }
        let info = self.call("operations/fsinfo", json!({ "fs": self.fs() })).await?;
        *self.features.lock().unwrap_or_else(|p| p.into_inner()) = Some(info["Features"].clone());
        Ok(())
    }

    /// `same_name`: other entries of the folder have this name too; the locator then carries the ID.
    fn entry(&self, dir: &Locator, item: &Value, same_name: bool) -> FileEntry {
        let name = item["Name"].as_str().unwrap_or_default().to_owned();
        let mut locator = dir.join(&name);
        if same_name {
            locator = Locator::new(format!("{}{SAME_NAME}{}", locator.as_str(), item["ID"].as_str().unwrap_or_default()));
        }
        let mime = item["MimeType"].as_str().unwrap_or_default();
        let kind = if item["IsDir"].as_bool() == Some(true) { EntryKind::Dir } else { EntryKind::File };
        // rclone lists Google Docs under their export type (.docx …) with size -1: that, not the MIME
        // type, gives them away on Google Drive
        let document =
            is_google_document(mime) || (self.kind == "drive" && kind == EntryKind::File && item["Size"].as_i64().is_some_and(|s| s < 0));
        FileEntry {
            kind,
            // Folders and exported documents have no size of their own (-1)
            size: if kind == EntryKind::File { item["Size"].as_i64().filter(|s| *s >= 0).map(|s| s as u64) } else { None },
            modified: item["ModTime"].as_str().and_then(|t| DateTime::parse_from_rfc3339(t).ok()).map(|t| t.with_timezone(&Utc)),
            source: self.id.clone(),
            flags: EntryFlags { hidden: name.starts_with('.'), not_transferable: document || same_name, same_name, ..Default::default() },
            path: locator.as_str().split(SAME_NAME).next().unwrap_or_default().to_owned(),
            locator,
            name,
        }
    }

    /// An entry whose name its folder holds more than once cannot be reached by path: refuse rather
    /// than act on whichever of them rclone would pick.
    fn plain(&self, at: &Locator) -> Result<()> {
        if !at.as_str().contains(SAME_NAME) {
            return Ok(());
        }
        let path = at.as_str().split(SAME_NAME).next().unwrap_or_default().to_owned();
        let name = Locator::new(path.clone()).name().to_owned();
        let target = format!("{}{}", self.fs(), path.trim_start_matches('/').rsplit_once('/').map(|(d, _)| d).unwrap_or(""));
        Err(Error::new(ErrorKind::Unsupported, format!("{}{}: several entries share this name", self.fs(), path.trim_start_matches('/'))).hint(
            "Several files here are called “{name}”, which Google Drive allows. FileDeck cannot tell them apart: rename them in Google Drive, or merge them with: rclone dedupe {folder}",
            &[("name", &name), ("folder", &target)],
        ))
    }

    fn root_entry(&self) -> FileEntry {
        FileEntry {
            name: "/".into(),
            path: "/".into(),
            locator: Locator::new("/"),
            kind: EntryKind::Dir,
            size: None,
            modified: None,
            source: self.id.clone(),
            flags: EntryFlags::default(),
        }
    }

    async fn info(&self, at: &Locator) -> Result<FileEntry> {
        self.plain(at)?;
        if rel(at).is_empty() {
            return Ok(self.root_entry());
        }
        let out = self.call("operations/stat", json!({ "fs": self.fs(), "remote": rel(at) })).await?;
        if out["item"].is_null() {
            return Err(Error::new(ErrorKind::NotFound, format!("{}{}: not found", self.fs(), rel(at))));
        }
        Ok(self.entry(&at.parent().unwrap_or_else(|| Locator::new("/")), &out["item"], false))
    }

    async fn exists(&self, at: &Locator) -> Result<bool> {
        match self.info(at).await {
            Ok(_) => Ok(true),
            Err(e) if e.is(ErrorKind::NotFound) => Ok(false),
            Err(e) => Err(e),
        }
    }

    async fn list_all(&self, dir: &Locator) -> Result<Vec<FileEntry>> {
        self.plain(dir)?;
        let _ = self.learn().await;
        let out = self.call("operations/list", json!({ "fs": self.fs(), "remote": rel(dir) })).await?;
        let items = out["list"].as_array().cloned().unwrap_or_default();
        let mut count: std::collections::HashMap<&str, usize> = std::collections::HashMap::new();
        for i in &items {
            *count.entry(i["Name"].as_str().unwrap_or_default()).or_default() += 1;
        }
        Ok(items.iter().map(|i| self.entry(dir, i, count[i["Name"].as_str().unwrap_or_default()] > 1)).collect())
    }

    /// A whole folder from one place on the remote to another, on the server where it can.
    async fn tree(&self, method: &str, from: &Locator, to: &Locator) -> Result<()> {
        let input = json!({
            "srcFs": format!("{}{}", self.fs(), rel(from)),
            "dstFs": format!("{}{}", self.fs(), rel(to)),
            "createEmptySrcDirs": true,
            "deleteEmptySrcDirs": true,
        });
        let r = self.rcd.job(method, input, |_, _| {}, &CancellationToken::new()).await;
        self.note(r)
    }
}

#[async_trait]
impl StorageProvider for RcloneProvider {
    fn id(&self) -> &SourceId {
        &self.id
    }

    fn capabilities(&self) -> Capabilities {
        Capabilities {
            local_paths: false,
            server_copy: self.feature("Copy"),
            server_move: self.feature("Move") || self.feature("DirMove"),
            trash: self.fs_without_trash().is_some(),
            dir_size: true,
            checksum: false,
            terminal: false,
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
        self.status.send_replace(SourceStatus::Connecting);
        *self.features.lock().unwrap_or_else(|p| p.into_inner()) = None;
        let r = self.learn().await;
        if let Err(e) = &r
            && !e.is(ErrorKind::AuthRequired)
            && !matches!(*self.status.borrow(), SourceStatus::Failed { .. })
        {
            self.status.send_replace(SourceStatus::Failed { error: e.clone() });
        }
        r
    }

    async fn disconnect(&self) {
        self.status.send_replace(SourceStatus::NotConnected);
    }

    async fn root(&self) -> Result<Locator> {
        Ok(Locator::new("/"))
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
        self.plain(parent)?;
        let at = parent.join(name);
        if self.exists(&at).await? {
            return Err(exists_error(name));
        }
        self.call("operations/mkdir", json!({ "fs": self.fs(), "remote": rel(&at) })).await?;
        // Bucket stores (S3 …) keep no empty folders: what was asked for is still the answer
        Ok(self.info(&at).await.unwrap_or(FileEntry {
            name: name.to_owned(),
            path: at.as_str().to_owned(),
            locator: at,
            kind: EntryKind::Dir,
            ..self.root_entry()
        }))
    }

    async fn rename(&self, at: &Locator, new_name: &str) -> Result<()> {
        check_name(new_name)?;
        self.plain(at)?;
        let to = at.parent().unwrap_or_else(|| Locator::new("/")).join(new_name);
        if self.exists(&to).await? {
            return Err(exists_error(new_name));
        }
        if self.info(at).await?.kind == EntryKind::Dir {
            return self.tree("sync/move", at, &to).await;
        }
        self.call("operations/movefile", json!({ "srcFs": self.fs(), "srcRemote": rel(at), "dstFs": self.fs(), "dstRemote": rel(&to) }))
            .await
            .map(|_| ())
    }

    async fn delete(&self, at: &Locator, mode: DeleteMode) -> Result<()> {
        self.plain(at)?;
        // Where the remote has a trash, deleting goes there unless asked otherwise (D8)
        let fs = match mode {
            DeleteMode::Permanent => self.fs_without_trash().unwrap_or_else(|| self.fs()),
            DeleteMode::Trash => self.fs(),
        };
        let method = if self.info(at).await?.kind == EntryKind::Dir { "operations/purge" } else { "operations/deletefile" };
        self.call(method, json!({ "fs": fs, "remote": rel(at) })).await.map(|_| ())
    }

    async fn download(&self, at: &Locator, to: &Path, progress: Progress, cancel: CancellationToken) -> Result<()> {
        let entry = self.info(at).await?;
        if entry.flags.not_transferable {
            return Err(Error::new(ErrorKind::NotTransferable, format!("{} is a Google document", entry.name))
                .hint("“{name}” is a Google Docs document. It can only be opened in the browser.", &[("name", &entry.name)]));
        }
        let _slot = self.transfers.acquire().await.map_err(|_| Error::cancelled())?;
        progress(0, entry.size);
        let dir = to.parent().unwrap_or(Path::new("/"));
        let name = to.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let input = json!({ "srcFs": self.fs(), "srcRemote": rel(at), "dstFs": local_fs(dir), "dstRemote": name });
        let r = self.rcd.job("operations/copyfile", input, |d, t| progress(d, t.or(entry.size)), &cancel).await;
        if r.is_err() {
            let _ = std::fs::remove_file(to);
        }
        self.note(r)?;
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
        self.plain(parent)?;
        let mut name = name.to_owned();
        let replacing = self.exists(&parent.join(&name)).await?;
        if replacing {
            match on_conflict {
                Conflict::Fail => return Err(exists_error(&name)),
                // rclone replaces the file (Google Drive keeps the old one as a revision)
                Conflict::Overwrite => {}
                Conflict::Rename => {
                    let taken: std::collections::HashSet<String> = self.list_all(parent).await?.into_iter().map(|e| e.name).collect();
                    name = (2..1000).map(|n| numbered_name(&name, n)).find(|n| !taken.contains(n)).ok_or_else(|| exists_error(&name))?;
                }
            }
        }
        let _slot = self.transfers.acquire().await.map_err(|_| Error::cancelled())?;
        let total = std::fs::metadata(from)?.len();
        progress(0, Some(total));
        let dir = from.parent().unwrap_or(Path::new("/"));
        let file = from.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let at = parent.join(&name);
        let input = json!({ "srcFs": local_fs(dir), "srcRemote": file, "dstFs": self.fs(), "dstRemote": rel(&at) });
        let r = self.rcd.job("operations/copyfile", input, |d, _| progress(d, Some(total)), &cancel).await;
        // A small file may be through before the stop arrives: a cancelled upload leaves nothing new.
        // A file it was to replace is not touched again: old or new, it is a whole file
        if let Err(e) = &r
            && e.is(ErrorKind::Cancelled)
            && !(replacing && matches!(on_conflict, Conflict::Overwrite))
        {
            let _ = self.rcd.call("operations/deletefile", json!({ "fs": self.fs(), "remote": rel(&at) }), QUICK).await;
        }
        self.note(r)?;
        progress(total, Some(total));
        self.info(&at).await
    }

    async fn server_copy(&self, at: &Locator, parent: &Locator, name: &str) -> Result<()> {
        check_name(name)?;
        self.plain(at)?;
        self.plain(parent)?;
        let to = parent.join(name);
        if self.exists(&to).await? {
            return Err(exists_error(name));
        }
        if self.info(at).await?.kind == EntryKind::Dir {
            return self.tree("sync/copy", at, &to).await;
        }
        let input = json!({ "srcFs": self.fs(), "srcRemote": rel(at), "dstFs": self.fs(), "dstRemote": rel(&to) });
        let r = self.rcd.job("operations/copyfile", input, |_, _| {}, &CancellationToken::new()).await;
        self.note(r)
    }

    async fn server_move(&self, at: &Locator, parent: &Locator) -> Result<()> {
        self.plain(at)?;
        self.plain(parent)?;
        let to = parent.join(at.name());
        if self.exists(&to).await? {
            return Err(exists_error(at.name()));
        }
        if self.info(at).await?.kind == EntryKind::Dir {
            return self.tree("sync/move", at, &to).await;
        }
        let input = json!({ "srcFs": self.fs(), "srcRemote": rel(at), "dstFs": self.fs(), "dstRemote": rel(&to) });
        let r = self.rcd.job("operations/movefile", input, |_, _| {}, &CancellationToken::new()).await;
        self.note(r)
    }

    async fn dir_size(&self, at: &Locator) -> Result<u64> {
        self.plain(at)?;
        let out = self.call("operations/size", json!({ "fs": format!("{}{}", self.fs(), rel(at)) })).await?;
        out["bytes"].as_i64().map(|b| b.max(0) as u64).ok_or_else(|| Error::new(ErrorKind::Protocol, "rclone size without bytes"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn provider(kind: &str) -> RcloneProvider {
        let rcd = Arc::new(Rcd::new("rclone".into(), "/dev/null".into(), Path::new("/tmp/none")));
        RcloneProvider::new(SourceId::new("rclone:G"), "G".into(), kind.into(), rcd)
    }

    #[test]
    fn items_become_entries() {
        let p = provider("drive");
        let dir = Locator::new("/Docs");
        let file = p.entry(
            &dir,
            &json!({"Name": "a.pdf", "Size": 12, "MimeType": "application/pdf", "ModTime": "2026-11-20T10:00:00.5+01:00", "IsDir": false}),
            false,
        );
        assert_eq!((file.locator.as_str(), file.kind, file.size), ("/Docs/a.pdf", EntryKind::File, Some(12)));
        assert_eq!(file.modified.unwrap().to_rfc3339(), "2026-11-20T09:00:00.500+00:00");
        let doc = p.entry(
            &dir,
            &json!({"Name": "Plan.docx", "Size": -1, "MimeType": "application/vnd.google-apps.document", "IsDir": false}),
            false,
        );
        assert!(doc.flags.not_transferable);
        assert_eq!(doc.size, None);
        let folder = p.entry(&dir, &json!({"Name": ".config", "Size": -1, "MimeType": "inode/directory", "IsDir": true}), false);
        assert_eq!((folder.kind, folder.flags.hidden, folder.flags.not_transferable), (EntryKind::Dir, true, false));
        let root = p.entry(&Locator::new("/"), &json!({"Name": "x", "IsDir": true}), false);
        assert_eq!(root.locator.as_str(), "/x");
        // What rclone really lists for a Google Doc: the export type, size -1
        let exported = json!({"Name": "Plan.docx", "Size": -1, "MimeType": "application/vnd.openxmlformats-officedocument.wordprocessingml.document", "IsDir": false, "ID": "1abc"});
        assert!(p.entry(&dir, &exported, false).flags.not_transferable);
        assert!(!provider("s3").entry(&dir, &exported, false).flags.not_transferable, "size -1 means a document only on Google Drive");
        // Two of the same name: told apart by ID, path as shown, nothing done with them
        let twin = p.entry(&dir, &exported, true);
        assert_eq!((twin.path.as_str(), twin.name.as_str()), ("/Docs/Plan.docx", "Plan.docx"));
        assert_eq!(twin.locator.as_str(), "/Docs/Plan.docx\u{0}1abc");
        assert!(twin.flags.same_name && twin.flags.not_transferable);
        let e = p.plain(&twin.locator).unwrap_err();
        assert_eq!(e.kind, ErrorKind::Unsupported);
        assert_eq!(e.hint.unwrap().params["folder"], "G:Docs");
        assert!(p.plain(&file.locator).is_ok());
    }

    #[test]
    fn trash_by_type() {
        assert_eq!(provider("drive").fs_without_trash().as_deref(), Some("G,use_trash=false:"));
        assert_eq!(provider("onedrive").fs_without_trash().as_deref(), Some("G,hard_delete=true:"));
        assert_eq!(provider("s3").fs_without_trash(), None);
        assert!(!provider("s3").capabilities().trash);
    }

    #[test]
    fn sign_in_hint_names_the_remote() {
        let e = provider("drive").explain(rcd::error_from("couldn't fetch token: invalid_grant", "operations/list"));
        let hint = e.hint.unwrap();
        assert_eq!(hint.params["remote"], "G");
    }
}
