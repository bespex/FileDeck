//! Checking a server's key against known_hosts, as OpenSSH does: plain and hashed names, `[host]:port`,
//! wildcards and negation, `@revoked`. Written here because a single unreadable line must not make the
//! whole file unusable (russh's reader gives up on the first one).

use data_encoding::BASE64;
use hmac::{Hmac, KeyInit, Mac};
use russh::keys::PublicKey;
use sha1::Sha1;
use std::io::Write;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum HostKeyCheck {
    Known,
    Unknown,
    /// Another key of the same type is on file: possibly an attack, never connect.
    Changed {
        file: PathBuf,
        line: usize,
    },
    Revoked,
}

/// How the host appears in known_hosts.
pub fn host_entry(host: &str, port: u16) -> String {
    if port == 22 { host.to_owned() } else { format!("[{host}]:{port}") }
}

fn glob(pattern: &str, text: &str) -> bool {
    let (p, t): (Vec<char>, Vec<char>) = (pattern.chars().collect(), text.chars().collect());
    let (mut pi, mut ti, mut star, mut mark) = (0, 0, None, 0);
    while ti < t.len() {
        if pi < p.len() && (p[pi] == '?' || p[pi].eq_ignore_ascii_case(&t[ti])) {
            pi += 1;
            ti += 1;
        } else if pi < p.len() && p[pi] == '*' {
            star = Some(pi);
            mark = ti;
            pi += 1;
        } else if let Some(s) = star {
            pi = s + 1;
            mark += 1;
            ti = mark;
        } else {
            return false;
        }
    }
    p[pi..].iter().all(|c| *c == '*')
}

fn hashed_matches(entry: &str, host: &str) -> bool {
    let mut parts = entry.split('|').skip(2);
    let (Some(salt), Some(hash)) = (parts.next(), parts.next()) else { return false };
    let (Ok(salt), Ok(hash)) = (BASE64.decode(salt.as_bytes()), BASE64.decode(hash.as_bytes())) else { return false };
    let Ok(mac) = Hmac::<Sha1>::new_from_slice(&salt) else { return false };
    mac.chain_update(host.as_bytes()).verify_slice(&hash).is_ok()
}

/// Whether the host list of a known_hosts line names `host` (already in `[host]:port` form).
fn names_host(list: &str, host: &str) -> bool {
    let mut hit = false;
    for entry in list.split(',') {
        if entry.starts_with("|1|") {
            hit |= hashed_matches(entry, host);
        } else if let Some(negated) = entry.strip_prefix('!') {
            if glob(negated, host) {
                return false;
            }
        } else {
            hit |= glob(entry, host);
        }
    }
    hit
}

pub fn check(files: &[PathBuf], host: &str, port: u16, key: &PublicKey) -> HostKeyCheck {
    let wanted = host_entry(host, port);
    let mut changed = None;
    let mut known = false;
    for file in files {
        let Ok(text) = std::fs::read_to_string(file) else { continue };
        for (index, line) in text.lines().enumerate() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let mut fields = line.split_whitespace();
            let mut first = fields.next().unwrap_or("");
            let mut revoked = false;
            if let Some(marker) = first.strip_prefix('@') {
                if marker != "revoked" {
                    // @cert-authority: FileDeck does not check host certificates
                    continue;
                }
                revoked = true;
                first = fields.next().unwrap_or("");
            }
            let (Some(_kind), Some(blob)) = (fields.next(), fields.next()) else { continue };
            if !names_host(first, &wanted) {
                continue;
            }
            let Ok(recorded) = russh::keys::parse_public_key_base64(blob) else { continue };
            if revoked {
                if recorded.key_data() == key.key_data() {
                    return HostKeyCheck::Revoked;
                }
            } else if recorded.key_data() == key.key_data() {
                known = true;
            } else if recorded.algorithm() == key.algorithm() && changed.is_none() {
                changed = Some((file.clone(), index + 1));
            }
        }
    }
    match (known, changed) {
        (true, _) => HostKeyCheck::Known,
        (false, Some((file, line))) => HostKeyCheck::Changed { file, line },
        (false, None) => HostKeyCheck::Unknown,
    }
}

/// Whether known_hosts has any key for the host: if not, the first connect will ask.
pub fn is_known(files: &[PathBuf], host: &str, port: u16) -> bool {
    let wanted = host_entry(host, port);
    files.iter().filter_map(|f| std::fs::read_to_string(f).ok()).any(|text| {
        text.lines().any(|line| {
            let first = line.split_whitespace().next().unwrap_or("");
            !first.starts_with('#') && !first.starts_with('@') && names_host(first, &wanted)
        })
    })
}

/// Files the key for `host`, hashed if the configuration says so (`HashKnownHosts`).
pub fn learn(file: &Path, host: &str, port: u16, key: &PublicKey, hashed: bool) -> std::io::Result<()> {
    let name = host_entry(host, port);
    let name = if hashed {
        let mut salt = Vec::with_capacity(32);
        salt.extend_from_slice(uuid::Uuid::new_v4().as_bytes());
        salt.extend_from_slice(uuid::Uuid::new_v4().as_bytes());
        salt.truncate(20);
        let mac = Hmac::<Sha1>::new_from_slice(&salt).map_err(std::io::Error::other)?.chain_update(name.as_bytes()).finalize();
        format!("|1|{}|{}", BASE64.encode(&salt), BASE64.encode(&mac.into_bytes()))
    } else {
        name
    };
    let openssh = key.to_openssh().map_err(std::io::Error::other)?;
    let mut parts = openssh.split_whitespace();
    let (Some(kind), Some(blob)) = (parts.next(), parts.next()) else {
        return Err(std::io::Error::other("cannot encode the key"));
    };
    if let Some(dir) = file.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let needs_newline = std::fs::read(file).map(|b| !b.is_empty() && !b.ends_with(b"\n")).unwrap_or(false);
    let mut f = std::fs::OpenOptions::new().create(true).append(true).open(file)?;
    if needs_newline {
        f.write_all(b"\n")?;
    }
    writeln!(f, "{name} {kind} {blob}")
}

#[cfg(test)]
mod tests {
    use super::*;

    const ED_A: &str = "AAAAC3NzaC1lZDI1NTE5AAAAIJfLXnNxoBs8kd3iW5Farp+4B+ftJuuUP+E7JCd/MUFl";
    const ED_B: &str = "AAAAC3NzaC1lZDI1NTE5AAAAIBbua3PvE/JMlYv1OjilM8mv6Pj4H7+wKTRvOI0VYprl";

    fn key(b: &str) -> PublicKey {
        russh::keys::parse_public_key_base64(b).unwrap()
    }

    #[test]
    fn plain_hashed_changed_revoked() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("known_hosts");
        std::fs::write(&file, format!("# comment\nbroken line\nexample.org ssh-ed25519 {ED_A}\n[box.example.org]:23 ssh-ed25519 {ED_B}\n"))
            .unwrap();
        let files = vec![file.clone()];
        assert_eq!(check(&files, "example.org", 22, &key(ED_A)), HostKeyCheck::Known);
        assert_eq!(check(&files, "example.org", 22, &key(ED_B)), HostKeyCheck::Changed { file: file.clone(), line: 3 });
        assert_eq!(check(&files, "box.example.org", 23, &key(ED_B)), HostKeyCheck::Known);
        assert_eq!(check(&files, "box.example.org", 22, &key(ED_B)), HostKeyCheck::Unknown);

        learn(&file, "new.example.org", 2222, &key(ED_A), true).unwrap();
        assert!(std::fs::read_to_string(&file).unwrap().lines().last().unwrap().starts_with("|1|"));
        assert_eq!(check(&files, "new.example.org", 2222, &key(ED_A)), HostKeyCheck::Known);
        assert_eq!(check(&files, "new.example.org", 22, &key(ED_A)), HostKeyCheck::Unknown);

        std::fs::write(&file, format!("@revoked * ssh-ed25519 {ED_A}\nexample.org ssh-ed25519 {ED_A}\n")).unwrap();
        assert_eq!(check(&files, "example.org", 22, &key(ED_A)), HostKeyCheck::Revoked);
    }

    #[test]
    fn patterns() {
        assert!(names_host("*.example.org,!bad.example.org", "a.example.org"));
        assert!(!names_host("*.example.org,!bad.example.org", "bad.example.org"));
        assert!(names_host("10.0.0.?", "10.0.0.7"));
        assert!(!names_host("other", "example.org"));
    }
}
