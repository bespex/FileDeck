//! WRITES to your Proton Drive: the whole provider once through, by hand, until the interface (M6)
//! can do it. Makes `/my-files/quaideck-test-<id>`, uploads, renames, copies, moves, downloads and
//! checks, then puts the folder into the trash and deletes it for good from there. Every step prints
//! what it did. Start it with: cargo run -p quaideck-core --example proton_roundtrip -- --yes
//! Without `--yes` it only checks the sign-in.

use futures::StreamExt;
use quaideck_core::provider::StorageProvider;
use quaideck_core::provider::proton::{ProtonProvider, cli};
use quaideck_core::{Conflict, DeleteMode, Locator, SourceId};
use std::sync::Arc;
use tokio_util::sync::CancellationToken;

fn step<T, E: std::fmt::Debug>(what: &str, r: Result<T, E>) -> T {
    match r {
        Ok(v) => {
            println!("ok    {what}");
            v
        }
        Err(e) => {
            println!("FAIL  {what}: {e:?}");
            std::process::exit(1)
        }
    }
}

#[tokio::main]
async fn main() {
    let home = std::path::PathBuf::from(std::env::var_os("HOME").unwrap());
    let path = cli::find(None, &home).expect("no proton-drive CLI found");
    let p = ProtonProvider::new(SourceId::new("proton:default"), path);
    if let Err(e) = p.connect().await {
        println!("not ready: {:?} – {:?}\nSign in with: proton-drive auth login", e.kind, e.hint.map(|h| h.key));
        return;
    }
    println!("ok    signed in");
    if std::env::args().nth(1).as_deref() != Some("--yes") {
        println!("Nothing written. Run with --yes for the whole round trip.");
        return;
    }
    let go = CancellationToken::new;
    let progress = Arc::new(|done: u64, total: Option<u64>| print!("\r      {done} / {total:?}   "));
    let root = Locator::new("/my-files");
    let tag = &uuid::Uuid::new_v4().simple().to_string()[..8];
    let dir = step("folder", p.mkdir(&root, &format!("quaideck-test-{tag}")).await).locator;
    let sub = step("subfolder", p.mkdir(&dir, "Unterordner").await).locator;

    let local = std::env::temp_dir().join(format!("quaideck-proton-{tag}"));
    std::fs::create_dir_all(&local).unwrap();
    let small = local.join("klein.txt");
    std::fs::write(&small, "Hallo vom Kai\n").unwrap();
    let big = local.join("gross.bin");
    std::fs::write(&big, vec![42u8; 5 * 1024 * 1024]).unwrap();

    let up = step("upload as “Grüße.txt”", p.upload(&small, &dir, "Grüße.txt", Conflict::Fail, progress.clone(), go()).await);
    println!("      size {:?} (estimated {})", up.size, up.flags.size_estimated);
    step(
        "refused without overwrite",
        match p.upload(&small, &dir, "Grüße.txt", Conflict::Fail, progress.clone(), go()).await {
            Err(e) if e.kind == quaideck_core::ErrorKind::AlreadyExists => Ok(()),
            other => Err(format!("{other:?}")),
        },
    );
    let both = step("keep both", p.upload(&small, &dir, "Grüße.txt", Conflict::Rename, progress.clone(), go()).await);
    println!("      named {}", both.name);
    step("overwrite (old one to trash)", p.upload(&big, &dir, "Grüße.txt", Conflict::Overwrite, progress.clone(), go()).await);
    println!();
    step("rename", p.rename(&both.locator, "umbenannt.txt").await);
    step("copy on the server", p.server_copy(&dir.join("umbenannt.txt"), &sub, "kopie.txt").await);
    step("move on the server", p.server_move(&dir.join("umbenannt.txt"), &sub).await);
    let names: Vec<String> = p.list(&sub).collect::<Vec<_>>().await.into_iter().flat_map(|b| b.unwrap()).map(|e| e.name).collect();
    println!("      subfolder holds {names:?}");
    let back = local.join("zurueck.bin");
    step("download 5 MB", p.download(&dir.join("Grüße.txt"), &back, progress.clone(), go()).await);
    println!();
    step("content equal", if std::fs::read(&back).unwrap() == std::fs::read(&big).unwrap() { Ok(()) } else { Err("differs") });
    println!("      folder size {:?}", p.dir_size(&dir).await);
    step("trash a file", p.delete(&sub.join("kopie.txt"), DeleteMode::Trash).await);
    step("delete the test folder for good (trash, then delete)", p.delete(&dir, DeleteMode::Permanent).await);
    step(
        "gone",
        match p.stat(&dir).await {
            Err(e) if e.kind == quaideck_core::ErrorKind::NotFound => Ok(()),
            other => Err(format!("{other:?}")),
        },
    );
    let _ = std::fs::remove_dir_all(&local);
    println!("Done. In the Proton trash: the overwritten “Grüße.txt” and “kopie.txt”.");
}
