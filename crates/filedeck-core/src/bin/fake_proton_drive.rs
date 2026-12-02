//! A stand-in for the `proton-drive` CLI, for FileDeck's tests (tests/proton.rs). It keeps "Proton
//! Drive" in a local folder (`FAKE_PROTON_ROOT` or the folder of the link it is called through, with
//! `my-files/` and `trash/`) and answers like the
//! real CLI as far as docs/proton-cli.md knows it: JSON with `--json`, errors on stderr with exit 1,
//! names as `{ok, value}`, UIDs usable in paths. Like the real one it would ask on a conflict without
//! strategy; here it fails with exit 3 instead, so a test notices.
//! Signed in while `FAKE_PROTON_ROOT/.auth` exists. Special names: `undecryptable*` (name not
//! readable), `*.protondoc` (a Proton Docs document, skipped on download).

use serde_json::{Value, json};
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};

fn fail(code: i32, message: &str) -> ! {
    eprintln!("{message}");
    std::process::exit(code)
}

fn uid_of(path: &Path) -> String {
    format!("U{:x}", std::fs::symlink_metadata(path).map(|m| m.ino()).unwrap_or(0))
}

/// Splits at `/` that are not escaped and unescapes the parts.
fn parts(path: &str) -> Vec<String> {
    let mut out = vec![String::new()];
    let mut chars = path.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\\' if chars.peek() == Some(&'/') => {
                chars.next();
                out.last_mut().unwrap().push('/');
            }
            '/' => out.push(String::new()),
            c => out.last_mut().unwrap().push(c),
        }
    }
    out.into_iter().filter(|p| !p.is_empty()).collect()
}

/// Names on disk: a "/" in a Proton name is stored as "∕" (U+2215).
fn disk(name: &str) -> String {
    name.replace('/', "\u{2215}")
}

fn proton_name(disk_name: &str) -> String {
    disk_name.replace('\u{2215}', "/")
}

fn resolve(root: &Path, path: &str) -> Option<PathBuf> {
    let mut at = root.to_owned();
    for part in parts(path) {
        let by_name = at.join(disk(&part));
        if by_name.symlink_metadata().is_ok() {
            at = by_name;
            continue;
        }
        let found = std::fs::read_dir(&at).ok()?.flatten().map(|e| e.path()).find(|p| uid_of(p) == part)?;
        at = found;
    }
    Some(at)
}

fn must(root: &Path, path: &str) -> PathBuf {
    match resolve(root, path) {
        Some(p) => p,
        None => fail(1, &format!("Node not found: {}", parts(path).last().cloned().unwrap_or_default())),
    }
}

fn iso(t: std::time::SystemTime) -> String {
    chrono::DateTime::<chrono::Utc>::from(t).format("%Y-%m-%dT%H:%M:%S%.3fZ").to_string()
}

fn node(path: &Path, listing: bool) -> Value {
    let meta = std::fs::metadata(path).unwrap();
    let file_name = proton_name(&path.file_name().unwrap().to_string_lossy());
    let name = if file_name.starts_with("undecryptable") {
        json!({ "ok": false, "value": { "error": "Failed to decrypt" } })
    } else {
        json!({ "ok": true, "value": file_name })
    };
    let modified = iso(meta.modified().unwrap());
    let mut n = json!({
        "uid": uid_of(path),
        "parentUid": uid_of(path.parent().unwrap()),
        "name": name,
        "type": if meta.is_dir() { "folder" } else { "file" },
        "creationTime": modified,
        "modificationTime": modified,
    });
    if meta.is_file() {
        let media = if file_name.ends_with(".protondoc") { "application/vnd.proton.doc" } else { "application/octet-stream" };
        n["mediaType"] = json!(media);
        n["totalStorageSize"] = json!(meta.len() + 200);
        // Like the real CLI: the exact size in `info` always, in `list` not for Proton documents
        n["activeRevision"] = if listing && media != "application/octet-stream" {
            json!({ "storageSize": meta.len() + 100 })
        } else {
            json!({ "storageSize": meta.len() + 100, "claimedSize": meta.len(), "claimedModificationTime": modified })
        };
    }
    n
}

fn copy_tree(from: &Path, to: &Path) {
    if from.is_dir() {
        std::fs::create_dir(to).unwrap();
        for e in std::fs::read_dir(from).unwrap().flatten() {
            copy_tree(&e.path(), &to.join(e.file_name()));
        }
    } else {
        std::fs::copy(from, to).unwrap();
    }
}

fn tree_size(p: &Path) -> (u64, u64) {
    if p.is_dir() {
        std::fs::read_dir(p).unwrap().flatten().map(|e| tree_size(&e.path())).fold((0, 1), |a, b| (a.0 + b.0, a.1 + b.1))
    } else {
        (std::fs::metadata(p).map(|m| m.len()).unwrap_or(0), 1)
    }
}

/// "name (1).ext", as the real CLI's "unique suffix".
fn unique(dir: &Path, name: &str) -> PathBuf {
    (1..).map(|n| dir.join(disk(&format!("{name} ({n})")))).find(|p| !p.exists()).unwrap()
}

fn main() {
    // The folder: FAKE_PROTON_ROOT, else the folder of the link this program was started through
    // (tests make one link per test, so parallel tests keep apart)
    let root = std::env::var_os("FAKE_PROTON_ROOT").map(PathBuf::from).unwrap_or_else(|| {
        let called = PathBuf::from(std::env::args_os().next().unwrap_or_default());
        called.parent().map(Path::to_owned).filter(|p| p.join("my-files").is_dir()).unwrap_or_else(|| fail(2, "FAKE_PROTON_ROOT not set"))
    });
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    let mut flag = |names: &[&str], with_value: bool| -> Option<String> {
        let i = args.iter().position(|a| names.contains(&a.as_str()))?;
        args.remove(i);
        if with_value { Some(args.remove(i)) } else { Some(String::new()) }
    };
    let json_out = flag(&["-j", "--json"], false).is_some();
    let files = flag(&["-f", "--file-conflict-strategy"], true);
    let _folders = flag(&["-d", "--folder-conflict-strategy"], true);
    let new_name = flag(&["-n", "--name"], true);
    let _ = flag(&["-t", "--skip-thumbnails"], false);
    let _ = flag(&["-v", "--verbose"], false);
    let group = args.first().cloned().unwrap_or_default();
    let command = args.get(1).cloned().unwrap_or_default();
    let rest: Vec<String> = args.iter().skip(2).cloned().collect();
    let auth = root.join(".auth");

    match (group.as_str(), command.as_str()) {
        ("auth", "login") => {
            println!("Open https://account.proton.me/fake-login to sign in.");
            std::fs::write(&auth, "signed in").unwrap();
            println!("Signed in.");
            return;
        }
        ("auth", "logout") => {
            let _ = std::fs::remove_file(&auth);
            return;
        }
        _ => {}
    }
    if !auth.exists() {
        fail(1, "Error: You are not logged in. Run `proton-drive auth login` first.");
    }
    if let Ok(ms) = std::env::var("FAKE_PROTON_DELAY_MS") {
        std::thread::sleep(std::time::Duration::from_millis(ms.parse().unwrap_or(0)));
    }
    let out = |v: Value| {
        if json_out {
            println!("{v}");
        }
    };
    match (group.as_str(), command.as_str()) {
        ("filesystem", "list") => {
            let path = rest.first().cloned().unwrap_or_else(|| "/".into());
            if path == "/" {
                return out(json!([{ "path": "/my-files" }, { "path": "/trash" }]));
            }
            let dir = must(&root, &path);
            if !dir.is_dir() {
                fail(1, "Error: Node is not a folder");
            }
            let mut entries: Vec<PathBuf> = std::fs::read_dir(&dir).unwrap().flatten().map(|e| e.path()).collect();
            entries.sort();
            out(Value::Array(entries.iter().map(|p| node(p, true)).collect()))
        }
        ("filesystem", "info") => out(node(&must(&root, &rest[0]), false)),
        ("filesystem", "size") => {
            let (size, n) = tree_size(&must(&root, &rest[0]));
            out(json!({ "size": size, "numberOfDescendants": n - 1 }))
        }
        ("filesystem", "create-folder") => {
            let parent = must(&root, &rest[0]);
            let target = parent.join(disk(&rest[1]));
            if target.exists() {
                fail(1, "Error: A node with this name already exists");
            }
            std::fs::create_dir(&target).unwrap();
            out(node(&target, false));
        }
        ("filesystem", "rename") => {
            let at = must(&root, &rest[0]);
            let target = at.with_file_name(disk(&rest[1]));
            if target.exists() {
                fail(1, "Error: A node with this name already exists");
            }
            std::fs::rename(at, target).unwrap();
        }
        ("filesystem", "trash") => {
            for p in &rest {
                let at = must(&root, p);
                // Kept under its name; a second one of the same name under its UID (on disk only)
                let name = at.file_name().unwrap().to_owned();
                let mut target = root.join("trash").join(&name);
                if target.exists() {
                    target = root.join("trash").join(format!("{}~{}", name.to_string_lossy(), uid_of(&at)));
                }
                std::fs::rename(&at, target).unwrap();
            }
        }
        ("filesystem", "delete") => {
            for p in &rest {
                if !p.starts_with("/trash/") {
                    fail(1, "Error: Only trashed nodes can be deleted permanently");
                }
                // Like the real CLI: in the trash a node is found by its name, its UID does not do
                let part = parts(p).pop().unwrap_or_default();
                let at = root.join("trash").join(disk(&part));
                if !at.exists() {
                    fail(1, "Trashed node not found");
                }
                if at.is_dir() { std::fs::remove_dir_all(at) } else { std::fs::remove_file(at) }.unwrap();
            }
        }
        ("filesystem", "copy") => {
            let target = must(&root, rest.last().unwrap());
            for p in &rest[..rest.len() - 1] {
                let at = must(&root, p);
                let name = new_name.clone().map(|n| disk(&n)).unwrap_or_else(|| at.file_name().unwrap().to_string_lossy().into_owned());
                if target.join(&name).exists() {
                    fail(1, "Error: A node with this name already exists");
                }
                copy_tree(&at, &target.join(name));
            }
        }
        ("filesystem", "move") => {
            let target = must(&root, rest.last().unwrap());
            for p in &rest[..rest.len() - 1] {
                let at = must(&root, p);
                std::fs::rename(&at, target.join(at.file_name().unwrap())).unwrap();
            }
        }
        ("filesystem", "upload") => {
            let parent = must(&root, rest.last().unwrap());
            for local in &rest[..rest.len() - 1] {
                let local = Path::new(local);
                let name = local.file_name().unwrap().to_string_lossy().into_owned();
                let mut target = parent.join(disk(&name));
                if target.exists() {
                    match files.as_deref() {
                        None => {
                            fail(3, "A file with this name exists. Replace it? [y/N] (no strategy given: the real CLI would wait here)")
                        }
                        Some("skip") => continue,
                        Some("replace") => {
                            std::fs::rename(&target, root.join("trash").join(uid_of(&target))).unwrap();
                        }
                        Some("rename") => target = unique(&parent, &name),
                        // The old content stays as an earlier version
                        Some("create-new-revision") => {
                            let versions = root.join("versions");
                            std::fs::create_dir_all(&versions).unwrap();
                            std::fs::copy(&target, versions.join(uid_of(&target))).unwrap();
                        }
                        Some(other) => fail(1, &format!("Error: unknown strategy {other}")),
                    }
                }
                let part = parent.join(format!(".upload-{}", std::process::id()));
                std::fs::copy(local, &part).unwrap();
                std::fs::rename(part, target).unwrap();
            }
        }
        ("filesystem", "download") => {
            let into = PathBuf::from(rest.last().unwrap());
            for p in &rest[..rest.len() - 1] {
                let at = must(&root, p);
                let name = proton_name(&at.file_name().unwrap().to_string_lossy());
                if name.ends_with(".protondoc") {
                    eprintln!("Skipping {name}: Proton Docs cannot be downloaded");
                    continue;
                }
                let mut target = into.join(&name);
                if target.exists() {
                    match files.as_deref() {
                        None => fail(3, "A local file with this name exists. Replace it? [y/N]"),
                        Some("skip") => continue,
                        Some("remove") => {}
                        Some("rename") => target = unique(&into, &name),
                        Some(other) => fail(1, &format!("Error: unknown strategy {other}")),
                    }
                }
                std::fs::copy(&at, target).unwrap();
            }
        }
        _ => fail(1, &format!("Unknown command: {group} {command}")),
    }
}
