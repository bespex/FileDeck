//! Work done on the server itself (D7): with the user's permission per host, shell commands (`cp -r`,
//! `du`, `sha256sum`); without it, the SFTP extension `copy-data` (OpenSSH 9 and later) for copies.

use super::connect::{Session, ssh_error};
use crate::error::{Error, ErrorKind, Result};
use russh::ChannelMsg;
use russh_sftp::client::{RawSftpSession, SftpSession};
use russh_sftp::protocol::{FileAttributes, OpenFlags, Packet, StatusCode};
use std::time::Duration;

/// A path as one shell word.
pub(crate) fn quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', "'\\''"))
}

pub(crate) struct Output {
    pub code: Option<u32>,
    pub stdout: String,
    pub stderr: String,
}

/// Runs a command on the server. stdin is closed at once, so a server that forces SFTP for every login
/// (Storage Boxes, `ForceCommand internal-sftp`) ends instead of waiting.
pub(crate) async fn exec(session: &Session, command: &str, limit: Duration) -> Result<Output> {
    let mut channel = session.channel_open_session().await.map_err(ssh_error)?;
    channel.exec(true, command).await.map_err(ssh_error)?;
    let _ = channel.eof().await;
    let (mut out, mut err, mut code) = (Vec::new(), Vec::new(), None);
    let collect = async {
        while let Some(msg) = channel.wait().await {
            match msg {
                ChannelMsg::Data { data } => out.extend_from_slice(&data),
                ChannelMsg::ExtendedData { data, ext: 1 } => err.extend_from_slice(&data),
                ChannelMsg::ExitStatus { exit_status } => code = Some(exit_status),
                ChannelMsg::Failure => {
                    return Err(Error::new(ErrorKind::Unsupported, "the server refuses commands")
                        .hint("This server runs no shell commands. Switch off “Allow shell commands” for it.", &[]));
                }
                _ => {}
            }
        }
        Ok(())
    };
    tokio::time::timeout(limit, collect).await.map_err(|_| Error::new(ErrorKind::Timeout, format!("no end of {command:?}")))??;
    Ok(Output { code, stdout: String::from_utf8_lossy(&out).into_owned(), stderr: String::from_utf8_lossy(&err).into_owned() })
}

/// The output of a command that must succeed.
pub(crate) async fn run(session: &Session, command: &str, limit: Duration) -> Result<String> {
    let out = exec(session, command, limit).await?;
    match out.code {
        Some(0) => Ok(out.stdout),
        _ => Err(Error::new(ErrorKind::Io, format!("{command}: {}", out.stderr.trim()))
            .hint("The server could not run the command. Details: {detail}", &[("detail", out.stderr.trim())])),
    }
}

fn no_shell(command: &str) -> Error {
    Error::new(ErrorKind::Protocol, format!("unexpected output from {command}"))
        .hint("This server does not answer like a shell. Switch off “Allow shell commands” for it.", &[])
}

pub(crate) async fn dir_size(session: &Session, path: &str) -> Result<u64> {
    let command = format!("du -sb -- {}", quote(path));
    let out = run(session, &command, Duration::from_secs(600)).await?;
    out.split_whitespace().next().and_then(|n| n.parse().ok()).ok_or_else(|| no_shell(&command))
}

pub(crate) async fn checksum(session: &Session, path: &str) -> Result<String> {
    let command = format!("sha256sum -- {}", quote(path));
    let out = run(session, &command, Duration::from_secs(3600)).await?;
    out.split_whitespace()
        .next()
        .filter(|h| h.len() == 64 && h.chars().all(|c| c.is_ascii_hexdigit()))
        .map(str::to_lowercase)
        .ok_or_else(|| no_shell(&command))
}

/// Deletes a file or folder with everything in it in one command (D22), instead of one SFTP request
/// per file. Only absolute, plain paths: never the root, never `..` (a guard against a wrong locator).
pub(crate) async fn remove_with_shell(session: &Session, path: &str) -> Result<()> {
    let plain = path.starts_with('/') && !path.trim_end_matches('/').is_empty() && !path.split('/').any(|p| p == ".." || p == ".");
    if !plain {
        return Err(Error::new(ErrorKind::InvalidName, format!("refusing to delete {path:?}")));
    }
    run(session, &format!("rm -rf -- {}", quote(path)), Duration::from_secs(24 * 3600)).await.map(|_| ())
}

pub(crate) async fn copy_with_shell(session: &Session, from: &str, to: &str) -> Result<()> {
    run(session, &format!("cp -r -- {} {}", quote(from), quote(to)), Duration::from_secs(24 * 3600)).await.map(|_| ())
}

fn put_string(buf: &mut Vec<u8>, bytes: &[u8]) {
    buf.extend_from_slice(&(bytes.len() as u32).to_be_bytes());
    buf.extend_from_slice(bytes);
}

fn status_error(code: StatusCode, message: &str) -> Error {
    Error::new(if code == StatusCode::OpUnsupported { ErrorKind::Unsupported } else { ErrorKind::Io }, message.to_owned())
}

/// Copies a file or a folder with `copy-data`: the server copies, nothing crosses the network.
/// `Unsupported` when the server lacks the extension; the caller then takes the bridge.
pub(crate) async fn copy_with_copy_data(session: &Session, sftp: &SftpSession, from: &str, to: &str) -> Result<()> {
    let channel = session.channel_open_session().await.map_err(ssh_error)?;
    channel.request_subsystem(true, "sftp").await.map_err(ssh_error)?;
    let raw = RawSftpSession::new(channel.into_stream());
    raw.set_timeout(3600);
    let version = raw.init().await.map_err(|e| Error::new(ErrorKind::Protocol, e.to_string()))?;
    if !version.extensions.contains_key("copy-data") {
        return Err(Error::unsupported("copy-data"));
    }
    let sftp_err = |e: russh_sftp::client::error::Error| super::sftp_error(e, from);
    // Depth first; folders are made before their content
    let mut work = vec![(from.to_owned(), to.to_owned())];
    while let Some((src, dst)) = work.pop() {
        let meta = sftp.symlink_metadata(&src).await.map_err(sftp_err)?;
        let kind = meta.file_type();
        if kind.is_dir() {
            sftp.create_dir(&dst).await.map_err(sftp_err)?;
            for entry in sftp.read_dir(&src).await.map_err(sftp_err)? {
                let name = entry.file_name();
                work.push((format!("{src}/{name}"), format!("{dst}/{name}")));
            }
        } else if kind.is_symlink() {
            let target = sftp.read_link(&src).await.map_err(sftp_err)?;
            // OpenSSH reads SSH_FXP_SYMLINK's two paths in the opposite order of the draft that
            // russh-sftp follows (a known quirk of every OpenSSH server): the target goes first
            sftp.symlink(&target, &dst).await.map_err(sftp_err)?;
        } else {
            let mut attrs = FileAttributes::empty();
            attrs.permissions = meta.permissions;
            let read = raw.open(&src, OpenFlags::READ, FileAttributes::empty()).await.map_err(sftp_err)?;
            let write = match raw.open(&dst, OpenFlags::WRITE | OpenFlags::CREATE | OpenFlags::EXCLUDE, attrs).await {
                Ok(w) => w,
                Err(e) => {
                    let _ = raw.close(read.handle).await;
                    return Err(sftp_err(e));
                }
            };
            let mut data = Vec::new();
            put_string(&mut data, read.handle.as_bytes());
            data.extend_from_slice(&0u64.to_be_bytes()); // read from the start
            data.extend_from_slice(&0u64.to_be_bytes()); // length 0: up to the end
            put_string(&mut data, write.handle.as_bytes());
            data.extend_from_slice(&0u64.to_be_bytes());
            let result = raw.extended("copy-data", data).await;
            let _ = raw.close(read.handle).await;
            let _ = raw.close(write.handle).await;
            match result {
                Ok(Packet::Status(s)) if s.status_code == StatusCode::Ok => {}
                Ok(Packet::Status(s)) => return Err(status_error(s.status_code, &s.error_message)),
                Ok(_) => return Err(Error::new(ErrorKind::Protocol, "unexpected answer to copy-data")),
                Err(russh_sftp::client::error::Error::Status(s)) => return Err(status_error(s.status_code, &s.error_message)),
                Err(e) => return Err(sftp_err(e)),
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    #[test]
    fn quoting() {
        assert_eq!(super::quote("/srv/a b/it's"), "'/srv/a b/it'\\''s'");
        assert_eq!(super::quote("a b"), "'a b'");
        assert_eq!(super::quote("it's"), "'it'\\''s'");
    }
}
