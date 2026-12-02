//! The contract every provider passes (docs/architektur.md, section 3). Each provider's integration
//! test calls `run` with a folder it may write into; the suite works in a new subfolder and removes it.

use crate::error::{ErrorKind, Result};
use crate::model::*;
use crate::provider::{StorageProvider, is_part_name};
use futures::StreamExt;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use tokio_util::sync::CancellationToken;

async fn names(p: &dyn StorageProvider, dir: &Locator) -> Vec<String> {
    let mut all = Vec::new();
    let mut s = p.list(dir);
    while let Some(batch) = s.next().await {
        all.extend(batch.expect("listing").into_iter().map(|e| e.name));
    }
    all.sort();
    all
}

fn kind_of<T: std::fmt::Debug>(r: Result<T>) -> ErrorKind {
    r.expect_err("expected an error").kind
}

/// Runs every check below `base`. `local` is a scratch folder on this machine for up- and downloads.
pub async fn run(p: &dyn StorageProvider, base: &Locator, local: &std::path::Path) {
    let none = no_progress();
    let go = CancellationToken::new;
    let tag = uuid::Uuid::new_v4().simple().to_string();
    let root = p.mkdir(base, &format!("filedeck-contract-{}", &tag[..8])).await.expect("test folder");
    let dir = root.locator.clone();
    assert_eq!(root.kind, EntryKind::Dir);

    // Empty folder, folder conflicts, invalid names
    assert!(names(p, &dir).await.is_empty(), "a new folder is empty");
    let sub = p.mkdir(&dir, "Unterordner mit Leerzeichen").await.expect("subfolder");
    assert_eq!(kind_of(p.mkdir(&dir, "Unterordner mit Leerzeichen").await), ErrorKind::AlreadyExists);
    assert_eq!(kind_of(p.mkdir(&dir, "a/b").await), ErrorKind::InvalidName);

    // A new empty file; removed again so the checks below see the folder as before
    let empty = p.create_file(&dir, "Neue Datei.txt").await.expect("new file");
    assert_eq!((empty.name.as_str(), empty.kind, empty.size), ("Neue Datei.txt", EntryKind::File, Some(0)));
    assert_eq!(kind_of(p.create_file(&dir, "Neue Datei.txt").await), ErrorKind::AlreadyExists);
    assert_eq!(kind_of(p.create_file(&dir, "Unterordner mit Leerzeichen").await), ErrorKind::AlreadyExists);
    assert_eq!(kind_of(p.create_file(&dir, "a/b").await), ErrorKind::InvalidName);
    p.delete(&empty.locator, DeleteMode::Permanent).await.expect("remove the new file");

    // Upload with umlauts and spaces, then the three conflict rules
    let name = "Grüße und Leerzeichen.txt";
    let src = local.join("upload-1.txt");
    tokio::fs::write(&src, "Hallo vom Kai\n").await.unwrap();
    let up = p.upload(&src, &dir, name, Conflict::Fail, none.clone(), go()).await.expect("upload");
    assert_eq!(up.name, name);
    assert_eq!(up.size, Some(14));
    assert_eq!(up.kind, EntryKind::File);
    assert!(up.modified.is_some());
    assert_eq!(p.stat(&up.locator).await.expect("stat").size, Some(14));
    assert_eq!(kind_of(p.upload(&src, &dir, name, Conflict::Fail, none.clone(), go()).await), ErrorKind::AlreadyExists);
    let both = p.upload(&src, &dir, name, Conflict::Rename, none.clone(), go()).await.expect("keep both");
    assert_eq!(both.name, "Grüße und Leerzeichen (2).txt");
    let longer = local.join("upload-2.txt");
    tokio::fs::write(&longer, "Hallo vom Kai, länger\n").await.unwrap();
    let over = p.upload(&longer, &dir, name, Conflict::Overwrite, none.clone(), go()).await.expect("overwrite");
    assert_eq!(over.size, Some("Hallo vom Kai, länger\n".len() as u64));

    // Download, with progress up to the total
    let seen = Arc::new(AtomicU64::new(0));
    let seen2 = seen.clone();
    let progress: Progress = Arc::new(move |done, total| {
        assert!(total.is_none_or(|t| done <= t));
        seen2.store(done, Ordering::SeqCst);
    });
    let back = local.join("download.txt");
    p.download(&over.locator, &back, progress, go()).await.expect("download");
    assert_eq!(tokio::fs::read_to_string(&back).await.unwrap(), "Hallo vom Kai, länger\n");
    assert_eq!(seen.load(Ordering::SeqCst), 23);
    assert_eq!(kind_of(p.download(&dir.join("fehlt.txt"), &local.join("x"), none.clone(), go()).await), ErrorKind::NotFound);

    // Rename: the old name is gone, a taken name is refused
    p.rename(&both.locator, "umbenannt.txt").await.expect("rename");
    assert_eq!(kind_of(p.stat(&both.locator).await), ErrorKind::NotFound);
    assert_eq!(kind_of(p.rename(&dir.join("umbenannt.txt"), name).await), ErrorKind::AlreadyExists);
    assert_eq!(names(p, &dir).await, vec![name.to_owned(), "Unterordner mit Leerzeichen".into(), "umbenannt.txt".into()]);

    // A cancelled upload leaves nothing behind, neither the target nor a part file
    let big = local.join("big.bin");
    tokio::fs::write(&big, vec![7u8; 8 * 1024 * 1024]).await.unwrap();
    let cancel = CancellationToken::new();
    let stop = cancel.clone();
    // At the first sign of the transfer: a source may report nothing between start and end (Proton)
    let stop_soon: Progress = Arc::new(move |_, _| stop.cancel());
    assert_eq!(kind_of(p.upload(&big, &sub.locator, "gross.bin", Conflict::Fail, stop_soon, cancel).await), ErrorKind::Cancelled);
    let mut raw = Vec::new();
    let mut s = p.list(&sub.locator);
    while let Some(batch) = s.next().await {
        raw.extend(batch.unwrap());
    }
    drop(s);
    assert!(raw.is_empty(), "left behind: {:?}", raw.iter().map(|e| &e.name).collect::<Vec<_>>());
    assert!(!raw.iter().any(|e| is_part_name(&e.name)));

    // Copy and move on the server, where the source can
    let caps = p.capabilities();
    if caps.server_copy {
        p.server_copy(&dir.join("umbenannt.txt"), &sub.locator, "kopie.txt").await.expect("server copy");
        assert_eq!(p.stat(&sub.locator.join("kopie.txt")).await.unwrap().size, Some(14));
        p.server_copy(&sub.locator, &dir, "Ordnerkopie").await.expect("folder copy");
        assert_eq!(names(p, &dir.join("Ordnerkopie")).await, vec!["kopie.txt".to_owned()]);
        assert_eq!(kind_of(p.server_copy(&sub.locator, &dir, "Ordnerkopie").await), ErrorKind::AlreadyExists);
    }
    if caps.server_move {
        p.server_move(&dir.join("umbenannt.txt"), &sub.locator).await.expect("server move");
        assert_eq!(kind_of(p.stat(&dir.join("umbenannt.txt")).await), ErrorKind::NotFound);
        assert!(p.stat(&sub.locator.join("umbenannt.txt")).await.is_ok());
    }
    if caps.checksum {
        // sha256("Hallo vom Kai\n")
        let sum = p
            .checksum(&up.locator.parent().unwrap().join(if caps.server_move {
                "Unterordner mit Leerzeichen/umbenannt.txt"
            } else {
                "umbenannt.txt"
            }))
            .await
            .expect("checksum");
        assert_eq!(sum.len(), 64);
        let local_sum = {
            use sha2::{Digest, Sha256};
            data_encoding::HEXLOWER.encode(&Sha256::digest(b"Hallo vom Kai\n"))
        };
        assert_eq!(sum, local_sum);
    }
    if caps.dir_size {
        let size = p.dir_size(&dir).await.expect("folder size");
        assert!(size >= 14 + 23, "folder size {size}");
    }

    // Deleting a folder with content, for good
    p.delete(&dir, DeleteMode::Permanent).await.expect("delete");
    assert_eq!(kind_of(p.stat(&dir).await), ErrorKind::NotFound);
}
