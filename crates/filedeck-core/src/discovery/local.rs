//! Local places for the source bar: the home folder, the XDG user folders, GTK bookmarks and mounted drives
//! (docs/einrichtung.md, section 1).

use crate::paths::Paths;
use serde::Serialize;
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum PlaceKind {
    Home,
    UserDir,
    Bookmark,
    Mount,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Place {
    pub kind: PlaceKind,
    pub name: String,
    pub path: PathBuf,
}

/// `XDG_DOCUMENTS_DIR="$HOME/Dokumente"` → the folders that exist and are not the home itself.
pub fn user_dirs(text: &str, home: &Path) -> Vec<Place> {
    let mut out = Vec::new();
    for line in text.lines() {
        let line = line.trim();
        if line.starts_with('#') {
            continue;
        }
        let Some((_, value)) = line.split_once('=') else { continue };
        let value = value.trim().trim_matches('"');
        let path = match value.strip_prefix("$HOME") {
            Some(rest) => home.join(rest.trim_start_matches('/')),
            None => PathBuf::from(value),
        };
        if path == home || !path.is_absolute() {
            continue;
        }
        let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        out.push(Place { kind: PlaceKind::UserDir, name, path });
    }
    out
}

fn percent_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%'
            && i + 2 < bytes.len()
            && let Ok(b) = u8::from_str_radix(&s[i + 1..i + 3], 16)
        {
            out.push(b);
            i += 3;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// GTK bookmarks: `file:///path Name`. Bookmarks of other schemes (sftp://, smb://) are left out.
pub fn bookmarks(text: &str) -> Vec<Place> {
    text.lines()
        .filter_map(|line| {
            let (uri, label) = line.trim().split_once(' ').map(|(u, l)| (u, Some(l.trim()))).unwrap_or((line.trim(), None));
            let path = PathBuf::from(percent_decode(uri.strip_prefix("file://")?));
            let name = label
                .filter(|l| !l.is_empty())
                .map(str::to_owned)
                .or_else(|| path.file_name().map(|n| n.to_string_lossy().into_owned()))?;
            Some(Place { kind: PlaceKind::Bookmark, name, path })
        })
        .collect()
}

/// `\040` and friends in /proc/self/mountinfo.
fn octal_decode(s: &str) -> String {
    let mut out = Vec::new();
    let b = s.as_bytes();
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'\\'
            && i + 3 < b.len()
            && let Ok(v) = u8::from_str_radix(&s[i + 1..i + 4], 8)
        {
            out.push(v);
            i += 4;
            continue;
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Drives mounted for the user: below /media, /run/media or /mnt.
pub fn mounts(mountinfo: &str) -> Vec<Place> {
    let mut out: Vec<Place> = mountinfo
        .lines()
        .filter_map(|line| {
            let point = octal_decode(line.split_whitespace().nth(4)?);
            let user_mount = ["/media/", "/run/media/", "/mnt/"].iter().any(|p| point.starts_with(p));
            if !user_mount {
                return None;
            }
            let path = PathBuf::from(point);
            let name = path.file_name()?.to_string_lossy().into_owned();
            Some(Place { kind: PlaceKind::Mount, name, path })
        })
        .collect();
    out.dedup_by(|a, b| a.path == b.path);
    out
}

/// Everything local, home first. Places that do not exist (any more) are left out.
pub fn discover(paths: &Paths) -> Vec<Place> {
    let mut out = vec![Place { kind: PlaceKind::Home, name: "Home".into(), path: paths.home.clone() }];
    let read = |p: PathBuf| std::fs::read_to_string(p).unwrap_or_default();
    out.extend(user_dirs(&read(paths.config_home.join("user-dirs.dirs")), &paths.home));
    out.extend(bookmarks(&read(paths.config_home.join("gtk-3.0/bookmarks"))));
    out.extend(mounts(&read(paths.mountinfo.clone())));
    let mut seen = std::collections::HashSet::new();
    out.retain(|p| p.path.is_dir() && seen.insert(p.path.clone()));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_three_files() {
        let home = Path::new("/home/q");
        let dirs =
            user_dirs("# x\nXDG_DESKTOP_DIR=\"$HOME/Schreibtisch\"\nXDG_PUBLICSHARE_DIR=\"$HOME/\"\nXDG_MUSIC_DIR=\"/data/Musik\"\n", home);
        assert_eq!(dirs.iter().map(|d| d.path.to_str().unwrap()).collect::<Vec<_>>(), ["/home/q/Schreibtisch", "/data/Musik"]);
        assert_eq!(dirs[0].name, "Schreibtisch");

        let marks = bookmarks("file:///home/q/Projekte%20alt Projekte\nfile:///srv/data\nsftp://box/home Server\n");
        assert_eq!(marks.len(), 2);
        assert_eq!((marks[0].name.as_str(), marks[0].path.to_str().unwrap()), ("Projekte", "/home/q/Projekte alt"));
        assert_eq!(marks[1].name, "data");

        let info = "25 31 0:23 / /sys rw - sysfs sysfs rw\n\
                    90 31 8:17 / /media/q/USB\\040Stick rw,nosuid - vfat /dev/sdb1 rw\n\
                    91 31 8:18 / /run/media/q/Backup rw - ext4 /dev/sdc1 rw\n";
        let m = mounts(info);
        assert_eq!(m.iter().map(|p| p.name.as_str()).collect::<Vec<_>>(), ["USB Stick", "Backup"]);
    }
}
