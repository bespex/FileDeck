//! Before connecting: which keys can log in to a host, and does known_hosts know it? For the welcome
//! window, one sentence per host (docs/einrichtung.md, "Server").

use super::known_hosts;
use super::target::{AgentChoice, SshTarget};
use crate::error::Hint;
use russh::keys::PublicKey;
use russh::keys::agent::AgentIdentity;
use russh::keys::agent::client::AgentClient;
use serde::Serialize;
use std::collections::BTreeMap;
use std::path::Path;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Agent {
    Running,
    /// Off in the configuration (`IdentityAgent none`).
    Off,
    /// None found in `SSH_AUTH_SOCK`, or it does not answer.
    Missing,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct KeyFile {
    pub path: String,
    pub encrypted: bool,
    pub in_agent: bool,
    /// Readable by others: OpenSSH refuses such keys.
    pub too_open: bool,
}

/// What will log in, best first.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Login {
    /// A key the agent holds (one named for the host, or any where the host takes any).
    AgentKey,
    /// A key file without passphrase.
    KeyFile,
    /// Only keys with a passphrase that the agent does not hold: QuaiDeck will ask for it.
    LockedKey,
    /// No key at all: password, or set up a key.
    NoKey,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct KeyReport {
    pub agent: Agent,
    pub agent_keys: usize,
    pub files: Vec<KeyFile>,
    pub login: Login,
    pub host_known: bool,
    pub hints: Vec<Hint>,
}

fn hint(key: &str, params: &[(&str, &str)]) -> Hint {
    Hint { key: key.to_owned(), params: params.iter().map(|(k, v)| ((*k).to_owned(), (*v).to_owned())).collect::<BTreeMap<_, _>>() }
}

fn public_of(path: &Path) -> Option<PublicKey> {
    let mut p = path.as_os_str().to_owned();
    p.push(".pub");
    russh::keys::load_public_key(std::path::PathBuf::from(p)).ok()
}

/// The keys the agent holds; `None` if there is no agent to ask.
async fn agent_keys(choice: &AgentChoice) -> Option<Vec<PublicKey>> {
    let mut agent = match choice {
        AgentChoice::Off => return None,
        AgentChoice::Env => AgentClient::connect_env().await.ok()?,
        AgentChoice::Socket(p) => AgentClient::connect_uds(p).await.ok()?,
    };
    let ids = agent.request_identities().await.ok()?;
    Some(
        ids.into_iter()
            .filter_map(|i| match i {
                AgentIdentity::PublicKey { key, .. } => Some(key),
                _ => None,
            })
            .collect(),
    )
}

pub async fn check(target: &SshTarget) -> KeyReport {
    use std::os::unix::fs::PermissionsExt;
    let in_agent = agent_keys(&target.agent).await;
    let agent = match (&target.agent, &in_agent) {
        (AgentChoice::Off, _) => Agent::Off,
        (_, Some(_)) => Agent::Running,
        (_, None) => Agent::Missing,
    };
    let held = in_agent.clone().unwrap_or_default();
    let mut files = Vec::new();
    for path in target.identity_files.iter().filter(|p| p.is_file()) {
        let encrypted = matches!(russh::keys::load_secret_key(path, None), Err(russh::keys::Error::KeyIsEncrypted));
        let public = public_of(path);
        let mode = std::fs::metadata(path).map(|m| m.permissions().mode()).unwrap_or(0o600);
        files.push(KeyFile {
            path: path.display().to_string(),
            encrypted,
            in_agent: public.is_some_and(|p| held.iter().any(|k| k.key_data() == p.key_data())),
            too_open: mode & 0o077 != 0,
        });
    }
    let login = if files.iter().any(|f| f.in_agent) || (!target.identities_only && !held.is_empty()) {
        Login::AgentKey
    } else if files.iter().any(|f| !f.encrypted) {
        Login::KeyFile
    } else if !files.is_empty() {
        Login::LockedKey
    } else {
        Login::NoKey
    };
    let mut hints = Vec::new();
    if agent == Agent::Missing {
        hints.push(hint("No ssh-agent answers. Keys with a passphrase then need it at every start of QuaiDeck.", &[]));
    }
    for f in files.iter().filter(|f| f.too_open) {
        hints
            .push(hint("“{path}” can be read by others; OpenSSH refuses such keys. Fix it with “chmod 600 {path}”.", &[("path", &f.path)]));
    }
    if login == Login::LockedKey && agent == Agent::Running {
        let path = files.iter().find(|f| f.encrypted).map(|f| f.path.clone()).unwrap_or_default();
        hints.push(hint(
            "Your key is locked. Unlock it once with “ssh-add {path}”, or QuaiDeck asks for its passphrase.",
            &[("path", &path)],
        ));
    }
    if login == Login::NoKey {
        hints.push(hint(
            "No key for {host}: QuaiDeck will ask for the password. A key is more convenient and safer.",
            &[("host", &target.alias)],
        ));
    }
    let host_known = known_hosts::is_known(&target.known_hosts, target.host_key_name(), target.port);
    KeyReport { agent, agent_keys: held.len(), files, login, host_known, hints }
}
