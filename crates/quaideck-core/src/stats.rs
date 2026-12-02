//! Folder statistics (M6b): walks a folder of any source through `list`, a few folders at a time, and
//! reports what it found so far while it goes. Links are counted, never followed; where a source can
//! read them, links pointing out of the folder are listed.

use crate::error::{Error, ErrorKind, Result};
use crate::model::{EntryKind, Locator};
use crate::provider::StorageProvider;
use futures::stream::{FuturesUnordered, StreamExt};
use serde::Serialize;
use std::time::{Duration, Instant};
use tokio_util::sync::CancellationToken;

/// Folders listed at the same time: enough to hide a server's round trips, few enough to stay polite.
const AT_ONCE: usize = 4;
/// Lists in the result are cut here; the counts stay exact.
const LIST_MAX: usize = 1000;
/// How often the window hears about progress.
const EVERY: Duration = Duration::from_millis(150);

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DirStats {
    /// Entries directly in the folder, and how many of them are folders.
    pub direct: u64,
    pub direct_dirs: u64,
    /// Everything below it, at any depth.
    pub files: u64,
    pub dirs: u64,
    pub links: u64,
    pub others: u64,
    /// 0: empty; 1: entries only directly in it; n: the deepest entry is n levels down.
    pub depth: u32,
    /// Bytes of all files (what links point to is not counted).
    pub bytes: u64,
    pub largest: Option<Largest>,
    /// Links whose target lies outside the folder (at most `LIST_MAX`).
    pub links_out: Vec<LinkOut>,
    pub links_out_count: u64,
    /// Folders that could not be listed (no permission …), at most `LIST_MAX`.
    pub unreadable: Vec<Locator>,
    pub unreadable_count: u64,
    /// Folders listed so far.
    pub scanned: u64,
    pub done: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Largest {
    pub locator: Locator,
    pub size: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct LinkOut {
    pub link: Locator,
    pub target: String,
}

/// Walks `root`. `progress` hears the counts so far now and then; the last call has `done`.
pub async fn scan(p: &dyn StorageProvider, root: &Locator, progress: impl Fn(&DirStats), cancel: CancellationToken) -> Result<DirStats> {
    let base = normalize("/", root.as_str());
    let mut stats = DirStats::default();
    let mut waiting: Vec<(Locator, u32)> = vec![(root.clone(), 1)];
    let mut running = FuturesUnordered::new();
    let mut told = Instant::now();
    loop {
        while running.len() < AT_ONCE {
            let Some((dir, level)) = waiting.pop() else { break };
            running.push(async move {
                let entries = list_all(p, &dir).await;
                (dir, level, entries)
            });
        }
        let next = tokio::select! {
            biased;
            _ = cancel.cancelled() => return Err(Error::new(ErrorKind::Cancelled, "cancelled")),
            next = running.next() => next,
        };
        let Some((dir, level, entries)) = next else { break };
        stats.scanned += 1;
        let entries = match entries {
            Ok(e) => e,
            // The folder itself must be readable; below it, a closed folder is noted and skipped
            Err(e) if level == 1 => return Err(e),
            Err(_) => {
                stats.unreadable_count += 1;
                if stats.unreadable.len() < LIST_MAX {
                    stats.unreadable.push(dir);
                }
                continue;
            }
        };
        if !entries.is_empty() {
            stats.depth = stats.depth.max(level);
        }
        for e in entries {
            if level == 1 {
                stats.direct += 1;
            }
            match e.kind {
                EntryKind::Dir => {
                    stats.dirs += 1;
                    if level == 1 {
                        stats.direct_dirs += 1;
                    }
                    waiting.push((e.locator.clone(), level + 1));
                }
                EntryKind::File => {
                    stats.files += 1;
                    let size = e.size.unwrap_or(0);
                    stats.bytes += size;
                    if stats.largest.as_ref().is_none_or(|l| size > l.size) {
                        stats.largest = Some(Largest { locator: e.locator.clone(), size });
                    }
                }
                EntryKind::Symlink { .. } => {
                    stats.links += 1;
                    if let Ok(target) = p.read_link(&e.locator).await {
                        let parent = e.locator.parent().map(|l| l.as_str().to_owned()).unwrap_or_else(|| "/".into());
                        if !inside(&base, &normalize(&parent, &target)) {
                            stats.links_out_count += 1;
                            if stats.links_out.len() < LIST_MAX {
                                stats.links_out.push(LinkOut { link: e.locator.clone(), target });
                            }
                        }
                    }
                }
                EntryKind::Other => stats.others += 1,
            }
        }
        if told.elapsed() >= EVERY {
            told = Instant::now();
            progress(&stats);
        }
    }
    stats.done = true;
    progress(&stats);
    Ok(stats)
}

async fn list_all(p: &dyn StorageProvider, dir: &Locator) -> Result<Vec<crate::model::FileEntry>> {
    let mut out = Vec::new();
    let mut stream = p.list(dir);
    while let Some(batch) = stream.next().await {
        out.extend(batch?);
    }
    Ok(out)
}

/// `target` seen from the folder `base`, with `.` and `..` worked out on the names alone (a link is
/// judged by where it says it points, not by following further links).
fn normalize(base: &str, target: &str) -> String {
    let joined = if target.starts_with('/') { target.to_owned() } else { format!("{base}/{target}") };
    let mut parts: Vec<&str> = Vec::new();
    for seg in joined.split('/') {
        match seg {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            s => parts.push(s),
        }
    }
    format!("/{}", parts.join("/"))
}

fn inside(base: &str, path: &str) -> bool {
    path == base || base == "/" || path.strip_prefix(base).is_some_and(|rest| rest.starts_with('/'))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::SourceId;
    use crate::provider::local::LocalProvider;
    use std::os::unix::fs::symlink;

    #[test]
    fn paths() {
        assert_eq!(normalize("/a/b", "../c"), "/a/c");
        assert_eq!(normalize("/a/b", "./x/../y"), "/a/b/y");
        assert_eq!(normalize("/a/b", "/etc/hosts"), "/etc/hosts");
        assert!(inside("/a/b", "/a/b/c"));
        assert!(inside("/a/b", "/a/b"));
        assert!(!inside("/a/b", "/a/bc"));
        assert!(!inside("/a/b", "/a"));
    }

    #[tokio::test]
    async fn counts_a_tree() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("Projekt");
        std::fs::create_dir_all(root.join("x/y/z")).unwrap();
        std::fs::create_dir_all(root.join("leer")).unwrap();
        std::fs::write(root.join("oben.txt"), "12345").unwrap();
        std::fs::write(root.join("x/mitte.txt"), "123").unwrap();
        std::fs::write(root.join("x/y/z/tief.bin"), vec![0u8; 1000]).unwrap();
        std::fs::write(tmp.path().join("draussen.txt"), "").unwrap();
        symlink("x/mitte.txt", root.join("innen")).unwrap();
        symlink("../../draussen.txt", root.join("x/raus")).unwrap();
        symlink("/etc", root.join("etc")).unwrap();

        let p = LocalProvider::new(SourceId::new("local:t"), tmp.path());
        let calls = std::sync::Mutex::new(0);
        let at = Locator::new(root.to_string_lossy());
        let s = scan(&p, &at, |_| *calls.lock().unwrap() += 1, CancellationToken::new()).await.unwrap();
        assert!(s.done);
        assert_eq!((s.direct, s.direct_dirs), (5, 2), "oben.txt, x, leer, innen, etc");
        assert_eq!((s.files, s.dirs, s.links, s.others), (3, 4, 3, 0));
        assert_eq!(s.depth, 4, "x/y/z/tief.bin is four levels down");
        assert_eq!(s.bytes, 1008);
        assert_eq!(s.largest.as_ref().map(|l| l.size), Some(1000));
        let mut out: Vec<_> = s.links_out.iter().map(|l| (l.link.name().to_owned(), l.target.clone())).collect();
        out.sort();
        assert_eq!(out, [("etc".to_owned(), "/etc".to_owned()), ("raus".to_owned(), "../../draussen.txt".to_owned())]);
        assert_eq!(s.scanned, 5);
        assert!(*calls.lock().unwrap() >= 1, "the end is always told");

        let empty = scan(&p, &Locator::new(root.join("leer").to_string_lossy()), |_| {}, CancellationToken::new()).await.unwrap();
        assert_eq!((empty.depth, empty.direct), (0, 0));
    }

    #[tokio::test]
    async fn cancel_stops_it() {
        let tmp = tempfile::tempdir().unwrap();
        let p = LocalProvider::new(SourceId::new("local:t"), tmp.path());
        let cancel = CancellationToken::new();
        cancel.cancel();
        let r = scan(&p, &Locator::new(tmp.path().to_string_lossy()), |_| {}, cancel).await;
        assert_eq!(r.unwrap_err().kind, ErrorKind::Cancelled);
    }
}
