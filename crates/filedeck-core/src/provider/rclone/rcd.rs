//! One `rclone rcd` for all rclone sources: started on first use as a child of FileDeck, on a Unix
//! socket in a private folder (no TCP port, so no other user and no web page can reach it), started
//! again when it went away. Calls are plain HTTP/1.0 POSTs with JSON (rclone's remote control API,
//! https://rclone.org/rc/); HTTP/1.0 makes the server close after the body, so no chunked reading.

use crate::error::{Error, ErrorKind, Result};
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::UnixStream;
use tokio::process::{Child, Command};
use tokio::sync::Mutex;
use tokio_util::sync::CancellationToken;

/// Metadata calls; a big folder on a slow cloud can take a while to list.
pub const QUICK: Duration = Duration::from_secs(90);
/// How long the daemon may take to open its socket.
const START: Duration = Duration::from_secs(10);
/// How often a running job is asked how far it is.
const POLL: Duration = Duration::from_millis(300);

pub struct Rcd {
    bin: PathBuf,
    config: PathBuf,
    socket: PathBuf,
    child: Mutex<Option<Child>>,
    groups: AtomicU64,
}

impl Rcd {
    /// `dir`: a folder only this user can enter; the socket goes there.
    pub fn new(bin: PathBuf, config: PathBuf, dir: &Path) -> Self {
        Self { bin, config, socket: dir.join("rclone.sock"), child: Mutex::new(None), groups: AtomicU64::new(1) }
    }

    /// Starts the daemon unless it runs and answers.
    async fn ensure(&self) -> Result<()> {
        let mut child = self.child.lock().await;
        if let Some(c) = child.as_mut()
            && c.try_wait().ok().flatten().is_none()
            && UnixStream::connect(&self.socket).await.is_ok()
        {
            return Ok(());
        }
        if let Some(mut old) = child.take() {
            let _ = old.kill().await;
        }
        let dir = self.socket.parent().unwrap_or(Path::new("/"));
        std::fs::create_dir_all(dir)?;
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700))?;
        }
        let _ = std::fs::remove_file(&self.socket);
        let mut cmd = Command::new(&self.bin);
        cmd.arg("rcd")
            .arg("--rc-addr")
            .arg(format!("unix://{}", self.socket.display()))
            .arg("--rc-no-auth")
            .arg("--config")
            .arg(&self.config)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .kill_on_drop(true);
        // The daemon ends with FileDeck, also when FileDeck is killed
        // SAFETY: prctl is async-signal-safe and only touches the new process
        unsafe {
            cmd.pre_exec(|| {
                libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGTERM);
                Ok(())
            });
        }
        let spawned = cmd.spawn().map_err(|e| {
            Error::new(ErrorKind::Unreachable, format!("{}: {e}", self.bin.display()))
                .hint("rclone could not be started ({path}).", &[("path", &self.bin.display().to_string())])
        })?;
        *child = Some(spawned);
        let until = tokio::time::Instant::now() + START;
        while tokio::time::Instant::now() < until {
            if UnixStream::connect(&self.socket).await.is_ok() {
                return Ok(());
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        Err(Error::new(ErrorKind::Timeout, "rclone rcd did not open its socket").hint("rclone did not start in time.", &[]))
    }

    /// One call with a time limit.
    pub async fn call(&self, method: &str, input: Value, limit: Duration) -> Result<Value> {
        self.ensure().await?;
        match tokio::time::timeout(limit, post(&self.socket, method, &input)).await {
            Ok(r) => r,
            Err(_) => {
                Err(Error::new(ErrorKind::Timeout, format!("rclone {method}: no answer")).hint("The cloud storage does not answer.", &[]))
            }
        }
    }

    /// Runs a copy or move as a job of rclone's, telling progress and stopping it on `cancel`.
    pub async fn job(&self, method: &str, mut input: Value, progress: impl Fn(u64, Option<u64>), cancel: &CancellationToken) -> Result<()> {
        let group = format!("filedeck-{}", self.groups.fetch_add(1, Ordering::Relaxed));
        input["_async"] = Value::Bool(true);
        input["_group"] = Value::String(group.clone());
        let started = self.call(method, input, QUICK).await?;
        let id = started["jobid"].as_u64().ok_or_else(|| Error::new(ErrorKind::Protocol, "rclone: job without id"))?;
        let result = loop {
            tokio::select! {
                _ = cancel.cancelled() => {
                    let _ = self.call("job/stop", serde_json::json!({ "jobid": id }), QUICK).await;
                    // job/stop answers before the job has ended; rclone removes its ".partial" file only
                    // then. Waiting for the end (briefly) means a cancelled transfer leaves nothing behind
                    let deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(3);
                    while tokio::time::Instant::now() < deadline {
                        match self.call("job/status", serde_json::json!({ "jobid": id }), QUICK).await {
                            Ok(st) if st["finished"].as_bool() != Some(true) => tokio::time::sleep(std::time::Duration::from_millis(50)).await,
                            _ => break,
                        }
                    }
                    break Err(Error::cancelled());
                }
                _ = tokio::time::sleep(POLL) => {}
            }
            if let Ok(stats) = self.call("core/stats", serde_json::json!({ "group": group }), QUICK).await {
                let done = stats["bytes"].as_u64().unwrap_or(0);
                progress(done, stats["totalBytes"].as_u64().filter(|t| *t > 0));
            }
            let status = self.call("job/status", serde_json::json!({ "jobid": id }), QUICK).await?;
            if status["finished"].as_bool() == Some(true) {
                break if status["success"].as_bool() == Some(true) {
                    Ok(())
                } else {
                    Err(error_from(status["error"].as_str().unwrap_or("failed"), method))
                };
            }
        };
        // rclone keeps the numbers of every group until told otherwise
        let _ = self.call("core/stats-delete", serde_json::json!({ "group": group }), QUICK).await;
        result
    }
}

async fn post(socket: &Path, method: &str, input: &Value) -> Result<Value> {
    let lost =
        |e: std::io::Error| Error::new(ErrorKind::Unreachable, format!("rclone socket: {e}")).hint("Lost the connection to rclone.", &[]);
    let mut stream = UnixStream::connect(socket).await.map_err(lost)?;
    let body = serde_json::to_vec(input).map_err(|e| Error::new(ErrorKind::Protocol, e.to_string()))?;
    let head =
        format!("POST /{method} HTTP/1.0\r\nHost: rclone\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n", body.len());
    stream.write_all(head.as_bytes()).await.map_err(lost)?;
    stream.write_all(&body).await.map_err(lost)?;
    let mut answer = Vec::new();
    stream.read_to_end(&mut answer).await.map_err(lost)?;
    let split =
        answer.windows(4).position(|w| w == b"\r\n\r\n").ok_or_else(|| Error::new(ErrorKind::Protocol, "rclone: no HTTP answer"))?;
    let status: u16 = String::from_utf8_lossy(&answer[..split]).split_whitespace().nth(1).and_then(|s| s.parse().ok()).unwrap_or(0);
    let value: Value =
        serde_json::from_slice(&answer[split + 4..]).map_err(|e| Error::new(ErrorKind::Protocol, format!("rclone {method}: {e}")))?;
    if status == 200 { Ok(value) } else { Err(error_from(value["error"].as_str().unwrap_or("failed"), method)) }
}

/// rclone's error texts → the error kinds the window understands. The remote's name is filled in by
/// the provider (it knows it) for the sign-in hint.
pub fn error_from(text: &str, method: &str) -> Error {
    let t = text.to_lowercase();
    let kind =
        if ["invalid_grant", "token expired", "couldn't fetch token", "empty token", "unauthorized", "401", "invalid_client", "reconnect"]
            .iter()
            .any(|w| t.contains(w))
        {
            ErrorKind::AuthRequired
        } else if ["not found", "doesn't exist", "no such file", "is a file not a directory", "dir not found", "object not found"]
            .iter()
            .any(|w| t.contains(w))
        {
            ErrorKind::NotFound
        } else if t.contains("context canceled") {
            ErrorKind::Cancelled
        } else if t.contains("quota") || t.contains("storage full") || t.contains("no space") {
            ErrorKind::NoSpace
        } else if t.contains("permission denied") || t.contains("403") || t.contains("forbidden") {
            ErrorKind::PermissionDenied
        } else if ["no such host", "connection refused", "network is unreachable", "dial tcp", "i/o timeout", "tls handshake"]
            .iter()
            .any(|w| t.contains(w))
        {
            ErrorKind::Unreachable
        } else {
            ErrorKind::Io
        };
    Error::new(kind, format!("rclone {method}: {text}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn errors() {
        let e = |t: &str| error_from(t, "operations/list").kind;
        assert_eq!(
            e(
                "couldn't find root directory ID: Get \"https://www.googleapis.com/…\": couldn't fetch token: invalid_grant: maybe token expired? - try refreshing with \"rclone config reconnect GDRIVE:\""
            ),
            ErrorKind::AuthRequired
        );
        assert_eq!(e("directory not found"), ErrorKind::NotFound);
        assert_eq!(e("object not found"), ErrorKind::NotFound);
        assert_eq!(e("context canceled"), ErrorKind::Cancelled);
        assert_eq!(e("googleapi: Error 403: The user's Drive storage quota has been exceeded., storageQuotaExceeded"), ErrorKind::NoSpace);
        assert_eq!(e("permission denied"), ErrorKind::PermissionDenied);
        assert_eq!(e("dial tcp: lookup www.googleapis.com: no such host"), ErrorKind::Unreachable);
        assert_eq!(e("something else"), ErrorKind::Io);
    }
}
