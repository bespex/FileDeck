//! SSH servers over SFTP (M2). One SSH connection per host carries an SFTP session; it is opened on
//! first use, kept alive and opened again after it broke. Only SFTP by default, so it works on Storage
//! Boxes too; shell commands only where the user allowed them for the host (D7).

mod connect;
pub mod diagnose;
pub mod keys;
pub mod keysetup;
pub mod known_hosts;
mod server_ops;
pub mod target;

use super::*;
use crate::ask::{Answer, Asker, Question};
use crate::secrets::SecretCache;
use chrono::{DateTime, Utc};
use connect::{Ctx, Session};
use futures::StreamExt;
use russh_sftp::client::SftpSession;
use russh_sftp::client::error::Error as SftpError;
use russh_sftp::client::fs::Metadata;
use russh_sftp::protocol::StatusCode;
use std::sync::Arc;
use std::sync::atomic::{AtomicU8, Ordering};
pub use target::{AgentChoice, SshTarget};
use tokio::sync::{Mutex, Semaphore};

/// How to find the server: by its name in ~/.ssh/config (read anew on every connect), or fixed.
#[derive(Clone, Debug)]
pub enum TargetSpec {
    Alias(String),
    Fixed(Box<SshTarget>),
}

#[derive(Clone, Debug, Default)]
pub struct SftpOptions {
    /// D7: `cp -r`, `du` and `sha256sum` on this host.
    pub shell_allowed: bool,
}

struct Conn {
    session: Session,
    sftp: SftpSession,
    /// The hops of ProxyJump: they carry `session` and must live as long.
    _hops: Vec<Session>,
}

const COPY_DATA_UNKNOWN: u8 = 0;
const COPY_DATA_YES: u8 = 1;
const COPY_DATA_NO: u8 = 2;

/// At most this many up- and downloads at once per host.
const TRANSFERS: usize = 4;

pub struct SftpProvider {
    id: SourceId,
    spec: TargetSpec,
    options: SftpOptions,
    asker: Arc<dyn Asker>,
    secrets: Arc<SecretCache>,
    conn: Mutex<Option<Arc<Conn>>>,
    status: Arc<watch::Sender<SourceStatus>>,
    copy_data: AtomicU8,
    transfers: Semaphore,
}

/// Passes questions on and shows in the source bar that the source waits for the user meanwhile.
struct StatusAsker {
    inner: Arc<dyn Asker>,
    status: Arc<watch::Sender<SourceStatus>>,
}

#[async_trait]
impl Asker for StatusAsker {
    async fn ask(&self, question: Question) -> Answer {
        let reason = match question {
            Question::HostKey { .. } => NeedsUser::HostKey,
            Question::Conflict { .. } => return self.inner.ask(question).await,
            _ => NeedsUser::Password,
        };
        self.status.send_replace(SourceStatus::NeedsUser { reason });
        let answer = self.inner.ask(question).await;
        self.status.send_replace(SourceStatus::Connecting);
        answer
    }
}

pub(crate) fn sftp_error(e: SftpError, path: &str) -> Error {
    match e {
        SftpError::Status(s) => {
            let kind = match s.status_code {
                StatusCode::NoSuchFile => ErrorKind::NotFound,
                StatusCode::PermissionDenied => ErrorKind::PermissionDenied,
                StatusCode::OpUnsupported => ErrorKind::Unsupported,
                StatusCode::NoConnection | StatusCode::ConnectionLost => ErrorKind::Unreachable,
                _ => ErrorKind::Io,
            };
            let error = Error::new(kind, format!("{path}: {} ({})", s.error_message, s.status_code));
            if kind == ErrorKind::PermissionDenied {
                error.hint("You have no permission for “{path}” on this server.", &[("path", path)])
            } else {
                error
            }
        }
        SftpError::Timeout => Error::new(ErrorKind::Timeout, format!("{path}: the server did not answer in time")),
        SftpError::IO(m) => Error::new(ErrorKind::Unreachable, format!("{path}: {m}")),
        other => Error::new(ErrorKind::Protocol, format!("{path}: {other}")),
    }
}

fn entry_kind(meta: &Metadata) -> EntryKind {
    let t = meta.file_type();
    if t.is_dir() {
        EntryKind::Dir
    } else if t.is_file() {
        EntryKind::File
    } else if t.is_symlink() {
        EntryKind::Symlink { target: None }
    } else {
        EntryKind::Other
    }
}

/// Runs `$body` with the connection `$c`; once more on a fresh connection if the first try lost it.
/// Only for reading: writing is never repeated on its own. (A macro: async closures are not `Send`.)
macro_rules! reading {
    ($self:ident, |$c:ident| $body:expr) => {{
        let $c = $self.conn().await?;
        match $body {
            Ok(v) => Ok(v),
            Err(e) if $self.lost(&$c, &e).await => {
                let $c = $self.conn().await?;
                $body
            }
            Err(e) => Err(e),
        }
    }};
}

impl SftpProvider {
    pub fn new(id: SourceId, spec: TargetSpec, options: SftpOptions, asker: Arc<dyn Asker>, secrets: Arc<SecretCache>) -> Self {
        let status = Arc::new(watch::Sender::new(SourceStatus::NotConnected));
        Self {
            id,
            spec,
            options,
            asker: Arc::new(StatusAsker { inner: asker, status: status.clone() }),
            secrets,
            conn: Mutex::new(None),
            status,
            copy_data: AtomicU8::new(COPY_DATA_UNKNOWN),
            transfers: Semaphore::new(TRANSFERS),
        }
    }

    /// The open connection, or a new one. Callers wait while one is being made: one login per host.
    async fn conn(&self) -> Result<Arc<Conn>> {
        let mut slot = self.conn.lock().await;
        if let Some(c) = slot.as_ref()
            && !c.session.is_closed()
        {
            return Ok(c.clone());
        }
        *slot = None;
        self.status.send_replace(SourceStatus::Connecting);
        match self.open().await {
            Ok(c) => {
                let c = Arc::new(c);
                *slot = Some(c.clone());
                self.status.send_replace(SourceStatus::Ready);
                Ok(c)
            }
            Err(e) => {
                // The user said no (to a password or a host key): not an error of the source
                let declined = e.is(ErrorKind::Cancelled) || e.is(ErrorKind::HostKeyUnknown);
                let status = if declined { SourceStatus::NotConnected } else { SourceStatus::Failed { error: e.clone() } };
                self.status.send_replace(status);
                Err(e)
            }
        }
    }

    async fn open(&self) -> Result<Conn> {
        let target = match &self.spec {
            TargetSpec::Alias(alias) => SshTarget::resolve(alias).await?,
            TargetSpec::Fixed(t) => (**t).clone(),
        };
        let ctx = Ctx { source: &self.id, asker: self.asker.clone(), secrets: &self.secrets };
        let (session, hops) = connect::connect(&target, &ctx).await?;
        let sftp = connect::open_sftp(&session, &target.hostname).await?;
        Ok(Conn { session, sftp, _hops: hops })
    }

    /// After an error: was the connection lost? Then it is dropped, and the next call connects anew.
    async fn lost(&self, c: &Arc<Conn>, e: &Error) -> bool {
        let lost = c.session.is_closed() || matches!(e.kind, ErrorKind::Timeout | ErrorKind::Unreachable);
        if lost {
            let mut slot = self.conn.lock().await;
            if slot.as_ref().is_some_and(|s| Arc::ptr_eq(s, c)) {
                *slot = None;
                self.status.send_replace(SourceStatus::NotConnected);
            }
        }
        lost
    }

    fn entry(&self, path: &str, name: String, meta: &Metadata, target: Option<LinkTarget>) -> FileEntry {
        let mut kind = entry_kind(meta);
        if let EntryKind::Symlink { .. } = kind {
            kind = EntryKind::Symlink { target };
        }
        FileEntry {
            flags: EntryFlags { hidden: name.starts_with('.'), ..Default::default() },
            name,
            path: path.to_owned(),
            locator: Locator::new(path),
            size: (kind == EntryKind::File).then_some(meta.size).flatten(),
            modified: meta.mtime.and_then(|t| DateTime::<Utc>::from_timestamp(t as i64, 0)),
            kind,
            source: self.id.clone(),
        }
    }

    async fn link_target(sftp: &SftpSession, path: &str) -> Option<LinkTarget> {
        let meta = sftp.metadata(path).await.ok()?;
        Some(match entry_kind(&meta) {
            EntryKind::Dir => LinkTarget::Dir,
            EntryKind::File => LinkTarget::File,
            _ => LinkTarget::Other,
        })
    }

    async fn read_dir(&self, c: &Conn, dir: &Locator) -> Result<Vec<FileEntry>> {
        let entries = c.sftp.read_dir(dir.as_str()).await.map_err(|e| sftp_error(e, dir.as_str()))?;
        let mut out = Vec::new();
        for e in entries {
            let name = e.file_name();
            if is_part_name(&name) {
                continue;
            }
            let path = dir.join(&name).0;
            let meta = e.metadata();
            let target = if meta.file_type().is_symlink() { Self::link_target(&c.sftp, &path).await } else { None };
            out.push(self.entry(&path, name, &meta, target));
        }
        Ok(out)
    }

    async fn stat_on(&self, c: &Conn, at: &Locator) -> Result<FileEntry> {
        let meta = c.sftp.symlink_metadata(at.as_str()).await.map_err(|e| sftp_error(e, at.as_str()))?;
        let target = if meta.file_type().is_symlink() { Self::link_target(&c.sftp, at.as_str()).await } else { None };
        let name = if at.name().is_empty() { "/".to_owned() } else { at.name().to_owned() };
        Ok(self.entry(at.as_str(), name, &meta, target))
    }

    async fn exists(c: &Conn, path: &str) -> bool {
        c.sftp.symlink_metadata(path).await.is_ok()
    }

    /// Notes a lost connection after a writing operation; writing is never repeated on its own.
    async fn settle<T>(&self, c: &Arc<Conn>, r: Result<T>) -> Result<T> {
        if let Err(e) = &r {
            self.lost(c, e).await;
        }
        r
    }

    async fn remove_tree(c: &Conn, root: &str) -> Result<()> {
        let mut work = vec![(root.to_owned(), false)];
        while let Some((path, emptied)) = work.pop() {
            if emptied {
                c.sftp.remove_dir(&path).await.map_err(|e| sftp_error(e, &path))?;
                continue;
            }
            let meta = c.sftp.symlink_metadata(&path).await.map_err(|e| sftp_error(e, &path))?;
            if meta.file_type().is_dir() {
                work.push((path.clone(), true));
                for e in c.sftp.read_dir(&path).await.map_err(|e| sftp_error(e, &path))? {
                    work.push((format!("{path}/{}", e.file_name()), false));
                }
            } else {
                c.sftp.remove_file(&path).await.map_err(|e| sftp_error(e, &path))?;
            }
        }
        Ok(())
    }

    // The trait's upload with the connection in front
    #[allow(clippy::too_many_arguments)]
    async fn upload_on(
        &self,
        c: &Conn,
        from: &Path,
        parent: &Locator,
        name: &str,
        on_conflict: Conflict,
        progress: Progress,
        cancel: CancellationToken,
    ) -> Result<FileEntry> {
        let mut target = parent.join(name);
        let mut replace = false;
        if Self::exists(c, target.as_str()).await {
            match on_conflict {
                Conflict::Fail => return Err(exists_error(name)),
                Conflict::Overwrite => replace = true,
                Conflict::Rename => {
                    let free = futures::stream::iter(2..1000)
                        .filter_map(|n| async move {
                            let candidate = parent.join(&numbered_name(name, n));
                            (!Self::exists(c, candidate.as_str()).await).then_some(candidate)
                        })
                        .boxed()
                        .next()
                        .await;
                    target = free.ok_or_else(|| exists_error(name))?;
                }
            }
        }
        let part = parent.join(&part_name(name));
        let mut src = tokio::fs::File::open(from).await?;
        let total = src.metadata().await?.len();
        let written = async {
            let mut dst = c.sftp.create(part.as_str()).await.map_err(|e| sftp_error(e, part.as_str()))?;
            copy_with_progress(&mut src, &mut dst, Some(total), &progress, &cancel).await?;
            dst.shutdown().await?;
            drop(dst);
            if replace {
                // Atomic where the server can; otherwise the old file goes first
                let atomic = c.sftp.posix_rename(part.as_str(), target.as_str()).await.map_err(|e| sftp_error(e, target.as_str()))?;
                if atomic {
                    return Ok(());
                }
                c.sftp.remove_file(target.as_str()).await.map_err(|e| sftp_error(e, target.as_str()))?;
            }
            c.sftp.rename(part.as_str(), target.as_str()).await.map_err(|e| sftp_error(e, target.as_str()))
        };
        if let Err(e) = written.await {
            let _ = c.sftp.remove_file(part.as_str()).await;
            return Err(e);
        }
        self.stat_on(c, &target).await
    }

    fn shell(&self) -> Result<()> {
        if self.options.shell_allowed {
            Ok(())
        } else {
            Err(Error::unsupported("shell commands")
                .hint("Shell commands are off for this server. Switch on “Allow shell commands” in its settings.", &[]))
        }
    }
}

use tokio::io::AsyncWriteExt;

#[async_trait]
impl StorageProvider for SftpProvider {
    fn id(&self) -> &SourceId {
        &self.id
    }

    fn capabilities(&self) -> Capabilities {
        let shell = self.options.shell_allowed;
        Capabilities {
            local_paths: false,
            server_copy: shell || self.copy_data.load(Ordering::Relaxed) != COPY_DATA_NO,
            server_move: true,
            trash: false,
            dir_size: shell,
            checksum: shell,
            terminal: true,
            versions: false,
        }
    }

    /// `ssh -t` to the host the way the terminal reaches it: the alias (so ~/.ssh/config applies), or
    /// the parts of an own server.
    fn shell_at(&self, dir: &Locator) -> Option<ShellAt> {
        let mut command = vec!["ssh".to_owned(), "-t".to_owned()];
        match &self.spec {
            TargetSpec::Alias(alias) => command.push(alias.clone()),
            TargetSpec::Fixed(t) => command.extend(target::ssh_args(t)),
        }
        command.push(server_ops::terminal_script(dir.as_str()));
        Some(ShellAt { cwd: None, command })
    }

    fn status(&self) -> SourceStatus {
        self.status.borrow().clone()
    }

    fn watch_status(&self) -> watch::Receiver<SourceStatus> {
        self.status.subscribe()
    }

    async fn connect(&self) -> Result<()> {
        self.conn().await.map(|_| ())
    }

    async fn disconnect(&self) {
        if let Some(c) = self.conn.lock().await.take() {
            let _ = c.session.disconnect(russh::Disconnect::ByApplication, "", "en").await;
        }
        self.status.send_replace(SourceStatus::NotConnected);
    }

    async fn root(&self) -> Result<Locator> {
        reading!(self, |c| c.sftp.canonicalize(".").await.map(Locator::new).map_err(|e| sftp_error(e, ".")))
    }

    fn list(&self, dir: &Locator) -> BoxStream<'_, Result<Vec<FileEntry>>> {
        let dir = dir.clone();
        futures::stream::once(async move { reading!(self, |c| self.read_dir(&c, &dir).await) })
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
        reading!(self, |c| self.stat_on(&c, at).await)
    }

    async fn read_link(&self, at: &Locator) -> Result<String> {
        reading!(self, |c| c.sftp.read_link(at.as_str()).await.map_err(|e| sftp_error(e, at.as_str())))
    }

    async fn mkdir(&self, parent: &Locator, name: &str) -> Result<FileEntry> {
        check_name(name)?;
        let c = self.conn().await?;
        let path = parent.join(name);
        let r = match c.sftp.create_dir(path.as_str()).await {
            Ok(()) => self.stat_on(&c, &path).await,
            // OpenSSH answers a taken name with a plain "Failure"
            Err(_) if Self::exists(&c, path.as_str()).await => Err(exists_error(name)),
            Err(e) => Err(sftp_error(e, path.as_str())),
        };
        self.settle(&c, r).await
    }

    async fn rename(&self, at: &Locator, new_name: &str) -> Result<()> {
        check_name(new_name)?;
        let parent = at.parent().ok_or_else(|| Error::new(ErrorKind::InvalidName, "the root cannot be renamed"))?;
        let to = parent.join(new_name);
        let c = self.conn().await?;
        let r = if Self::exists(&c, to.as_str()).await {
            Err(exists_error(new_name))
        } else {
            c.sftp.rename(at.as_str(), to.as_str()).await.map_err(|e| sftp_error(e, at.as_str()))
        };
        self.settle(&c, r).await
    }

    async fn delete(&self, at: &Locator, mode: DeleteMode) -> Result<()> {
        if mode == DeleteMode::Trash {
            return Err(Error::unsupported("the trash").hint("Servers have no trash: deleting here is for good.", &[]));
        }
        let c = self.conn().await?;
        let r = if self.options.shell_allowed {
            // `rm -rf` is quiet about a missing path: ask first, so "not found" stays an error
            match c.sftp.symlink_metadata(at.as_str()).await {
                Ok(_) => server_ops::remove_with_shell(&c.session, at.as_str()).await,
                Err(e) => Err(sftp_error(e, at.as_str())),
            }
        } else {
            Self::remove_tree(&c, at.as_str()).await
        };
        self.settle(&c, r).await
    }

    async fn download(&self, at: &Locator, to: &Path, progress: Progress, cancel: CancellationToken) -> Result<()> {
        let _slot = self.transfers.acquire().await.map_err(|_| Error::cancelled())?;
        let c = self.conn().await?;
        let r = async {
            let mut src = c.sftp.open(at.as_str()).await.map_err(|e| sftp_error(e, at.as_str()))?;
            let total = src.metadata().await.ok().and_then(|m| m.size);
            let mut dst = tokio::fs::File::create(to).await?;
            let copied = copy_with_progress(&mut src, &mut dst, total, &progress, &cancel).await;
            drop(dst);
            if copied.is_err() {
                let _ = tokio::fs::remove_file(to).await;
            }
            copied.map(|_| ())
        }
        .await;
        self.settle(&c, r).await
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
        let _slot = self.transfers.acquire().await.map_err(|_| Error::cancelled())?;
        let c = self.conn().await?;
        let r = self.upload_on(&c, from, parent, name, on_conflict, progress, cancel).await;
        self.settle(&c, r).await
    }

    async fn server_copy(&self, at: &Locator, parent: &Locator, name: &str) -> Result<()> {
        check_name(name)?;
        let to = parent.join(name);
        let c = self.conn().await?;
        if Self::exists(&c, to.as_str()).await {
            return Err(exists_error(name));
        }
        let r = if self.options.shell_allowed {
            server_ops::copy_with_shell(&c.session, at.as_str(), to.as_str()).await
        } else if self.copy_data.load(Ordering::Relaxed) == COPY_DATA_NO {
            Err(Error::unsupported("copy-data"))
        } else {
            let r = server_ops::copy_with_copy_data(&c.session, &c.sftp, at.as_str(), to.as_str()).await;
            let known = if r.as_ref().is_err_and(|e| e.is(ErrorKind::Unsupported)) { COPY_DATA_NO } else { COPY_DATA_YES };
            self.copy_data.store(known, Ordering::Relaxed);
            if r.is_err() && known == COPY_DATA_YES {
                // Half a copy must not stay behind
                let _ = Self::remove_tree(&c, to.as_str()).await;
            }
            r
        };
        self.settle(&c, r).await
    }

    async fn server_move(&self, at: &Locator, parent: &Locator) -> Result<()> {
        let to = parent.join(at.name());
        let c = self.conn().await?;
        let r = if Self::exists(&c, to.as_str()).await {
            Err(exists_error(at.name()))
        } else {
            c.sftp.rename(at.as_str(), to.as_str()).await.map_err(|e| sftp_error(e, at.as_str()))
        };
        self.settle(&c, r).await
    }

    async fn dir_size(&self, at: &Locator) -> Result<u64> {
        self.shell()?;
        reading!(self, |c| server_ops::dir_size(&c.session, at.as_str()).await)
    }

    async fn checksum(&self, at: &Locator) -> Result<String> {
        self.shell()?;
        reading!(self, |c| server_ops::checksum(&c.session, at.as_str()).await)
    }
}
