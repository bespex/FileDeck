//! Proton Drive read-only through the real CLI: sign-in, the root, one file's sizes. Prints only
//! counts and sizes, writes nothing. `cargo run -p filedeck-core --example proton_read`

use filedeck_core::provider::StorageProvider;
use filedeck_core::provider::proton::{ProtonProvider, cli};
use filedeck_core::{EntryKind, Locator, SourceId};
use futures::StreamExt;

#[tokio::main]
async fn main() {
    let home = std::path::PathBuf::from(std::env::var_os("HOME").unwrap());
    let Some(path) = cli::find(None, &home) else { return println!("no proton-drive CLI found") };
    println!("CLI: {}", path.display());
    let p = ProtonProvider::new(SourceId::new("proton:default"), path);
    let t = std::time::Instant::now();
    if let Err(e) = p.connect().await {
        return println!("connect: {:?} {:?}", e.kind, e.hint.map(|h| h.key));
    }
    println!("signed in, checked in {:?}", t.elapsed());
    let root = p.root().await.unwrap();
    let t = std::time::Instant::now();
    let entries: Vec<_> = p.list(&root).collect::<Vec<_>>().await.into_iter().flat_map(|b| b.unwrap()).collect();
    let files: Vec<_> = entries.iter().filter(|e| e.kind == EntryKind::File).collect();
    println!(
        "{}: {} entries ({} files, {} folders, {} unreadable names, {} Proton documents) in {:?}",
        root,
        entries.len(),
        files.len(),
        entries.iter().filter(|e| e.kind == EntryKind::Dir).count(),
        entries.iter().filter(|e| e.flags.name_unreadable).count(),
        entries.iter().filter(|e| e.flags.not_transferable).count(),
        t.elapsed()
    );
    if let Some(f) = files.iter().find(|f| !f.flags.not_transferable) {
        let exact = p.stat(&f.locator).await.unwrap();
        println!(
            "a file: listed {:?} (estimated {}), stat {:?} (estimated {})",
            f.size, f.flags.size_estimated, exact.size, exact.flags.size_estimated
        );
    }
    let sections: Vec<_> = p.list(&Locator::new("/")).next().await.unwrap().unwrap();
    println!("sections: {}", sections.iter().map(|s| s.name.as_str()).collect::<Vec<_>>().join(", "));
}
