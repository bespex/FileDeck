//! The one interface every kind of source implements (docs/architektur.md, section 3). Transfers go
//! through local files: that fits the Proton CLI, which only knows files, and makes every route the same
//! (local↔remote directly, remote↔remote over the bridge, D9).

pub mod local;
pub mod proton;
pub mod sftp;

use crate::error::{Error, ErrorKind, Result};
use crate::model::*;
use async_trait::async_trait;
use futures::stream::BoxStream;
use serde::Serialize;
use std::path::Path;
use tokio::sync::watch;
use tokio_util::sync::CancellationToken;

/// How many entries a listing hands over at once: big directories show up at once.
pub const LIST_BATCH: usize = 500;

/// What a source can do beyond the common operations. Core and interface ask these, never the kind
/// of the source (AGENTS.md, "Kapselung").
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Capabilities {
    /// Locators are paths on this machine: transfers read and write them directly.
    pub local_paths: bool,
    pub server_copy: bool,
    pub server_move: bool,
    pub trash: bool,
    pub dir_size: bool,
    pub checksum: bool,
}

#[async_trait]
pub trait StorageProvider: Send + Sync {
    fn id(&self) -> &SourceId;
    fn capabilities(&self) -> Capabilities;
    fn status(&self) -> SourceStatus;
    /// Follows the status, for the Quai.
    fn watch_status(&self) -> watch::Receiver<SourceStatus>;

    /// Connects now (operations also connect on their own when needed).
    async fn connect(&self) -> Result<()>;
    async fn disconnect(&self);

    /// Where the source starts: the home directory, `/my-files`.
    async fn root(&self) -> Result<Locator>;

    /// The entries of `dir` in batches of about `LIST_BATCH`.
    fn list(&self, dir: &Locator) -> BoxStream<'_, Result<Vec<FileEntry>>>;
    async fn stat(&self, at: &Locator) -> Result<FileEntry>;
    async fn mkdir(&self, parent: &Locator, name: &str) -> Result<FileEntry>;
    /// Renames in place; fails with `AlreadyExists` when the new name is taken.
    async fn rename(&self, at: &Locator, new_name: &str) -> Result<()>;
    async fn delete(&self, at: &Locator, mode: DeleteMode) -> Result<()>;

    /// Copies the file `at` to the local path `to` (created or replaced). A partial file is removed
    /// on error and on cancel.
    async fn download(&self, at: &Locator, to: &Path, progress: Progress, cancel: CancellationToken) -> Result<()>;
    /// Copies the local file `from` into `parent` as `name`. Nothing half-written is ever visible under
    /// the target name.
    async fn upload(
        &self,
        from: &Path,
        parent: &Locator,
        name: &str,
        on_conflict: Conflict,
        progress: Progress,
        cancel: CancellationToken,
    ) -> Result<FileEntry>;

    /// Copies `at` (file or folder) into `parent` as `name` without a detour over this machine.
    async fn server_copy(&self, _at: &Locator, _parent: &Locator, _name: &str) -> Result<()> {
        Err(Error::unsupported("copying on the server"))
    }
    /// Moves `at` into `parent`, keeping its name.
    async fn server_move(&self, _at: &Locator, _parent: &Locator) -> Result<()> {
        Err(Error::unsupported("moving on the server"))
    }
    /// The size of a folder with everything in it, in bytes.
    async fn dir_size(&self, _at: &Locator) -> Result<u64> {
        Err(Error::unsupported("folder sizes"))
    }
    /// SHA-256 of a file, lower-case hex.
    async fn checksum(&self, _at: &Locator) -> Result<String> {
        Err(Error::unsupported("checksums"))
    }
}

/// A name for a new or renamed node: not empty, not `.` or `..`, no `/` and no NUL.
pub fn check_name(name: &str) -> Result<()> {
    if name.is_empty() || name == "." || name == ".." || name.contains('/') || name.contains('\0') {
        return Err(Error::new(ErrorKind::InvalidName, format!("invalid name {name:?}"))
            .hint("A name must not be empty and must not contain “/”.", &[]));
    }
    Ok(())
}

/// The n-th name for "keep both": `report.pdf` → `report (2).pdf`, `.bashrc` → `.bashrc (2)`.
pub fn numbered_name(name: &str, n: u32) -> String {
    match name.rfind('.') {
        Some(dot) if dot > 0 => format!("{} ({n}){}", &name[..dot], &name[dot..]),
        _ => format!("{name} ({n})"),
    }
}

/// The error for a target name that is taken.
pub fn exists_error(name: &str) -> Error {
    Error::new(ErrorKind::AlreadyExists, format!("{name} already exists")).hint("“{name}” already exists here.", &[("name", name)])
}

/// Size of the blocks a transfer moves at a time.
pub(crate) const CHUNK: usize = 256 * 1024;

/// Copies `reader` to `writer` block by block, reports progress and stops on cancel. The caller
/// cleans up what was written.
pub(crate) async fn copy_with_progress<R, W>(
    reader: &mut R,
    writer: &mut W,
    total: Option<u64>,
    progress: &Progress,
    cancel: &CancellationToken,
) -> Result<u64>
where
    R: tokio::io::AsyncRead + Unpin,
    W: tokio::io::AsyncWrite + Unpin,
{
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let mut buf = vec![0u8; CHUNK];
    let mut done = 0u64;
    progress(0, total);
    loop {
        let n = tokio::select! {
            biased;
            _ = cancel.cancelled() => return Err(Error::cancelled()),
            n = reader.read(&mut buf) => n?,
        };
        if n == 0 {
            break;
        }
        tokio::select! {
            biased;
            _ = cancel.cancelled() => return Err(Error::cancelled()),
            r = writer.write_all(&buf[..n]) => r?,
        }
        done += n as u64;
        progress(done, total);
    }
    writer.flush().await?;
    Ok(done)
}

/// A unique name for a file being written, next to its target and hidden.
pub(crate) fn part_name(name: &str) -> String {
    let tag = uuid::Uuid::new_v4().simple().to_string();
    format!(".{name}.quaideck-part-{}", &tag[..8])
}

/// Whether a name is one of our unfinished files (they never show in a listing).
pub fn is_part_name(name: &str) -> bool {
    name.starts_with('.') && name.contains(".quaideck-part-")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbered() {
        assert_eq!(numbered_name("report.pdf", 2), "report (2).pdf");
        assert_eq!(numbered_name(".bashrc", 3), ".bashrc (3)");
        assert_eq!(numbered_name("Makefile", 2), "Makefile (2)");
        assert_eq!(numbered_name("a.tar.gz", 2), "a.tar (2).gz");
    }

    #[test]
    fn names() {
        assert!(check_name("Grüße und Leerzeichen.txt").is_ok());
        for bad in ["", ".", "..", "a/b", "a\0b"] {
            assert_eq!(check_name(bad).unwrap_err().kind, ErrorKind::InvalidName);
        }
    }
}
