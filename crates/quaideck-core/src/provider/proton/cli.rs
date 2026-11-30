//! Calling the `proton-drive` CLI (docs/proton-cli.md): always `--json`, stdin closed (without a
//! conflict strategy the CLI would ask and hang), a time limit for everything but transfers, and the
//! process killed on cancel. Errors are read from its text on stderr.

use crate::error::{Error, ErrorKind, Result};
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;
use tokio::sync::Semaphore;
use tokio_util::sync::CancellationToken;

/// The program's name, in PATH or in the usual places.
pub const PROGRAM: &str = "proton-drive";

/// Where to look besides PATH (docs/einrichtung.md, section 1).
fn usual_places(home: &Path) -> Vec<PathBuf> {
    vec![
        home.join("apps").join(PROGRAM),
        home.join(".local/bin").join(PROGRAM),
        home.join("bin").join(PROGRAM),
        PathBuf::from("/opt/proton-drive").join(PROGRAM),
        PathBuf::from("/usr/local/bin").join(PROGRAM),
    ]
}

fn executable(p: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    std::fs::metadata(p).is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
}

/// The CLI to use: the configured path first (`proton_cli` in config.toml), then PATH, then the usual
/// places.
pub fn find(configured: Option<&Path>, home: &Path) -> Option<PathBuf> {
    if let Some(p) = configured {
        return executable(p).then(|| p.to_owned());
    }
    let in_path = std::env::var_os("PATH").into_iter().flat_map(|p| std::env::split_paths(&p).collect::<Vec<_>>()).map(|d| d.join(PROGRAM));
    in_path.chain(usual_places(home)).find(|p| executable(p))
}

/// Metadata calls: answered in well under a second normally.
pub const QUICK: Duration = Duration::from_secs(60);

pub struct Cli {
    pub path: PathBuf,
    /// Every call starts the whole program; a few at a time.
    calls: Semaphore,
}

/// The CLI's own words for "not signed in" (several versions, several phrasings).
fn about_login(text: &str) -> bool {
    let t = text.to_lowercase();
    [
        "not logged in",
        "not signed in",
        "log in",
        "login",
        "sign in",
        "unauthenticated",
        "unauthorized",
        "session expired",
        "no session",
        "credentials",
    ]
    .iter()
    .any(|w| t.contains(w))
}

pub(crate) fn error_from(stderr: &str, path: &str) -> Error {
    let text = stderr.trim();
    let lower = text.to_lowercase();
    let message = if text.is_empty() { "proton-drive failed".to_owned() } else { text.to_owned() };
    if lower.contains("not found") {
        Error::new(ErrorKind::NotFound, message)
    } else if about_login(text) {
        Error::new(ErrorKind::AuthRequired, message).hint("Proton Drive is not signed in. Sign in to continue.", &[])
    } else if lower.contains("already exists") {
        Error::new(ErrorKind::AlreadyExists, message)
    } else if lower.contains("permission") || lower.contains("forbidden") || lower.contains("not allowed") {
        Error::new(ErrorKind::PermissionDenied, message).hint("You have no permission for “{path}” in Proton Drive.", &[("path", path)])
    } else if ["network", "fetch failed", "econn", "enotfound", "timed out", "timeout", "offline"].iter().any(|w| lower.contains(w)) {
        Error::new(ErrorKind::Unreachable, message).hint("Proton Drive cannot be reached. Check the network.", &[])
    } else {
        Error::new(ErrorKind::Protocol, message)
    }
}

impl Cli {
    pub fn new(path: PathBuf) -> Self {
        Self { path, calls: Semaphore::new(3) }
    }

    /// Runs `proton-drive <args>` and returns its stdout. `limit`: none for transfers, which may take
    /// long; `cancel` kills the process. `about` names the node for error hints.
    pub async fn run(&self, args: &[OsString], limit: Option<Duration>, cancel: Option<&CancellationToken>, about: &str) -> Result<String> {
        let _slot = self.calls.acquire().await.map_err(|_| Error::cancelled())?;
        if cancel.is_some_and(|c| c.is_cancelled()) {
            return Err(Error::cancelled());
        }
        let child = tokio::process::Command::new(&self.path)
            .args(args)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true)
            .spawn()
            .map_err(|e| {
                Error::new(ErrorKind::Unsupported, format!("{}: {e}", self.path.display()))
                    .hint("The Proton Drive CLI cannot be started: {path}", &[("path", &self.path.display().to_string())])
            })?;
        // Dropping the future drops the child: kill_on_drop ends it on cancel and on time-out
        let output = child.wait_with_output();
        let never = CancellationToken::new();
        let cancel = cancel.unwrap_or(&never);
        let output = tokio::select! {
            biased;
            _ = cancel.cancelled() => return Err(Error::cancelled()),
            r = async {
                match limit {
                    Some(l) => tokio::time::timeout(l, output).await.map_err(|_| {
                        Error::new(ErrorKind::Timeout, format!("proton-drive gave no answer within {} s", l.as_secs()))
                            .hint("Proton Drive does not answer. Check the network and try again.", &[])
                    })?,
                    None => output.await,
                }
                .map_err(Error::from)
            } => r?,
        };
        let stdout = String::from_utf8_lossy(&output.stdout).into_owned();
        if output.status.success() {
            Ok(stdout)
        } else {
            let stderr = String::from_utf8_lossy(&output.stderr);
            // Some versions write errors to stdout
            let text = if stderr.trim().is_empty() { stdout.as_str() } else { &stderr };
            Err(error_from(text, about))
        }
    }

    /// `auth login`: the CLI opens the browser and waits until the sign-in is done. Every line it
    /// prints goes to `line` (a link to open on another device, hints).
    pub async fn login(&self, mut line: impl FnMut(String) + Send, cancel: &CancellationToken) -> Result<()> {
        use tokio::io::{AsyncBufReadExt, BufReader};
        let mut child = tokio::process::Command::new(&self.path)
            .args(["auth", "login"])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true)
            .spawn()
            .map_err(|e| Error::new(ErrorKind::Unsupported, format!("{}: {e}", self.path.display())))?;
        let mut out = BufReader::new(child.stdout.take().expect("piped")).lines();
        let mut err = BufReader::new(child.stderr.take().expect("piped")).lines();
        let (mut out_open, mut err_open) = (true, true);
        while out_open || err_open {
            tokio::select! {
                _ = cancel.cancelled() => return Err(Error::cancelled()),
                l = out.next_line(), if out_open => match l? { Some(l) => line(l), None => out_open = false },
                l = err.next_line(), if err_open => match l? { Some(l) => line(l), None => err_open = false },
            }
        }
        let status = tokio::select! {
            _ = cancel.cancelled() => return Err(Error::cancelled()),
            s = child.wait() => s?,
        };
        if status.success() {
            Ok(())
        } else {
            Err(Error::new(ErrorKind::AuthRequired, format!("auth login ended with {status}"))
                .hint("The sign-in to Proton Drive did not finish.", &[]))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_errors() {
        assert_eq!(error_from("Node not found: x", "/x").kind, ErrorKind::NotFound);
        assert_eq!(error_from("Error: You are not logged in. Run `proton-drive auth login`.", "/").kind, ErrorKind::AuthRequired);
        assert_eq!(error_from("TypeError: fetch failed", "/").kind, ErrorKind::Unreachable);
        assert_eq!(error_from("something odd", "/").kind, ErrorKind::Protocol);
    }

    #[test]
    fn finds_the_configured_cli_only_if_it_runs() {
        let dir = tempfile::tempdir().unwrap();
        let cli = dir.path().join("pd");
        std::fs::write(&cli, "#!/bin/sh\n").unwrap();
        assert_eq!(find(Some(&cli), dir.path()), None, "not executable");
        std::fs::set_permissions(&cli, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
        assert_eq!(find(Some(&cli), dir.path()), Some(cli));
        let apps = dir.path().join("apps");
        std::fs::create_dir(&apps).unwrap();
        std::fs::copy(dir.path().join("pd"), apps.join(PROGRAM)).unwrap();
        // Found in ~/apps unless PATH has one first
        assert!(find(None, dir.path()).is_some());
    }
}
