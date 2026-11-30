//! The diagnosis of a connection, step by step and visible (docs/einrichtung.md, 3.1): name → port →
//! SSH → host key → login → SFTP → listing (→ write test, shell). Every step reports as it ends; a
//! failed step carries cause and remedy, and the steps after it are skipped. Only SSH and SFTP, never a
//! shell command, unless the shell check is asked for (D7).

use super::connect::{self, Ctx};
use super::target::SshTarget;
use crate::ask::{Answer, Asker, Question};
use crate::error::{Error, ErrorKind, Result};
use crate::model::SourceId;
use crate::secrets::SecretCache;
use async_trait::async_trait;
use serde::Serialize;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};
use tokio::io::AsyncReadExt;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Step {
    Resolve,
    Connect,
    Banner,
    HostKey,
    Login,
    Sftp,
    Listing,
    Write,
    Shell,
}

pub const STEPS: [Step; 9] =
    [Step::Resolve, Step::Connect, Step::Banner, Step::HostKey, Step::Login, Step::Sftp, Step::Listing, Step::Write, Step::Shell];

#[derive(Clone, Debug, Serialize)]
#[serde(tag = "state", rename_all = "camelCase")]
pub enum StepState {
    Running,
    Ok { detail: Option<String> },
    Failed { error: Error },
    Skipped { detail: Option<String> },
}

#[derive(Clone, Debug, Serialize)]
pub struct StepReport {
    pub step: Step,
    #[serde(flatten)]
    pub state: StepState,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct DiagnoseOptions {
    /// Create and remove a probe folder in the start folder (only on request).
    pub write_test: bool,
    /// Does a shell answer? For the switch "Allow shell commands" (D7).
    pub check_shell: bool,
}

/// Notes whether the host key had to be confirmed in this run.
struct Watching {
    inner: Arc<dyn Asker>,
    asked_host_key: AtomicBool,
}

#[async_trait]
impl Asker for Watching {
    async fn ask(&self, q: Question) -> Answer {
        if matches!(q, Question::HostKey { .. }) {
            self.asked_host_key.store(true, Ordering::Relaxed);
        }
        self.inner.ask(q).await
    }
}

/// The first line of the server that starts with `SSH-`.
async fn banner(stream: &mut tokio::net::TcpStream) -> Result<String> {
    let mut seen = Vec::new();
    let mut buf = [0u8; 256];
    let read = async {
        loop {
            let n = stream.read(&mut buf).await?;
            if n == 0 {
                return Ok::<bool, std::io::Error>(false);
            }
            seen.extend_from_slice(&buf[..n]);
            if seen.contains(&b'\n') || seen.len() > 1024 {
                let text = String::from_utf8_lossy(&seen);
                if text.lines().any(|l| l.starts_with("SSH-")) || seen.len() > 1024 {
                    return Ok(true);
                }
            }
        }
    };
    let _ = tokio::time::timeout(Duration::from_secs(5), read).await;
    let text = String::from_utf8_lossy(&seen).into_owned();
    if let Some(line) = text.lines().find(|l| l.starts_with("SSH-")) {
        return Ok(line.trim().to_owned());
    }
    let shown: String = text.chars().filter(|c| !c.is_control()).take(40).collect();
    let shown = if shown.is_empty() { "nothing".to_owned() } else { format!("“{shown}”") };
    Err(Error::new(ErrorKind::Protocol, format!("no SSH greeting, got {shown}"))
        .hint("Something answers on this port, but it is not an SSH server (it said {answer}). Check the port.", &[("answer", &shown)]))
}

/// Runs the chain for `target`. `report` gets every step's end (and `Running` at its start).
/// Returns whether every step that ran succeeded.
pub async fn diagnose(
    source: &SourceId,
    target: &SshTarget,
    asker: Arc<dyn Asker>,
    secrets: &SecretCache,
    options: DiagnoseOptions,
    report: &(dyn Fn(StepReport) + Send + Sync),
) -> bool {
    let say = |step: Step, state: StepState| report(StepReport { step, state });
    let mut todo = STEPS.to_vec();
    todo.retain(|s| (*s != Step::Write || options.write_test) && (*s != Step::Shell || options.check_shell));
    let fail_rest = |from: Step, error: Error| {
        say(from, StepState::Failed { error });
        for s in todo.iter().skip_while(|s| **s != from).skip(1) {
            say(*s, StepState::Skipped { detail: None });
        }
        false
    };

    let host = target.hostname.as_str();
    let port = target.port.to_string();
    if target.jumps.is_empty() {
        // 1. Name
        say(Step::Resolve, StepState::Running);
        let addrs: Vec<_> = match tokio::time::timeout(Duration::from_secs(5), tokio::net::lookup_host((host, target.port))).await {
            Ok(Ok(a)) => a.collect(),
            Ok(Err(e)) => {
                return fail_rest(
                    Step::Resolve,
                    Error::new(ErrorKind::Unreachable, e.to_string())
                        .hint("The name “{host}” cannot be resolved. Check the spelling or HostName.", &[("host", host)]),
                );
            }
            Err(_) => return fail_rest(Step::Resolve, Error::new(ErrorKind::Timeout, "name lookup took too long")),
        };
        let shown: Vec<String> = addrs.iter().map(|a| a.ip().to_string()).collect();
        say(Step::Resolve, StepState::Ok { detail: Some(shown.join(", ")) });

        // 2. Port
        say(Step::Connect, StepState::Running);
        let started = Instant::now();
        let mut stream = match tokio::time::timeout(target.connect_timeout, tokio::net::TcpStream::connect(&addrs[..])).await {
            Ok(Ok(s)) => s,
            Ok(Err(e)) if e.kind() == std::io::ErrorKind::ConnectionRefused => {
                return fail_rest(
                    Step::Connect,
                    Error::new(ErrorKind::Unreachable, e.to_string()).hint(
                        "Nothing answers on port {port} of {host}. Check the port (Hetzner Storage Boxes use 23).",
                        &[("host", host), ("port", &port)],
                    ),
                );
            }
            Ok(Err(e)) => {
                return fail_rest(
                    Step::Connect,
                    Error::from(e).hint("{host} cannot be reached. Check the network, a VPN or a firewall.", &[("host", host)]),
                );
            }
            Err(_) => {
                return fail_rest(
                    Step::Connect,
                    Error::new(ErrorKind::Timeout, format!("no answer from {host}:{port}"))
                        .hint("{host} does not answer. Check the network, a VPN or a firewall.", &[("host", host)]),
                );
            }
        };
        say(Step::Connect, StepState::Ok { detail: Some(format!("{} ms", started.elapsed().as_millis())) });

        // 3. SSH greeting
        say(Step::Banner, StepState::Running);
        match banner(&mut stream).await {
            Ok(line) => say(Step::Banner, StepState::Ok { detail: Some(line) }),
            Err(e) => return fail_rest(Step::Banner, e),
        }
        drop(stream);
    } else {
        let via = target.jumps.iter().map(|j| j.alias.as_str()).collect::<Vec<_>>().join(", ");
        for s in [Step::Resolve, Step::Connect, Step::Banner] {
            say(s, StepState::Skipped { detail: Some(format!("ProxyJump {via}")) });
        }
    }

    // 4 + 5. Host key and login
    say(Step::HostKey, StepState::Running);
    let watching = Arc::new(Watching { inner: asker, asked_host_key: AtomicBool::new(false) });
    let ctx = Ctx { source, asker: watching.clone(), secrets };
    let (session, _hops) = match connect::connect(target, &ctx).await {
        Ok(s) => s,
        Err(e) if matches!(e.kind, ErrorKind::HostKeyChanged | ErrorKind::HostKeyUnknown | ErrorKind::Unsupported) => {
            return fail_rest(Step::HostKey, e);
        }
        Err(e) if matches!(e.kind, ErrorKind::AuthRequired | ErrorKind::Cancelled) => {
            say(Step::HostKey, StepState::Ok { detail: None });
            return fail_rest(Step::Login, e);
        }
        Err(e) => return fail_rest(Step::HostKey, e),
    };
    let fresh = watching.asked_host_key.load(Ordering::Relaxed);
    say(Step::HostKey, StepState::Ok { detail: Some(if fresh { "confirmed now" } else { "known" }.into()) });
    say(Step::Login, StepState::Ok { detail: Some(target.user.clone()) });

    // 6. SFTP
    say(Step::Sftp, StepState::Running);
    let sftp = match connect::open_sftp(&session, host).await {
        Ok(s) => s,
        Err(e) => return fail_rest(Step::Sftp, e),
    };
    say(Step::Sftp, StepState::Ok { detail: None });

    // 7. Listing of the start folder
    say(Step::Listing, StepState::Running);
    let start = match sftp.canonicalize(".").await {
        Ok(p) => p,
        Err(e) => return fail_rest(Step::Listing, super::sftp_error(e, ".")),
    };
    match sftp.read_dir(&start).await {
        Ok(entries) => say(Step::Listing, StepState::Ok { detail: Some(format!("{start} · {}", entries.count())) }),
        Err(e) => return fail_rest(Step::Listing, super::sftp_error(e, &start)),
    }

    let mut all_ok = true;
    // 8. Write test: a probe folder, made and removed again
    if options.write_test {
        say(Step::Write, StepState::Running);
        let probe = format!("{}/.quaideck-probe-{}", start.trim_end_matches('/'), &uuid::Uuid::new_v4().simple().to_string()[..8]);
        match sftp.create_dir(&probe).await {
            Ok(()) => {
                let _ = sftp.remove_dir(&probe).await;
                say(Step::Write, StepState::Ok { detail: None });
            }
            Err(e) => {
                all_ok = false;
                say(
                    Step::Write,
                    StepState::Failed {
                        error: super::sftp_error(e, &start).hint("You can read “{path}” but not write there.", &[("path", &start)]),
                    },
                );
            }
        }
    }

    // 9. Shell: does `true` end with 0?
    if options.check_shell {
        say(Step::Shell, StepState::Running);
        match super::server_ops::exec(&session, "true", Duration::from_secs(10)).await {
            Ok(out) if out.code == Some(0) && out.stdout.is_empty() => say(Step::Shell, StepState::Ok { detail: None }),
            Ok(_) | Err(_) => {
                all_ok = false;
                say(
                    Step::Shell,
                    StepState::Failed {
                        error: Error::new(ErrorKind::Unsupported, "no shell")
                            .hint("This server runs no shell commands (SFTP only). Leave “Allow shell commands” off.", &[]),
                    },
                );
            }
        }
    }
    let _ = session.disconnect(russh::Disconnect::ByApplication, "", "en").await;
    all_ok
}
