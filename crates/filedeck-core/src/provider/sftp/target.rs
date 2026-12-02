//! Where and how to reach a server. For a host from ~/.ssh/config, `ssh -G` resolves it: that is
//! OpenSSH's own reading of the config, with `Include`, `Match`, wildcards and defaults exactly as the
//! terminal sees them. So FileDeck and `ssh <host>` never disagree (D6).

use crate::error::{Error, ErrorKind, Result};
use std::path::{Path, PathBuf};
use std::time::Duration;

/// Which ssh-agent to ask for keys.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AgentChoice {
    /// The one in `SSH_AUTH_SOCK`.
    Env,
    Socket(PathBuf),
    Off,
}

#[derive(Clone, Debug)]
pub struct SshTarget {
    /// The name the user knows the host by (the `Host` entry).
    pub alias: String,
    pub hostname: String,
    pub port: u16,
    pub user: String,
    pub identity_files: Vec<PathBuf>,
    pub identities_only: bool,
    pub agent: AgentChoice,
    pub known_hosts: Vec<PathBuf>,
    pub hash_known_hosts: bool,
    pub host_key_alias: Option<String>,
    /// The hops of `ProxyJump`, in order.
    pub jumps: Vec<SshTarget>,
    pub proxy_command: Option<String>,
    /// For reaching the port only; questions to the user have no time limit.
    pub connect_timeout: Duration,
}

/// The options for the `ssh` command that reach a host given by its parts (an own server, not an alias).
pub(crate) fn ssh_args(t: &SshTarget) -> Vec<String> {
    let mut args = vec!["-p".to_owned(), t.port.to_string()];
    if !t.user.is_empty() {
        args.extend(["-l".to_owned(), t.user.clone()]);
    }
    for file in &t.identity_files {
        args.extend(["-i".to_owned(), file.to_string_lossy().into_owned()]);
    }
    if t.identities_only {
        args.extend(["-o".to_owned(), "IdentitiesOnly=yes".to_owned()]);
    }
    if !t.jumps.is_empty() {
        let hops: Vec<String> = t
            .jumps
            .iter()
            .map(|j| format!("{}{}:{}", if j.user.is_empty() { String::new() } else { format!("{}@", j.user) }, j.hostname, j.port))
            .collect();
        args.extend(["-J".to_owned(), hops.join(",")]);
    }
    if let Some(cmd) = &t.proxy_command {
        args.extend(["-o".to_owned(), format!("ProxyCommand={cmd}")]);
    }
    args.push(t.hostname.clone());
    args
}

pub(crate) fn home() -> PathBuf {
    std::env::var_os("HOME").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("/"))
}

impl SshTarget {
    /// A target with OpenSSH's defaults: the agent from the environment, ~/.ssh/known_hosts.
    pub fn new(alias: &str, hostname: &str, port: u16, user: &str) -> Self {
        Self {
            alias: alias.to_owned(),
            hostname: hostname.to_owned(),
            port,
            user: user.to_owned(),
            identity_files: Vec::new(),
            identities_only: false,
            agent: AgentChoice::Env,
            known_hosts: vec![home().join(".ssh/known_hosts")],
            hash_known_hosts: false,
            host_key_alias: None,
            jumps: Vec::new(),
            proxy_command: None,
            connect_timeout: Duration::from_secs(10),
        }
    }

    /// The name the host key is filed under in known_hosts.
    pub fn host_key_name(&self) -> &str {
        self.host_key_alias.as_deref().unwrap_or(&self.hostname)
    }

    /// Resolves a host from ~/.ssh/config with `ssh -G`, hops of `ProxyJump` included.
    pub async fn resolve(alias: &str) -> Result<Self> {
        let (mut target, jump) = Self::from_ssh_g(alias, &ssh_g(alias).await?, &home());
        if let Some(spec) = jump {
            target.jumps = hops(&spec).await?;
        }
        Ok(target)
    }

    /// A server typed in or kept in FileDeck: `ssh -G` still supplies what the configuration says for
    /// every host (`Host *`: keys, known_hosts, hashing), as `ssh user@host` would; the given values win.
    pub async fn from_parts(
        name: &str,
        hostname: &str,
        port: Option<u16>,
        user: Option<&str>,
        identity_file: Option<&str>,
        proxy_jump: Option<&str>,
    ) -> Result<Self> {
        let mut t = Self::resolve(hostname).await?;
        t.alias = name.to_owned();
        if let Some(p) = port {
            t.port = p;
        }
        if let Some(u) = user {
            t.user = u.to_owned();
        }
        if let Some(f) = identity_file {
            let path = expand_tokens(f, &home(), &t.hostname, &t.user);
            t.identity_files.insert(0, PathBuf::from(path));
        }
        if let Some(j) = proxy_jump {
            t.jumps = hops(j).await?;
        }
        Ok(t)
    }

    /// Reads the output of `ssh -G`. Returns the target and its raw `ProxyJump` value, if any.
    pub fn from_ssh_g(alias: &str, text: &str, home: &Path) -> (Self, Option<String>) {
        let mut t = Self::new(alias, alias, 22, &std::env::var("USER").unwrap_or_default());
        t.known_hosts.clear();
        let mut identity = Vec::new();
        let mut known = Vec::new();
        let mut agent = None;
        let mut jump = None;
        for line in text.lines() {
            let Some((key, value)) = line.split_once(' ') else { continue };
            let value = value.trim();
            match key {
                "hostname" => t.hostname = value.to_owned(),
                "port" => t.port = value.parse().unwrap_or(22),
                "user" => t.user = value.to_owned(),
                "identityfile" => identity.push(value.to_owned()),
                "identitiesonly" => t.identities_only = value == "yes",
                "identityagent" => agent = Some(value.to_owned()),
                "userknownhostsfile" => known.extend(value.split_whitespace().map(str::to_owned)),
                "hashknownhosts" => t.hash_known_hosts = value == "yes",
                "hostkeyalias" => t.host_key_alias = Some(value.to_owned()),
                "proxyjump" if value != "none" => jump = Some(value.to_owned()),
                "proxycommand" if value != "none" => t.proxy_command = Some(value.to_owned()),
                "connecttimeout" => {
                    if let Ok(secs) = value.parse() {
                        t.connect_timeout = Duration::from_secs(secs);
                    }
                }
                _ => {}
            }
        }
        let expand = |s: &str| expand_tokens(s, home, &t.hostname, &t.user);
        t.identity_files = identity.iter().map(|s| PathBuf::from(expand(s))).collect();
        t.known_hosts = known.iter().filter(|s| *s != "none").map(|s| PathBuf::from(expand(s))).collect();
        if t.known_hosts.is_empty() {
            t.known_hosts.push(home.join(".ssh/known_hosts"));
        }
        t.agent = match agent.as_deref() {
            None | Some("SSH_AUTH_SOCK") => AgentChoice::Env,
            Some("none") => AgentChoice::Off,
            Some(path) => AgentChoice::Socket(PathBuf::from(expand(path))),
        };
        (t, jump)
    }
}

/// `~` and the tokens OpenSSH allows in IdentityFile and UserKnownHostsFile.
fn expand_tokens(s: &str, home: &Path, host: &str, user: &str) -> String {
    let home = home.to_string_lossy();
    let s = if let Some(rest) = s.strip_prefix("~/") { format!("{home}/{rest}") } else { s.to_owned() };
    let mut out = String::new();
    let mut chars = s.chars();
    while let Some(c) = chars.next() {
        if c != '%' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('d') => out.push_str(&home),
            Some('h') => out.push_str(host),
            Some('r') => out.push_str(user),
            Some('u') => out.push_str(&std::env::var("USER").unwrap_or_default()),
            Some('%') => out.push('%'),
            Some(other) => {
                out.push('%');
                out.push(other);
            }
            None => out.push('%'),
        }
    }
    out
}

/// The hops of a `ProxyJump` value; each is configured like any host, its own ProxyJump is not
/// followed (as in OpenSSH).
async fn hops(spec: &str) -> Result<Vec<SshTarget>> {
    let mut out = Vec::new();
    for hop in spec.split(',') {
        let (user, host, port) =
            parse_hop(hop).ok_or_else(|| Error::new(ErrorKind::Protocol, format!("cannot read ProxyJump entry {hop:?}")))?;
        let (mut t, _) = SshTarget::from_ssh_g(&host, &ssh_g(&host).await?, &home());
        if let Some(user) = user {
            t.user = user;
        }
        if let Some(port) = port {
            t.port = port;
        }
        out.push(t);
    }
    Ok(out)
}

/// One `ProxyJump` hop: `[user@]host[:port]`.
fn parse_hop(hop: &str) -> Option<(Option<String>, String, Option<u16>)> {
    let hop = hop.trim().strip_prefix("ssh://").unwrap_or(hop.trim());
    let (user, rest) = match hop.rsplit_once('@') {
        Some((u, r)) => (Some(u.to_owned()), r),
        None => (None, hop),
    };
    let (host, port) = if let Some(v6) = rest.strip_prefix('[') {
        let (h, after) = v6.split_once(']')?;
        (h.to_owned(), after.strip_prefix(':').and_then(|p| p.parse().ok()))
    } else {
        match rest.rsplit_once(':') {
            Some((h, p)) => (h.to_owned(), Some(p.parse().ok()?)),
            None => (rest.to_owned(), None),
        }
    };
    (!host.is_empty()).then_some((user, host, port))
}

async fn ssh_g(alias: &str) -> Result<String> {
    if alias.starts_with('-') || alias.is_empty() {
        return Err(Error::new(ErrorKind::InvalidName, format!("invalid host name {alias:?}")));
    }
    let run = tokio::process::Command::new("ssh").arg("-G").arg(alias).stdin(std::process::Stdio::null()).kill_on_drop(true).output();
    let out = tokio::time::timeout(Duration::from_secs(5), run)
        .await
        .map_err(|_| Error::new(ErrorKind::Timeout, "ssh -G did not answer"))?
        .map_err(|e| {
            Error::new(ErrorKind::Unsupported, format!("cannot run ssh: {e}"))
                .hint("FileDeck needs the OpenSSH client (“ssh”) to read your SSH configuration.", &[])
        })?;
    if !out.status.success() {
        return Err(Error::new(ErrorKind::Protocol, String::from_utf8_lossy(&out.stderr).trim().to_owned())
            .hint("Your SSH configuration has an error. Run “ssh -G {host}” in a terminal to see it.", &[("host", alias)]));
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_ssh_g() {
        let text = "user deploy\nhostname box.example.org\nport 23\nhashknownhosts yes\nidentitiesonly yes\n\
            identityfile ~/.ssh/id_ed25519\nidentityfile %d/.ssh/hetzner_%r\nuserknownhostsfile ~/.ssh/known_hosts ~/.ssh/known_hosts2\n\
            proxyjump admin@jump.example.org:2222,bastion\nconnecttimeout 7\nidentityagent none\n";
        let (t, jump) = SshTarget::from_ssh_g("box", text, Path::new("/home/q"));
        assert_eq!((t.hostname.as_str(), t.port, t.user.as_str()), ("box.example.org", 23, "deploy"));
        assert_eq!(t.identity_files, vec![PathBuf::from("/home/q/.ssh/id_ed25519"), PathBuf::from("/home/q/.ssh/hetzner_deploy")]);
        assert_eq!(t.known_hosts, vec![PathBuf::from("/home/q/.ssh/known_hosts"), PathBuf::from("/home/q/.ssh/known_hosts2")]);
        assert!(t.identities_only && t.hash_known_hosts);
        assert_eq!(t.agent, AgentChoice::Off);
        assert_eq!(t.connect_timeout, Duration::from_secs(7));
        assert_eq!(jump.as_deref(), Some("admin@jump.example.org:2222,bastion"));
    }

    #[test]
    fn hops() {
        assert_eq!(parse_hop("admin@jump:2222"), Some((Some("admin".into()), "jump".into(), Some(2222))));
        assert_eq!(parse_hop("bastion"), Some((None, "bastion".into(), None)));
        assert_eq!(parse_hop("u@[fe80::1]:22"), Some((Some("u".into()), "fe80::1".into(), Some(22))));
    }
}
