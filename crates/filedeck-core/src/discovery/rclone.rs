//! The remotes of rclone (M6c): read from rclone.conf itself (an INI file), so the source bar knows them
//! without starting rclone. Only names and types are read; credentials stay where they are.

use std::path::{Path, PathBuf};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Remote {
    pub name: String,
    /// rclone's type: "drive", "s3", "onedrive", "webdav" …
    pub kind: String,
}

/// The remotes in `config`; none when the file is missing, unreadable or encrypted.
pub fn read(config: &Path) -> Vec<Remote> {
    std::fs::read_to_string(config).map(|t| parse(&t)).unwrap_or_default()
}

fn parse(text: &str) -> Vec<Remote> {
    // An encrypted config only opens with its password: nothing to show
    if text.trim_start().starts_with("RCLONE_ENCRYPT_V0:") {
        return Vec::new();
    }
    let mut out: Vec<Remote> = Vec::new();
    for line in text.lines().map(str::trim) {
        if let Some(name) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
            out.push(Remote { name: name.trim().to_owned(), kind: String::new() });
        } else if let Some((key, value)) = line.split_once('=')
            && key.trim() == "type"
            && let Some(last) = out.last_mut()
        {
            last.kind = value.trim().to_owned();
        }
    }
    // A section without a type is no remote (rclone ignores it too)
    out.retain(|r| !r.name.is_empty() && !r.kind.is_empty());
    out
}

/// The rclone program: on PATH, else where installers put it.
pub fn find(home: &Path) -> Option<PathBuf> {
    let in_path =
        std::env::var_os("PATH").into_iter().flat_map(|p| std::env::split_paths(&p).collect::<Vec<_>>()).map(|d| d.join("rclone"));
    let usual =
        [home.join(".local/bin/rclone"), home.join("bin/rclone"), PathBuf::from("/usr/local/bin/rclone"), PathBuf::from("/usr/bin/rclone")];
    in_path.chain(usual).find(|p| {
        use std::os::unix::fs::PermissionsExt;
        std::fs::metadata(p).is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn remotes_from_the_config() {
        let text = "\n[GDRIVE]\ntype = drive\nscope = drive\ntoken = {\"access_token\":\"x\"}\n\n[hetzner-s3]\ntype=s3\nprovider = Other\n\n[broken]\nfoo = bar\n";
        assert_eq!(
            parse(text),
            [Remote { name: "GDRIVE".into(), kind: "drive".into() }, Remote { name: "hetzner-s3".into(), kind: "s3".into() }]
        );
        assert!(parse("RCLONE_ENCRYPT_V0:\nabc").is_empty());
        assert!(read(Path::new("/no/such/rclone.conf")).is_empty());
    }
}
