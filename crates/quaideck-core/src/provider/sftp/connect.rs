//! Reaching a server and logging in: TCP (or through the hops of `ProxyJump`), the host key against
//! known_hosts, then the methods in OpenSSH's order: keys from the agent, key files (asking for a
//! passphrase if needed), keyboard-interactive (2FA), password. Password and passphrase are kept in
//! memory for reconnects (D5); one-time codes are not.

use super::known_hosts::{self, HostKeyCheck};
use super::target::{AgentChoice, SshTarget};
use crate::ask::{Answer, Asker, PromptText, Question};
use crate::error::{Error, ErrorKind, Result};
use crate::model::SourceId;
use crate::secrets::SecretCache;
use russh::client::{self, AuthResult, Handle, KeyboardInteractiveAuthResponse};
use russh::keys::agent::AgentIdentity;
use russh::keys::agent::client::AgentClient;
use russh::keys::{HashAlg, PrivateKey, PrivateKeyWithHashAlg, PublicKey, PublicKeyOrCertificate};
use russh::{MethodKind, MethodSet};
use secrecy::{ExposeSecret, SecretString};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

#[derive(Clone, Debug)]
pub(crate) enum KeyProblem {
    Rejected,
    Changed { file: PathBuf, line: usize },
    Revoked,
}

pub(crate) struct ClientHandler {
    source: SourceId,
    host: String,
    port: u16,
    known_hosts: Vec<PathBuf>,
    hash: bool,
    asker: Arc<dyn Asker>,
    problem: Arc<Mutex<Option<KeyProblem>>>,
}

impl client::Handler for ClientHandler {
    type Error = russh::Error;

    async fn check_server_key(&mut self, key: &PublicKeyOrCertificate) -> std::result::Result<bool, Self::Error> {
        let key = match key {
            PublicKeyOrCertificate::PublicKey { key, .. } => key.clone(),
            // A host certificate: QuaiDeck checks the plain key inside it
            PublicKeyOrCertificate::Certificate(cert) => PublicKey::new(cert.public_key().clone(), ""),
        };
        let note = |p: KeyProblem| *self.problem.lock().unwrap_or_else(|e| e.into_inner()) = Some(p);
        match known_hosts::check(&self.known_hosts, &self.host, self.port, &key) {
            HostKeyCheck::Known => Ok(true),
            HostKeyCheck::Changed { file, line } => {
                note(KeyProblem::Changed { file, line });
                Ok(false)
            }
            HostKeyCheck::Revoked => {
                note(KeyProblem::Revoked);
                Ok(false)
            }
            HostKeyCheck::Unknown => {
                let question = Question::HostKey {
                    source: self.source.clone(),
                    host: self.host.clone(),
                    port: self.port,
                    algorithm: key.algorithm().to_string(),
                    fingerprint: key.fingerprint(HashAlg::Sha256).to_string(),
                };
                match self.asker.ask(question).await {
                    Answer::Yes => {
                        if let Some(file) = self.known_hosts.first()
                            && let Err(e) = known_hosts::learn(file, &self.host, self.port, &key, self.hash)
                        {
                            // Still connect: the user said yes. Next time QuaiDeck asks again
                            tracing::warn!("cannot file the host key in {}: {e}", file.display());
                        }
                        Ok(true)
                    }
                    _ => {
                        note(KeyProblem::Rejected);
                        Ok(false)
                    }
                }
            }
        }
    }
}

pub(crate) type Session = Handle<ClientHandler>;

/// What the login needs besides the target.
pub(crate) struct Ctx<'a> {
    pub source: &'a SourceId,
    pub asker: Arc<dyn Asker>,
    pub secrets: &'a SecretCache,
}

pub(crate) fn ssh_error(e: russh::Error) -> Error {
    match e {
        russh::Error::IO(io) => Error::from(io),
        russh::Error::ConnectionTimeout | russh::Error::KeepaliveTimeout | russh::Error::InactivityTimeout => {
            Error::new(ErrorKind::Timeout, e.to_string())
        }
        russh::Error::Disconnect | russh::Error::SendError | russh::Error::RecvError | russh::Error::HUP => {
            Error::new(ErrorKind::Unreachable, e.to_string())
        }
        other => Error::new(ErrorKind::Protocol, other.to_string()),
    }
}

fn config() -> Arc<client::Config> {
    Arc::new(client::Config {
        // Keepalive: a dead connection (standby, WLAN gone) is noticed within about 90 s
        keepalive_interval: Some(Duration::from_secs(30)),
        keepalive_max: 3,
        inactivity_timeout: None,
        nodelay: true,
        ..Default::default()
    })
}

/// Connects to `target`, through its hops if it has any. The hops' sessions must live as long as the
/// returned one: they carry it.
pub(crate) async fn connect(target: &SshTarget, ctx: &Ctx<'_>) -> Result<(Session, Vec<Session>)> {
    if let Some(cmd) = &target.proxy_command {
        return Err(Error::new(ErrorKind::Unsupported, format!("ProxyCommand {cmd}"))
            .hint("QuaiDeck does not run ProxyCommand. Use ProxyJump for “{host}” instead.", &[("host", &target.alias)]));
    }
    let mut hops: Vec<Session> = Vec::new();
    for hop in &target.jumps {
        let session = open_one(hop, hops.last(), ctx).await?;
        hops.push(session);
    }
    let session = open_one(target, hops.last(), ctx).await?;
    Ok((session, hops))
}

async fn open_one(t: &SshTarget, via: Option<&Session>, ctx: &Ctx<'_>) -> Result<Session> {
    let problem = Arc::new(Mutex::new(None));
    let handler = ClientHandler {
        source: ctx.source.clone(),
        host: t.host_key_name().to_owned(),
        port: t.port,
        known_hosts: t.known_hosts.clone(),
        hash: t.hash_known_hosts,
        asker: ctx.asker.clone(),
        problem: problem.clone(),
    };
    let host = t.hostname.as_str();
    let port = t.port.to_string();
    let connected = match via {
        None => {
            let tcp = tokio::time::timeout(t.connect_timeout, tokio::net::TcpStream::connect((host, t.port)))
                .await
                .map_err(|_| {
                    Error::new(ErrorKind::Timeout, format!("no answer from {host}:{port}"))
                        .hint("{host} does not answer. Check the network, a VPN or a firewall.", &[("host", host)])
                })?
                .map_err(|e| tcp_error(e, host, &port))?;
            client::connect_stream(config(), tcp, handler).await
        }
        Some(hop) => {
            let channel = hop
                .channel_open_direct_tcpip(host, t.port as u32, "127.0.0.1", 0)
                .await
                .map_err(|e| ssh_error(e).hint("The jump host cannot reach {host} on port {port}.", &[("host", host), ("port", &port)]))?;
            client::connect_stream(config(), channel.into_stream(), handler).await
        }
    };
    let mut session = match connected {
        Ok(s) => s,
        Err(e) => {
            let noted = problem.lock().unwrap_or_else(|p| p.into_inner()).clone();
            return Err(match noted {
                Some(KeyProblem::Rejected) => Error::new(ErrorKind::HostKeyUnknown, format!("host key of {host} not confirmed"))
                    .hint("The server's key was not confirmed. QuaiDeck does not connect without it.", &[]),
                Some(KeyProblem::Changed { file, line }) => {
                    let line = line.to_string();
                    let file = file.display().to_string();
                    Error::new(ErrorKind::HostKeyChanged, format!("host key of {host} differs from {file}:{line}")).hint(
                        "The server's key has changed. This can be an attack. If the server was set up again, remove the old key with “ssh-keygen -R {host}” (known_hosts line {line}).",
                        &[("host", t.host_key_name()), ("line", &line)],
                    )
                }
                Some(KeyProblem::Revoked) => Error::new(ErrorKind::HostKeyChanged, format!("host key of {host} is revoked"))
                    .hint("The server's key is marked as revoked in known_hosts. QuaiDeck does not connect.", &[]),
                None => ssh_error(e).hint("No SSH server answers on {host}, port {port}.", &[("host", host), ("port", &port)]),
            });
        }
    };
    authenticate(&mut session, t, ctx).await?;
    Ok(session)
}

fn tcp_error(e: std::io::Error, host: &str, port: &str) -> Error {
    let text = e.to_string();
    if text.contains("lookup") || text.contains("resolve") || text.contains("Name or service") {
        return Error::new(ErrorKind::Unreachable, text)
            .hint("The name “{host}” cannot be resolved. Check the spelling or HostName.", &[("host", host)]);
    }
    if e.kind() == std::io::ErrorKind::ConnectionRefused {
        return Error::new(ErrorKind::Unreachable, text).hint(
            "Nothing answers on port {port} of {host}. Check the port (Hetzner Storage Boxes use 23).",
            &[("host", host), ("port", port)],
        );
    }
    Error::from(e).hint("{host} cannot be reached. Check the network, a VPN or a firewall.", &[("host", host)])
}

async fn rsa_hash(session: &Session, key: &PublicKey) -> Option<HashAlg> {
    if key.algorithm().is_rsa() { session.best_supported_rsa_hash().await.ok().flatten().flatten() } else { None }
}

async fn agent(choice: &AgentChoice) -> Option<AgentClient<tokio::net::UnixStream>> {
    match choice {
        AgentChoice::Off => None,
        AgentChoice::Env => AgentClient::connect_env().await.ok(),
        AgentChoice::Socket(path) => AgentClient::connect_uds(path).await.ok(),
    }
}

fn public_of(path: &Path) -> Option<PublicKey> {
    let mut pub_path = path.as_os_str().to_owned();
    pub_path.push(".pub");
    russh::keys::load_public_key(PathBuf::from(pub_path)).ok()
}

/// Loads a key file, asking for its passphrase where needed. `None`: skip this key.
async fn load_key(path: &Path, t: &SshTarget, ctx: &Ctx<'_>) -> Result<Option<PrivateKey>> {
    match russh::keys::load_secret_key(path, None) {
        Ok(key) => return Ok(Some(key)),
        Err(russh::keys::Error::KeyIsEncrypted) => {}
        Err(_) => return Ok(None),
    }
    let shown = path.display().to_string();
    let cache_key = SecretCache::passphrase_key(&shown);
    if let Some(pass) = ctx.secrets.get(&cache_key) {
        if let Ok(key) = russh::keys::load_secret_key(path, Some(pass.expose_secret())) {
            return Ok(Some(key));
        }
        ctx.secrets.forget(&cache_key);
    }
    let _ = t;
    for attempt in 0..3 {
        let question = Question::Passphrase { source: ctx.source.clone(), key_path: shown.clone(), retry: attempt > 0 };
        match ctx.asker.ask(question).await {
            Answer::Secret(pass) => {
                if let Ok(key) = russh::keys::load_secret_key(path, Some(pass.expose_secret())) {
                    ctx.secrets.put(cache_key, pass);
                    return Ok(Some(key));
                }
            }
            Answer::Cancel => return Err(Error::cancelled()),
            _ => return Ok(None),
        }
    }
    Ok(None)
}

fn failure(r: AuthResult) -> Option<MethodSet> {
    match r {
        AuthResult::Success => None,
        AuthResult::Failure { remaining_methods, .. } => Some(remaining_methods),
    }
}

fn looks_like_password(prompt: &PromptText) -> bool {
    let text = prompt.text.to_lowercase();
    !prompt.echo && (text.contains("password") || text.contains("passwort"))
}

async fn authenticate(session: &mut Session, t: &SshTarget, ctx: &Ctx<'_>) -> Result<()> {
    let user = t.user.as_str();
    let Some(mut remaining) = failure(session.authenticate_none(user).await.map_err(ssh_error)?) else { return Ok(()) };
    let mut tried: Vec<PublicKey> = Vec::new();

    // 1. Keys: those named in the configuration first (servers count every failed key)
    if remaining.contains(&MethodKind::PublicKey) {
        let files: Vec<(PathBuf, Option<PublicKey>)> =
            t.identity_files.iter().filter(|p| p.exists()).map(|p| (p.clone(), public_of(p))).collect();
        let configured = |k: &PublicKey| files.iter().any(|(_, p)| p.as_ref().is_some_and(|p| p.key_data() == k.key_data()));
        if let Some(mut agent) = agent(&t.agent).await
            && let Ok(identities) = agent.request_identities().await
        {
            let mut keys: Vec<PublicKey> = identities
                .into_iter()
                .filter_map(|i| match i {
                    AgentIdentity::PublicKey { key, .. } => Some(key),
                    _ => None,
                })
                .collect();
            keys.sort_by_key(|k| !configured(k));
            if t.identities_only {
                keys.retain(|k| configured(k));
            }
            for key in keys {
                if !remaining.contains(&MethodKind::PublicKey) {
                    break;
                }
                let hash = rsa_hash(session, &key).await;
                match session.authenticate_publickey_with(user, key.clone(), hash, &mut agent).await {
                    Ok(r) => match failure(r) {
                        None => return Ok(()),
                        Some(m) => remaining = m,
                    },
                    Err(e) => tracing::debug!("agent key not usable: {e:?}"),
                }
                tried.push(key);
            }
        }
        for (path, public) in &files {
            if !remaining.contains(&MethodKind::PublicKey) {
                break;
            }
            if public.as_ref().is_some_and(|p| tried.iter().any(|k| k.key_data() == p.key_data())) {
                continue;
            }
            let Some(key) = load_key(path, t, ctx).await? else { continue };
            if tried.iter().any(|k| k.key_data() == key.public_key().key_data()) {
                continue;
            }
            let hash = rsa_hash(session, key.public_key()).await;
            tried.push(key.public_key().clone());
            let r = session.authenticate_publickey(user, PrivateKeyWithHashAlg::new(Arc::new(key), hash)).await.map_err(ssh_error)?;
            match failure(r) {
                None => return Ok(()),
                Some(m) => remaining = m,
            }
        }
    }

    let pw_key = SecretCache::password_key(user, &t.hostname, t.port);

    // 2. Keyboard-interactive: the server's own questions, typically password and 2FA code
    if remaining.contains(&MethodKind::KeyboardInteractive) {
        for attempt in 0..3 {
            let retry = attempt > 0;
            let mut used_cache = false;
            let mut remember: Option<SecretString> = None;
            let mut reply = session.authenticate_keyboard_interactive_start(user, None).await.map_err(ssh_error)?;
            loop {
                match reply {
                    KeyboardInteractiveAuthResponse::Success => {
                        if let Some(pw) = remember {
                            ctx.secrets.put(pw_key, pw);
                        }
                        return Ok(());
                    }
                    KeyboardInteractiveAuthResponse::Failure { remaining_methods, .. } => {
                        remaining = remaining_methods;
                        if used_cache {
                            ctx.secrets.forget(&pw_key);
                        }
                        break;
                    }
                    KeyboardInteractiveAuthResponse::InfoRequest { name, instructions, prompts } => {
                        let prompts: Vec<PromptText> = prompts.into_iter().map(|p| PromptText { text: p.prompt, echo: p.echo }).collect();
                        if prompts.is_empty() {
                            reply = session.authenticate_keyboard_interactive_respond(vec![]).await.map_err(ssh_error)?;
                            continue;
                        }
                        let password_only = prompts.len() == 1 && looks_like_password(&prompts[0]);
                        if password_only
                            && !retry
                            && !used_cache
                            && let Some(pw) = ctx.secrets.get(&pw_key)
                        {
                            used_cache = true;
                            reply = session
                                .authenticate_keyboard_interactive_respond(vec![pw.expose_secret().to_owned()])
                                .await
                                .map_err(ssh_error)?;
                            continue;
                        }
                        let question = Question::KeyboardInteractive {
                            source: ctx.source.clone(),
                            user: user.to_owned(),
                            host: t.hostname.clone(),
                            name,
                            instructions,
                            prompts,
                            retry,
                        };
                        let answers = match ctx.asker.ask(question).await {
                            Answer::Responses(a) => a,
                            Answer::Secret(s) => vec![s],
                            _ => return Err(Error::cancelled()),
                        };
                        if password_only {
                            remember = answers.first().map(|s| SecretString::from(s.expose_secret().to_owned()));
                        }
                        let plain = answers.iter().map(|s| s.expose_secret().to_owned()).collect();
                        reply = session.authenticate_keyboard_interactive_respond(plain).await.map_err(ssh_error)?;
                    }
                }
            }
            if !remaining.contains(&MethodKind::KeyboardInteractive) {
                break;
            }
        }
    }

    // 3. Password
    if remaining.contains(&MethodKind::Password) {
        for attempt in 0..3 {
            let cached = if attempt == 0 { ctx.secrets.get(&pw_key) } else { None };
            let from_cache = cached.is_some();
            let password = match cached {
                Some(p) => p,
                None => {
                    let question = Question::Password {
                        source: ctx.source.clone(),
                        user: user.to_owned(),
                        host: t.hostname.clone(),
                        retry: attempt > 0,
                    };
                    match ctx.asker.ask(question).await {
                        Answer::Secret(s) => s,
                        _ => return Err(Error::cancelled()),
                    }
                }
            };
            let r = session.authenticate_password(user, password.expose_secret()).await.map_err(ssh_error)?;
            match failure(r) {
                None => {
                    ctx.secrets.put(pw_key, password);
                    return Ok(());
                }
                Some(m) => {
                    remaining = m;
                    if from_cache {
                        ctx.secrets.forget(&pw_key);
                    }
                }
            }
            if !remaining.contains(&MethodKind::Password) {
                break;
            }
        }
    }

    let offered: Vec<&str> = remaining.iter().map(<&str>::from).collect();
    let offered = offered.join(", ");
    Err(Error::new(ErrorKind::AuthRequired, format!("{user}@{} refused every login; it offers: {offered}", t.hostname))
        .hint("{host} accepted none of your keys and no password. It offers: {methods}.", &[("host", &t.hostname), ("methods", &offered)]))
}

/// Starts SFTP on the session and waits for the server's yes or no, so a missing subsystem shows at
/// once and not as a timeout ten seconds later.
pub(crate) async fn open_sftp(session: &Session, host: &str) -> Result<russh_sftp::client::SftpSession> {
    let no_sftp = || {
        Error::new(ErrorKind::Unsupported, format!("{host} offers no SFTP subsystem"))
            .hint("The server has no SFTP. Ask its admin for “Subsystem sftp” in sshd_config.", &[])
    };
    let mut channel = session.channel_open_session().await.map_err(ssh_error)?;
    channel.request_subsystem(true, "sftp").await.map_err(ssh_error)?;
    let answer = async {
        loop {
            match channel.wait().await {
                Some(russh::ChannelMsg::Success) => return true,
                Some(russh::ChannelMsg::Failure) | Some(russh::ChannelMsg::Close) | Some(russh::ChannelMsg::Eof) | None => return false,
                Some(_) => {}
            }
        }
    };
    if !tokio::time::timeout(Duration::from_secs(15), answer).await.unwrap_or(false) {
        return Err(no_sftp());
    }
    let sftp = russh_sftp::client::SftpSession::new(channel.into_stream())
        .await
        .map_err(|e| Error::new(ErrorKind::Protocol, format!("{host}: {e}")))?;
    sftp.set_timeout(30);
    Ok(sftp)
}
