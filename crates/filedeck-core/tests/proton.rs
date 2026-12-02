//! The Proton provider against the stand-in CLI (src/bin/fake_proton_drive.rs). The real account is
//! never touched by automatic tests (AGENTS.md).

use filedeck_core::provider::StorageProvider;
use filedeck_core::provider::proton::ProtonProvider;
use filedeck_core::{Conflict, DeleteMode, ErrorKind, Locator, NeedsUser, SourceId, SourceStatus, no_progress};
use futures::StreamExt;
use std::path::PathBuf;
use tokio_util::sync::CancellationToken;

struct Drive {
    root: tempfile::TempDir,
    provider: ProtonProvider,
}

fn drive(signed_in: bool) -> Drive {
    let root = tempfile::tempdir().unwrap();
    std::fs::create_dir(root.path().join("my-files")).unwrap();
    std::fs::create_dir(root.path().join("trash")).unwrap();
    if signed_in {
        std::fs::write(root.path().join(".auth"), "").unwrap();
    }
    // A link per test: the stand-in takes the link's folder as its drive. A link and no script, as a
    // script written while another test starts a process can fail with "Text file busy"
    let link = root.path().join("proton-drive");
    std::os::unix::fs::symlink(env!("CARGO_BIN_EXE_fake-proton-drive"), &link).unwrap();
    let provider = ProtonProvider::new(SourceId::new("proton:default"), link);
    Drive { root, provider }
}

impl Drive {
    fn put(&self, path: &str, content: &str) -> PathBuf {
        let p = self.root.path().join("my-files").join(path);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(&p, content).unwrap();
        p
    }
}

#[tokio::test]
async fn proton_passes_the_contract() {
    let d = drive(true);
    let scratch = tempfile::tempdir().unwrap();
    let root = d.provider.root().await.unwrap();
    assert_eq!(root.as_str(), "/my-files");
    filedeck_core::contract::run(&d.provider, &root, scratch.path()).await;
    // Deleting for good went through the trash and left it empty
    assert_eq!(
        std::fs::read_dir(d.root.path().join("trash")).unwrap().count(),
        0,
        "Overwrite makes a new version, nothing goes into the trash"
    );
    assert!(std::fs::read_dir(d.root.path().join("versions")).unwrap().count() >= 1, "the old content stays as a version");
}

#[tokio::test]
async fn sign_in_is_checked_and_done_from_the_app() {
    let d = drive(false);
    let e = d.provider.connect().await.unwrap_err();
    assert_eq!(e.kind, ErrorKind::AuthRequired);
    assert!(matches!(d.provider.status(), SourceStatus::NeedsUser { reason: NeedsUser::Login }));
    let mut lines = Vec::new();
    d.provider.cli().login(|l| lines.push(l), &CancellationToken::new()).await.unwrap();
    assert!(lines.iter().any(|l| l.contains("https://")), "{lines:?}");
    d.provider.connect().await.unwrap();
    assert!(matches!(d.provider.status(), SourceStatus::Ready));
}

#[tokio::test]
async fn sizes_names_documents_and_sections() {
    let d = drive(true);
    d.put("bericht.txt", "0123456789");
    d.put("undecryptable-x", "abc");
    d.put("Notizen.protondoc", "doc");
    let files = Locator::new("/my-files");
    let listed: Vec<_> = d.provider.list(&files).collect::<Vec<_>>().await.into_iter().flat_map(|b| b.unwrap()).collect();
    let by = |n: &str| listed.iter().find(|e| e.name == n || e.name.starts_with(n)).unwrap().clone();

    let report = by("bericht.txt");
    assert!(!report.flags.size_estimated && report.size == Some(10), "the list has the exact size of a file");
    let doc_listed = by("Notizen.protondoc");
    assert!(doc_listed.flags.size_estimated && doc_listed.size == Some(103), "a document only the encrypted one");

    let hidden_name = by("U");
    assert!(hidden_name.flags.name_unreadable);
    assert_eq!(d.provider.stat(&hidden_name.locator).await.unwrap().size, Some(3), "reached by its UID");

    let doc = by("Notizen.protondoc");
    assert!(doc.flags.not_transferable);
    let scratch = tempfile::tempdir().unwrap();
    let e = d.provider.download(&doc.locator, &scratch.path().join("x"), no_progress(), CancellationToken::new()).await.unwrap_err();
    assert_eq!(e.kind, ErrorKind::NotTransferable);

    let sections: Vec<_> = d.provider.list(&Locator::new("/")).next().await.unwrap().unwrap();
    assert_eq!(sections.iter().map(|s| s.name.as_str()).collect::<Vec<_>>(), ["my-files", "trash"]);
    assert_eq!(d.provider.dir_size(&files).await.unwrap(), 16);
}

#[tokio::test]
async fn names_with_a_slash_and_trash() {
    let d = drive(true);
    // Made in another Proton client: FileDeck itself allows no "/" in new names
    d.put("a\u{2215}b.txt", "x");
    let files = Locator::new("/my-files");
    let listed = d.provider.list(&files).next().await.unwrap().unwrap();
    let it = listed.iter().find(|e| e.name == "a/b.txt").expect("listed with its slash");
    assert_eq!(it.locator.as_str(), "/my-files/a\\/b.txt");
    assert_eq!(d.provider.stat(&it.locator).await.unwrap().size, Some(1));
    d.provider.rename(&it.locator, "c.txt").await.unwrap();
    assert_eq!(d.provider.rename(&Locator::new("/my-files/c.txt"), "x/y").await.unwrap_err().kind, ErrorKind::InvalidName);
    let scratch = tempfile::tempdir().unwrap();
    let src = scratch.path().join("c.txt");
    std::fs::write(&src, "neu").unwrap();
    let both = d.provider.upload(&src, &files, "c.txt", Conflict::Rename, no_progress(), CancellationToken::new()).await.unwrap();
    assert_eq!(both.name, "c (2).txt");
    let moved = Locator::new("/my-files/c.txt");
    d.provider.delete(&moved, DeleteMode::Trash).await.unwrap();
    assert_eq!(d.provider.stat(&moved).await.unwrap_err().kind, ErrorKind::NotFound);
    assert_eq!(std::fs::read_dir(d.root.path().join("trash")).unwrap().count(), 1, "in the trash, not gone");
}

#[tokio::test]
async fn a_cancelled_download_leaves_nothing() {
    let d = drive(true);
    d.put("gross.bin", &"x".repeat(1000));
    let scratch = tempfile::tempdir().unwrap();
    let cancel = CancellationToken::new();
    cancel.cancel();
    let to = scratch.path().join("gross.bin");
    let e = d.provider.download(&Locator::new("/my-files/gross.bin"), &to, no_progress(), cancel).await.unwrap_err();
    assert_eq!(e.kind, ErrorKind::Cancelled);
    assert_eq!(std::fs::read_dir(scratch.path()).unwrap().count(), 0, "no file, no staging folder");
}

#[tokio::test]
async fn deleting_for_good_works_when_the_trash_holds_the_same_name() {
    let d = drive(true);
    // The CLI finds a trashed node by its name: an earlier deletion of the same name must not get in the way
    d.put("dup.txt", "old");
    let at = Locator::new("/my-files/dup.txt");
    d.provider.delete(&at, DeleteMode::Trash).await.unwrap();
    d.put("dup.txt", "new");
    d.provider.delete(&at, DeleteMode::Permanent).await.unwrap();
    assert_eq!(d.provider.stat(&at).await.unwrap_err().kind, ErrorKind::NotFound);
    assert_eq!(std::fs::read_dir(d.root.path().join("trash")).unwrap().count(), 1, "only the earlier one stays in the trash");
}
