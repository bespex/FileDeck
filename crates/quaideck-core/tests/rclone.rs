//! The rclone provider against the real rclone program, with a remote that is a local folder (type
//! "alias"): rclone's own API is what is tested, without network and without the user's accounts
//! (AGENTS.md). Without rclone installed these tests only say that they were skipped.

use async_trait::async_trait;
use quaideck_core::ask::{Answer, Asker, Question};
use quaideck_core::open::ProviderSource;
use quaideck_core::provider::StorageProvider;
use quaideck_core::provider::local::LocalProvider;
use quaideck_core::provider::rclone::{RcloneProvider, rcd::Rcd};
use quaideck_core::transfer::{Endpoint, Engine, JobKind, JobRequest, JobState, Route};
use quaideck_core::*;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;
use tokio_util::sync::CancellationToken;

struct Cloud {
    tmp: tempfile::TempDir,
    rcd: Arc<Rcd>,
}

/// Two remotes, "A" and "B", each a folder of its own; one daemon for both, as in the app.
fn cloud() -> Option<Cloud> {
    let Some(bin) = quaideck_core::discovery::rclone::find(Path::new("/nonexistent")) else {
        eprintln!("skipped: rclone is not installed");
        return None;
    };
    let tmp = tempfile::tempdir().unwrap();
    for r in ["a", "b"] {
        std::fs::create_dir(tmp.path().join(r)).unwrap();
    }
    let conf = tmp.path().join("rclone.conf");
    let text = format!(
        "[A]\ntype = alias\nremote = {}\n\n[B]\ntype = alias\nremote = {}\n",
        tmp.path().join("a").display(),
        tmp.path().join("b").display()
    );
    std::fs::write(&conf, text).unwrap();
    let rcd = Arc::new(Rcd::new(bin, conf, &tmp.path().join("run")));
    Some(Cloud { tmp, rcd })
}

impl Cloud {
    fn provider(&self, name: &str) -> RcloneProvider {
        RcloneProvider::new(SourceId::new(format!("rclone:{name}")), name.into(), "alias".into(), self.rcd.clone())
    }
    fn path(&self, remote: &str, rel: &str) -> PathBuf {
        self.tmp.path().join(remote.to_lowercase()).join(rel)
    }
}

#[tokio::test]
async fn rclone_passes_the_contract() {
    let Some(c) = cloud() else { return };
    let p = c.provider("A");
    p.connect().await.expect("connect");
    assert!(matches!(p.status(), SourceStatus::Ready));
    let caps = p.capabilities();
    // What fsinfo says of a local folder: moves on the server, copies not, no trash
    assert!(!caps.server_copy && caps.server_move && !caps.trash, "{caps:?}");
    let scratch = tempfile::tempdir().unwrap();
    quaideck_core::contract::run(&p, &p.root().await.unwrap(), scratch.path()).await;
}

#[tokio::test]
async fn a_remote_that_is_not_there_says_so() {
    let Some(c) = cloud() else { return };
    let p = RcloneProvider::new(SourceId::new("rclone:X"), "X".into(), "drive".into(), c.rcd.clone());
    let e = p.connect().await.unwrap_err();
    assert_ne!(e.kind, ErrorKind::AuthRequired, "{e:?}");
    assert!(matches!(p.status(), SourceStatus::Failed { .. }));
}

#[tokio::test]
async fn the_daemon_comes_back_after_it_went_away() {
    let Some(c) = cloud() else { return };
    let p = c.provider("A");
    p.connect().await.unwrap();
    // Kill every rclone rcd on this socket: the next call starts a new one
    let socket = c.tmp.path().join("run/rclone.sock");
    std::process::Command::new("pkill").arg("-f").arg(format!("rcd --rc-addr unix://{}", socket.display())).status().unwrap();
    tokio::time::sleep(Duration::from_millis(300)).await;
    std::fs::write(c.path("A", "nach-neustart.txt"), "da").unwrap();
    let e = p.stat(&Locator::new("/nach-neustart.txt")).await.expect("stat after restart");
    assert_eq!(e.size, Some(2));
}

struct NoQuestions;
#[async_trait]
impl Asker for NoQuestions {
    async fn ask(&self, _: Question) -> Answer {
        Answer::Cancel
    }
}

struct Map(HashMap<SourceId, Arc<dyn StorageProvider>>);
#[async_trait]
impl ProviderSource for Map {
    async fn provider(&self, id: &SourceId) -> Result<Arc<dyn StorageProvider>> {
        self.0.get(id).cloned().ok_or_else(|| Error::new(ErrorKind::NotFound, id.0.clone()))
    }
}

/// Transfers through the engine: local → A, A → B (two remotes: over this machine), within A (on
/// the server), and back to local.
#[tokio::test]
async fn transfers_between_local_and_rclone_and_within() {
    let Some(c) = cloud() else { return };
    let local = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(local.path().join("Projekt/unten")).unwrap();
    std::fs::write(local.path().join("Projekt/brief.txt"), "Hallo Wolke").unwrap();
    std::fs::write(local.path().join("Projekt/unten/tief.bin"), vec![7u8; 300_000]).unwrap();
    let mut map: HashMap<SourceId, Arc<dyn StorageProvider>> = HashMap::new();
    map.insert(SourceId::new("local:t"), Arc::new(LocalProvider::new(SourceId::new("local:t"), local.path())));
    for name in ["A", "B"] {
        let p = c.provider(name);
        p.connect().await.unwrap();
        map.insert(SourceId::new(format!("rclone:{name}")), Arc::new(p));
    }
    let bridge = local.path().join("bridge");
    let engine = Engine::new(Arc::new(Map(map)), Arc::new(NoQuestions), bridge, tokio::runtime::Handle::current(), |_| {});
    let at = |s: &str, l: &str| Endpoint { source: SourceId::new(s), locator: Locator::new(l) };
    let run = |kind, from: Endpoint, to: Endpoint| {
        let id = engine.submit(JobRequest { kind, items: vec![from], target: to, on_conflict: None });
        let engine = engine.clone();
        async move { tokio::time::timeout(Duration::from_secs(60), engine.wait(id)).await.expect("job ends") }
    };
    let src = local.path().join("Projekt").to_string_lossy().into_owned();

    let info = run(JobKind::Copy, at("local:t", &src), at("rclone:A", "/")).await;
    assert!(matches!(info.state, JobState::Done), "{:?}", info.state);
    assert_eq!(std::fs::read_to_string(c.path("A", "Projekt/brief.txt")).unwrap(), "Hallo Wolke");
    assert_eq!(std::fs::metadata(c.path("A", "Projekt/unten/tief.bin")).unwrap().len(), 300_000);

    let info = run(JobKind::Copy, at("rclone:A", "/Projekt"), at("rclone:B", "/")).await;
    assert!(matches!(info.state, JobState::Done), "{:?}", info.state);
    assert_eq!(info.routes, [Route::Bridge]);
    assert_eq!(std::fs::read_to_string(c.path("B", "Projekt/brief.txt")).unwrap(), "Hallo Wolke");

    c.provider("A").mkdir(&Locator::new("/"), "Ablage").await.unwrap();
    let info = run(JobKind::Move, at("rclone:A", "/Projekt"), at("rclone:A", "/Ablage")).await;
    assert!(matches!(info.state, JobState::Done), "{:?}", info.state);
    assert_eq!(info.routes, [Route::Server]);
    assert!(c.path("A", "Ablage/Projekt/unten/tief.bin").exists() && !c.path("A", "Projekt").exists());

    let back = local.path().join("zurück");
    std::fs::create_dir(&back).unwrap();
    let info = run(JobKind::Copy, at("rclone:B", "/Projekt/brief.txt"), at("local:t", &back.to_string_lossy())).await;
    assert!(matches!(info.state, JobState::Done), "{:?}", info.state);
    assert_eq!(std::fs::read_to_string(back.join("brief.txt")).unwrap(), "Hallo Wolke");
}

#[tokio::test]
async fn a_cancelled_download_leaves_nothing() {
    let Some(c) = cloud() else { return };
    std::fs::write(c.path("A", "gross.bin"), vec![1u8; 30_000_000]).unwrap();
    let p = c.provider("A");
    let to = c.tmp.path().join("ziel.bin");
    let cancel = CancellationToken::new();
    cancel.cancel();
    let r = p.download(&Locator::new("/gross.bin"), &to, no_progress(), cancel).await;
    assert_eq!(r.unwrap_err().kind, ErrorKind::Cancelled);
    assert!(!to.exists());
}
