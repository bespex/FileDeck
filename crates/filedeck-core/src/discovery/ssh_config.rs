//! The hosts of ~/.ssh/config, as the source bar lists them: every `Host` entry without wildcards, in the
//! order of the file, `Include` followed. The values of a host (with inheritance from wildcard blocks
//! and `Match`) are not read here: `ssh -G` resolves them when connecting (provider/sftp/target.rs).
//! Also: appending a new host block, with preview, backup and a check by OpenSSH itself (D6).

use crate::error::{Error, ErrorKind, Result};
use std::collections::HashSet;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DiscoveredHost {
    pub alias: String,
    pub file: PathBuf,
    pub line: usize,
    /// What the block itself says (not inherited); for display before `ssh -G` ran.
    pub hostname: Option<String>,
    pub user: Option<String>,
    pub port: Option<u16>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SshConfig {
    pub hosts: Vec<DiscoveredHost>,
    /// Every file read, for watching.
    pub files: Vec<PathBuf>,
    /// Folders of Include patterns: a new file there can add hosts.
    pub include_dirs: Vec<PathBuf>,
}

/// Splits a config line into keyword and arguments: `Key value`, `Key=value`, `"quoted args"`.
fn tokens(line: &str) -> Option<(String, Vec<String>)> {
    let line = line.trim();
    if line.is_empty() || line.starts_with('#') {
        return None;
    }
    let split = line.find(|c: char| c.is_whitespace() || c == '=')?;
    let (key, rest) = line.split_at(split);
    let rest = rest.trim_start();
    let rest = rest.strip_prefix('=').unwrap_or(rest).trim_start();
    let mut args = Vec::new();
    let mut current = String::new();
    let mut quoted = false;
    let mut any = false;
    for c in rest.chars() {
        match c {
            '"' => {
                quoted = !quoted;
                any = true;
            }
            c if c.is_whitespace() && !quoted => {
                if any {
                    args.push(std::mem::take(&mut current));
                    any = false;
                }
            }
            c => {
                current.push(c);
                any = true;
            }
        }
    }
    if any {
        args.push(current);
    }
    Some((key.to_ascii_lowercase(), args))
}

/// A `Host` pattern that names one host (no `*`, `?`, no negation).
pub fn is_concrete(pattern: &str) -> bool {
    !pattern.is_empty() && !pattern.starts_with('!') && !pattern.contains(['*', '?'])
}

fn expand_home(path: &str, home: &Path) -> PathBuf {
    match path.strip_prefix("~/") {
        Some(rest) => home.join(rest),
        None if path == "~" => home.to_owned(),
        None => PathBuf::from(path),
    }
}

struct Reader<'a> {
    home: &'a Path,
    seen_files: HashSet<PathBuf>,
    seen_hosts: HashSet<String>,
    out: SshConfig,
}

impl Reader<'_> {
    fn read(&mut self, file: &Path, depth: usize) {
        // OpenSSH stops at 16 levels; a loop of includes ends here as well
        if depth > 16 || !self.seen_files.insert(file.to_owned()) {
            return;
        }
        let Ok(text) = std::fs::read_to_string(file) else { return };
        self.out.files.push(file.to_owned());
        // Indices into out.hosts of the current Host block
        let mut block: Vec<usize> = Vec::new();
        for (index, line) in text.lines().enumerate() {
            let Some((key, args)) = tokens(line) else { continue };
            match key.as_str() {
                "host" => {
                    block.clear();
                    for pattern in &args {
                        if is_concrete(pattern) && self.seen_hosts.insert(pattern.clone()) {
                            block.push(self.out.hosts.len());
                            self.out.hosts.push(DiscoveredHost {
                                alias: pattern.clone(),
                                file: file.to_owned(),
                                line: index + 1,
                                hostname: None,
                                user: None,
                                port: None,
                            });
                        }
                    }
                }
                "match" => block.clear(),
                "include" => {
                    for pattern in &args {
                        let path = expand_home(pattern, self.home);
                        // Relative includes of the user's config are relative to ~/.ssh
                        let path = if path.is_relative() { self.home.join(".ssh").join(path) } else { path };
                        if let Some(dir) = path.parent() {
                            self.out.include_dirs.push(dir.to_owned());
                        }
                        let mut found: Vec<PathBuf> = glob::glob(&path.to_string_lossy()).into_iter().flatten().flatten().collect();
                        found.sort();
                        for f in found {
                            self.read(&f, depth + 1);
                        }
                    }
                }
                "hostname" | "user" | "port" => {
                    // The first value wins in ssh_config, also within a block
                    for &i in &block {
                        let host = &mut self.out.hosts[i];
                        let value = args.first().cloned();
                        match key.as_str() {
                            "hostname" if host.hostname.is_none() => host.hostname = value,
                            "user" if host.user.is_none() => host.user = value,
                            "port" if host.port.is_none() => host.port = value.and_then(|v| v.parse().ok()),
                            _ => {}
                        }
                    }
                }
                _ => {}
            }
        }
    }
}

/// Reads `file` (normally ~/.ssh/config) with all its includes. A missing file means: no hosts.
pub fn read(file: &Path, home: &Path) -> SshConfig {
    let mut reader = Reader { home, seen_files: HashSet::new(), seen_hosts: HashSet::new(), out: SshConfig::default() };
    reader.read(file, 0);
    let mut dirs = reader.out.include_dirs.clone();
    dirs.sort();
    dirs.dedup();
    reader.out.include_dirs = dirs;
    reader.out
}

/// A host block for ~/.ssh/config, as the connection assistant made it.
#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HostBlock {
    pub alias: String,
    pub hostname: String,
    pub user: Option<String>,
    pub port: Option<u16>,
    pub identity_file: Option<String>,
    pub proxy_jump: Option<String>,
}

/// Where the block goes and how it reads: shown to the user before anything is written.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BlockPreview {
    pub text: String,
    /// 1-based line the block is put before; `None`: at the end.
    pub before_line: Option<usize>,
}

fn plain(value: &str, what: &str) -> Result<()> {
    if value.is_empty() || value.chars().any(|c| c.is_whitespace() || c == '"' || c == '#') {
        return Err(Error::new(ErrorKind::InvalidName, format!("{what} {value:?}"))
            .hint("“{value}” cannot be used here: no spaces, quotes or “#”.", &[("value", value)]));
    }
    Ok(())
}

impl HostBlock {
    fn check(&self) -> Result<()> {
        plain(&self.alias, "alias")?;
        if !is_concrete(&self.alias) {
            return Err(Error::new(ErrorKind::InvalidName, "alias with wildcard")
                .hint("A name for a server must not contain “*”, “?” or “!”.", &[]));
        }
        plain(&self.hostname, "hostname")?;
        if let Some(u) = &self.user {
            plain(u, "user")?;
        }
        if let Some(j) = &self.proxy_jump {
            plain(j, "proxy jump")?;
        }
        if let Some(f) = &self.identity_file
            && (f.contains('"') || f.contains('\n'))
        {
            return Err(Error::new(ErrorKind::InvalidName, "identity file"));
        }
        Ok(())
    }

    pub fn text(&self) -> String {
        let date = chrono::Local::now().format("%Y-%m-%d");
        let mut t = format!("# Added by FileDeck on {date}\nHost {}\n    HostName {}\n", self.alias, self.hostname);
        if let Some(u) = &self.user {
            t += &format!("    User {u}\n");
        }
        if let Some(p) = self.port.filter(|p| *p != 22) {
            t += &format!("    Port {p}\n");
        }
        if let Some(f) = &self.identity_file {
            t += &if f.contains(' ') { format!("    IdentityFile \"{f}\"\n") } else { format!("    IdentityFile {f}\n") };
            t += "    IdentitiesOnly yes\n";
        }
        if let Some(j) = &self.proxy_jump {
            t += &format!("    ProxyJump {j}\n");
        }
        t
    }
}

/// The line of the first catch-all block (`Host *`, `Match all`) in the file itself: a new host must
/// come before it, or its settings lose against the defaults there (the first value wins).
fn catch_all_line(text: &str) -> Option<usize> {
    text.lines().enumerate().find_map(|(i, line)| {
        let (key, args) = tokens(line)?;
        let all = (key == "host" && args == ["*"]) || (key == "match" && args.iter().any(|a| a.eq_ignore_ascii_case("all")));
        all.then_some(i + 1)
    })
}

/// How the block would be added to `file`. Refuses a name that is taken.
pub fn preview(file: &Path, home: &Path, block: &HostBlock) -> Result<BlockPreview> {
    block.check()?;
    if read(file, home).hosts.iter().any(|h| h.alias == block.alias) {
        return Err(Error::new(ErrorKind::AlreadyExists, format!("host {} exists", block.alias))
            .hint("~/.ssh/config already has a host “{name}”. Choose another name.", &[("name", &block.alias)]));
    }
    let text = std::fs::read_to_string(file).unwrap_or_default();
    Ok(BlockPreview { text: block.text(), before_line: catch_all_line(&text) })
}

/// Adds the block: backup first, then the new file beside the old and moved into place; finally
/// OpenSSH reads it back (`ssh -F <file> -G <alias>`). If that does not give the host name, the
/// backup comes back. Returns the backup's path.
pub async fn append(file: &Path, home: &Path, block: &HostBlock) -> Result<Option<PathBuf>> {
    let plan = preview(file, home, block)?;
    let old = std::fs::read_to_string(file).ok();
    let backup = match &old {
        Some(text) => {
            let stamp = chrono::Local::now().format("%Y%m%d-%H%M%S");
            let path = file.with_file_name(format!("config.filedeck-{stamp}.bak"));
            std::fs::write(&path, text)?;
            Some(path)
        }
        None => None,
    };
    let old_text = old.clone().unwrap_or_default();
    let new_text = match plan.before_line {
        Some(line) => {
            let mut lines: Vec<&str> = old_text.lines().collect();
            let insert = format!("{}\n", plan.text.trim_end());
            let at = line - 1;
            let head = lines[..at].join("\n");
            let tail = lines.split_off(at).join("\n");
            let head = if head.is_empty() { String::new() } else { format!("{head}\n") };
            format!("{head}{insert}\n{tail}\n")
        }
        None => {
            let sep = if old_text.is_empty() || old_text.ends_with("\n\n") {
                ""
            } else if old_text.ends_with('\n') {
                "\n"
            } else {
                "\n\n"
            };
            format!("{old_text}{sep}{}", plan.text)
        }
    };
    if let Some(dir) = file.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let part = file.with_file_name("config.filedeck-part");
    std::fs::write(&part, &new_text)?;
    {
        use std::os::unix::fs::PermissionsExt;
        // ssh refuses a config others may write; 600 like OpenSSH's own advice
        let mode = std::fs::metadata(file).map(|m| m.permissions().mode() & 0o777).unwrap_or(0o600);
        std::fs::set_permissions(&part, std::fs::Permissions::from_mode(mode & 0o644))?;
    }
    std::fs::rename(&part, file)?;

    let restore = |why: Error| -> Error {
        match &old {
            Some(text) => {
                let _ = std::fs::write(file, text);
            }
            None => {
                let _ = std::fs::remove_file(file);
            }
        }
        why
    };
    let out = tokio::process::Command::new("ssh")
        .arg("-F")
        .arg(file)
        .arg("-G")
        .arg(&block.alias)
        .stdin(std::process::Stdio::null())
        .kill_on_drop(true)
        .output()
        .await
        .map_err(|e| restore(Error::new(ErrorKind::Unsupported, format!("cannot run ssh: {e}"))))?;
    let resolved = String::from_utf8_lossy(&out.stdout);
    let hostname = resolved.lines().find_map(|l| l.strip_prefix("hostname ")).unwrap_or("");
    if !out.status.success() || !hostname.eq_ignore_ascii_case(&block.hostname) {
        return Err(restore(
            Error::new(ErrorKind::Protocol, format!("ssh reads {hostname:?}: {}", String::from_utf8_lossy(&out.stderr).trim()))
                .hint("OpenSSH does not read the new entry as intended. ~/.ssh/config is unchanged.", &[]),
        ));
    }
    Ok(backup)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write(dir: &Path, name: &str, text: &str) -> PathBuf {
        let p = dir.join(name);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(&p, text).unwrap();
        p
    }

    #[test]
    fn hosts_includes_wildcards_and_match() {
        let home = tempfile::tempdir().unwrap();
        let h = home.path();
        let config = write(
            h,
            ".ssh/config",
            "# comment\nInclude config.d/*.conf\nHost box storage\n  HostName=box.example.org\n  Port 23\n  Port 24\n\
             Host *.internal !bad web-?\n  User ops\nHost \"quoted name\" box\n  User nobody\nMatch host foo\n  User x\n\
             Include ~/.ssh/loop\nHost *\n  ServerAliveInterval 30\n",
        );
        write(h, ".ssh/config.d/10-work.conf", "Host work\n  HostName work.example.org\n  User me\n");
        write(h, ".ssh/config.d/ignored.txt", "Host ignored\n");
        write(h, ".ssh/loop", "Include ~/.ssh/config\nHost looped\n");
        let c = read(&config, h);
        let aliases: Vec<&str> = c.hosts.iter().map(|x| x.alias.as_str()).collect();
        assert_eq!(aliases, ["work", "box", "storage", "quoted name", "looped"]);
        let box_ = &c.hosts[1];
        assert_eq!((box_.hostname.as_deref(), box_.port, box_.line), (Some("box.example.org"), Some(23), 3));
        assert_eq!(c.hosts[0].user.as_deref(), Some("me"));
        assert_eq!(c.files.len(), 3);
        assert!(c.include_dirs.contains(&h.join(".ssh/config.d")));
        assert!(read(&h.join("missing"), h).hosts.is_empty());
    }

    #[test]
    fn preview_places_the_block_before_host_star() {
        let home = tempfile::tempdir().unwrap();
        let config = write(home.path(), ".ssh/config", "Host a\n  HostName a.org\n\nHost *\n  User x\n");
        let block = HostBlock {
            alias: "hetzner".into(),
            hostname: "u123.your-storagebox.de".into(),
            user: Some("u123".into()),
            port: Some(23),
            identity_file: Some("~/.ssh/filedeck_hetzner".into()),
            proxy_jump: None,
        };
        let p = preview(&config, home.path(), &block).unwrap();
        assert_eq!(p.before_line, Some(4));
        assert!(p.text.contains("Host hetzner\n    HostName u123.your-storagebox.de\n    User u123\n    Port 23\n"));
        let taken = HostBlock { alias: "a".into(), ..block.clone() };
        assert_eq!(preview(&config, home.path(), &taken).unwrap_err().kind, ErrorKind::AlreadyExists);
        let bad = HostBlock { alias: "two words".into(), ..block };
        assert_eq!(preview(&config, home.path(), &bad).unwrap_err().kind, ErrorKind::InvalidName);
    }

    #[tokio::test]
    async fn append_writes_backs_up_and_is_read_by_openssh() {
        let home = tempfile::tempdir().unwrap();
        let config = write(home.path(), ".ssh/config", "Host a\n  HostName a.org\n\nHost *\n  Port 2200\n");
        let block = HostBlock { alias: "neu".into(), hostname: "neu.example.org".into(), port: Some(2222), ..Default::default() };
        let backup = append(&config, home.path(), &block).await.unwrap().unwrap();
        assert_eq!(std::fs::read_to_string(&backup).unwrap(), "Host a\n  HostName a.org\n\nHost *\n  Port 2200\n");
        let text = std::fs::read_to_string(&config).unwrap();
        assert!(text.find("Host neu").unwrap() < text.find("Host *").unwrap(), "{text}");
        let out = std::process::Command::new("ssh").arg("-F").arg(&config).args(["-G", "neu"]).output().unwrap();
        let out = String::from_utf8_lossy(&out.stdout);
        assert!(out.contains("hostname neu.example.org") && out.contains("port 2222"), "the block wins over Host *");
        assert_eq!(read(&config, home.path()).hosts.len(), 2);
        // A new file is made as well
        let fresh = home.path().join("other/config");
        assert!(append(&fresh, home.path(), &block).await.unwrap().is_none());
        assert!(std::fs::read_to_string(&fresh).unwrap().contains("Host neu"));
    }
}
