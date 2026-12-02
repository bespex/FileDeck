//! Every rclone remote of this machine, read-only: sign-in, what it can do, the root's counts. Prints
//! only counts, writes nothing. `cargo run -p quaideck-core --example rclone_read`

use futures::StreamExt;
use quaideck_core::discovery::rclone;
use quaideck_core::paths::Paths;
use quaideck_core::provider::StorageProvider;
use quaideck_core::provider::rclone::{RcloneProvider, rcd::Rcd};
use quaideck_core::{EntryKind, SourceId};
use std::sync::Arc;

#[tokio::main]
async fn main() {
    let paths = Paths::from_env();
    let Some(bin) = rclone::find(&paths.home) else { return println!("rclone not found") };
    let remotes = rclone::read(&paths.rclone_config);
    println!("rclone: {} · config: {} · {} remote(s)", bin.display(), paths.rclone_config.display(), remotes.len());
    let rcd = Arc::new(Rcd::new(bin, paths.rclone_config.clone(), &paths.runtime_dir));
    for r in remotes {
        let p = RcloneProvider::new(SourceId::new(format!("rclone:{}", r.name)), r.name.clone(), r.kind.clone(), rcd.clone());
        let t = std::time::Instant::now();
        if let Err(e) = p.connect().await {
            let hint = e.hint.map(|h| format!("{} {:?}", h.key, h.params)).unwrap_or_default();
            println!("{} ({}): {:?} after {:?} · {hint}", r.name, r.kind, e.kind, t.elapsed());
            continue;
        }
        println!("{} ({}): ready in {:?} · {:?}", r.name, r.kind, t.elapsed(), p.capabilities());
        let root = p.root().await.unwrap();
        let entries: Vec<_> = p.list(&root).collect::<Vec<_>>().await.into_iter().flat_map(|b| b.unwrap_or_default()).collect();
        println!(
            "  /: {} entries ({} files, {} folders, {} Google documents)",
            entries.len(),
            entries.iter().filter(|e| e.kind == EntryKind::File).count(),
            entries.iter().filter(|e| e.kind == EntryKind::Dir).count(),
            entries.iter().filter(|e| e.flags.not_transferable).count()
        );
    }
}
