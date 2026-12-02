//! The transfer engine (M5) between local folders, the stand-in Proton CLI and a deliberately slow
//! source. SFTP routes are in tests/sftp.rs (Docker).

use async_trait::async_trait;
use futures::stream::BoxStream;
use quaideck_core::ask::{Answer, Asker, Question, Resolution};
use quaideck_core::open::ProviderSource;
use quaideck_core::provider::local::LocalProvider;
use quaideck_core::provider::proton::ProtonProvider;
use quaideck_core::provider::{Capabilities, StorageProvider};
use quaideck_core::transfer::{Endpoint, Engine, Event, JobKind, JobRequest, JobState, Route};
use quaideck_core::*;
use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::sync::watch;
use tokio_util::sync::CancellationToken;

struct Map(HashMap<SourceId, Arc<dyn StorageProvider>>);

#[async_trait]
impl ProviderSource for Map {
    async fn provider(&self, id: &SourceId) -> Result<Arc<dyn StorageProvider>> {
        self.0.get(id).cloned().ok_or_else(|| Error::new(ErrorKind::NotFound, id.0.clone()))
    }
}

/// Answers conflicts from a list and notes every question.
#[derive(Default)]
struct Answers {
    queue: Mutex<VecDeque<Answer>>,
    asked: Mutex<Vec<String>>,
}

#[async_trait]
impl Asker for Answers {
    async fn ask(&self, q: Question) -> Answer {
        if let Question::Conflict { name, .. } = q {
            self.asked.lock().unwrap().push(name);
        }
        self.queue.lock().unwrap().pop_front().unwrap_or(Answer::Cancel)
    }
}

fn resolve(resolution: Resolution, for_all: bool) -> Answer {
    Answer::Resolve { resolution, for_all }
}

/// A local folder that behaves like a slow remote source: no local paths, no server operations; a
/// download takes `delay`; files called "kaputt*" fail.
struct Slow {
    inner: LocalProvider,
    delay: Duration,
}

#[async_trait]
impl StorageProvider for Slow {
    fn id(&self) -> &SourceId {
        self.inner.id()
    }
    fn capabilities(&self) -> Capabilities {
        Capabilities::default()
    }
    fn status(&self) -> SourceStatus {
        self.inner.status()
    }
    fn watch_status(&self) -> watch::Receiver<SourceStatus> {
        self.inner.watch_status()
    }
    async fn connect(&self) -> Result<()> {
        Ok(())
    }
    async fn disconnect(&self) {}
    async fn root(&self) -> Result<Locator> {
        self.inner.root().await
    }
    fn list(&self, dir: &Locator) -> BoxStream<'_, Result<Vec<FileEntry>>> {
        self.inner.list(dir)
    }
    async fn stat(&self, at: &Locator) -> Result<FileEntry> {
        self.inner.stat(at).await
    }
    async fn mkdir(&self, parent: &Locator, name: &str) -> Result<FileEntry> {
        self.inner.mkdir(parent, name).await
    }
    async fn rename(&self, at: &Locator, new_name: &str) -> Result<()> {
        self.inner.rename(at, new_name).await
    }
    async fn delete(&self, at: &Locator, mode: DeleteMode) -> Result<()> {
        self.inner.delete(at, DeleteMode::Permanent.max(mode)).await
    }
    async fn download(&self, at: &Locator, to: &Path, progress: Progress, cancel: CancellationToken) -> Result<()> {
        if at.name().starts_with("kaputt") {
            return Err(Error::new(ErrorKind::Io, "broken on purpose"));
        }
        progress(0, None);
        tokio::select! {
            _ = cancel.cancelled() => return Err(Error::cancelled()),
            _ = tokio::time::sleep(self.delay) => {}
        }
        self.inner.download(at, to, progress, cancel).await
    }
    async fn upload(
        &self,
        from: &Path,
        parent: &Locator,
        name: &str,
        c: Conflict,
        progress: Progress,
        cancel: CancellationToken,
    ) -> Result<FileEntry> {
        self.inner.upload(from, parent, name, c, progress, cancel).await
    }
}

trait MaxMode {
    fn max(self, other: Self) -> Self;
}
impl MaxMode for DeleteMode {
    // Never the user's trash from a test
    fn max(self, _: Self) -> Self {
        DeleteMode::Permanent
    }
}

struct World {
    _dirs: Vec<tempfile::TempDir>,
    roots: HashMap<&'static str, PathBuf>,
    engine: Engine,
    answers: Arc<Answers>,
    events: Arc<Mutex<Vec<Event>>>,
    bridge: PathBuf,
}

fn proton(root: &Path) -> ProtonProvider {
    std::fs::create_dir_all(root.join("my-files")).unwrap();
    std::fs::create_dir_all(root.join("trash")).unwrap();
    std::fs::write(root.join(".auth"), "").unwrap();
    let link = root.join("proton-drive");
    let _ = std::os::unix::fs::symlink(env!("CARGO_BIN_EXE_fake-proton-drive"), &link);
    ProtonProvider::new(SourceId::new(format!("proton:{}", root.display())), link)
}

/// Sources: "a" and "b" local, "p" and "q" Proton (stand-in), "s" slow.
fn world(delay: Duration) -> World {
    let dirs: Vec<tempfile::TempDir> = (0..6).map(|_| tempfile::tempdir().unwrap()).collect();
    let names = ["a", "b", "p", "q", "s"];
    let mut roots = HashMap::new();
    let mut map: HashMap<SourceId, Arc<dyn StorageProvider>> = HashMap::new();
    for (name, dir) in names.iter().zip(&dirs) {
        let id = SourceId::new(*name);
        let p: Arc<dyn StorageProvider> = match *name {
            "p" | "q" => {
                let pr = proton(dir.path());
                Arc::new(ProtonWithId(pr, id.clone()))
            }
            "s" => Arc::new(Slow { inner: LocalProvider::new(id.clone(), dir.path()), delay }),
            _ => Arc::new(LocalProvider::new(id.clone(), dir.path())),
        };
        roots.insert(*name, dir.path().to_owned());
        map.insert(id, p);
    }
    let bridge = dirs[5].path().join("bridge");
    let answers = Arc::new(Answers::default());
    let events = Arc::new(Mutex::new(Vec::new()));
    let sink = events.clone();
    let engine = Engine::new(Arc::new(Map(map)), answers.clone(), bridge.clone(), tokio::runtime::Handle::current(), move |e| {
        sink.lock().unwrap().push(e)
    });
    World { _dirs: dirs, roots, engine, answers, events, bridge }
}

/// The Proton stand-in under a short source id.
struct ProtonWithId(ProtonProvider, SourceId);

#[async_trait]
impl StorageProvider for ProtonWithId {
    fn id(&self) -> &SourceId {
        &self.1
    }
    fn capabilities(&self) -> Capabilities {
        self.0.capabilities()
    }
    fn status(&self) -> SourceStatus {
        self.0.status()
    }
    fn watch_status(&self) -> watch::Receiver<SourceStatus> {
        self.0.watch_status()
    }
    async fn connect(&self) -> Result<()> {
        self.0.connect().await
    }
    async fn disconnect(&self) {}
    async fn root(&self) -> Result<Locator> {
        self.0.root().await
    }
    fn list(&self, dir: &Locator) -> BoxStream<'_, Result<Vec<FileEntry>>> {
        self.0.list(dir)
    }
    async fn stat(&self, at: &Locator) -> Result<FileEntry> {
        self.0.stat(at).await
    }
    async fn mkdir(&self, parent: &Locator, name: &str) -> Result<FileEntry> {
        self.0.mkdir(parent, name).await
    }
    async fn rename(&self, at: &Locator, new_name: &str) -> Result<()> {
        self.0.rename(at, new_name).await
    }
    async fn delete(&self, at: &Locator, mode: DeleteMode) -> Result<()> {
        self.0.delete(at, mode).await
    }
    async fn download(&self, at: &Locator, to: &Path, p: Progress, c: CancellationToken) -> Result<()> {
        self.0.download(at, to, p, c).await
    }
    async fn upload(&self, from: &Path, parent: &Locator, name: &str, c: Conflict, p: Progress, t: CancellationToken) -> Result<FileEntry> {
        self.0.upload(from, parent, name, c, p, t).await
    }
    async fn server_copy(&self, at: &Locator, parent: &Locator, name: &str) -> Result<()> {
        self.0.server_copy(at, parent, name).await
    }
    async fn server_move(&self, at: &Locator, parent: &Locator) -> Result<()> {
        self.0.server_move(at, parent).await
    }
}

impl World {
    fn path(&self, source: &str, rel: &str) -> PathBuf {
        let base = if matches!(source, "p" | "q") { self.roots[source].join("my-files") } else { self.roots[source].clone() };
        if rel.is_empty() { base } else { base.join(rel) }
    }
    fn put(&self, source: &str, rel: &str, content: &str) {
        let p = self.path(source, rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, content).unwrap();
    }
    fn at(&self, source: &str, rel: &str) -> Endpoint {
        let locator = if matches!(source, "p" | "q") {
            Locator::new(if rel.is_empty() { "/my-files".to_owned() } else { format!("/my-files/{rel}") })
        } else {
            Locator::new(self.path(source, rel).to_string_lossy())
        };
        Endpoint { source: SourceId::new(source), locator }
    }
    async fn run(&self, kind: JobKind, items: &[(&str, &str)], target: (&str, &str)) -> transfer::JobInfo {
        let request = JobRequest {
            kind,
            items: items.iter().map(|(s, r)| self.at(s, r)).collect(),
            target: self.at(target.0, target.1),
            on_conflict: None,
        };
        let id = self.engine.submit(request);
        tokio::time::timeout(Duration::from_secs(30), self.engine.wait(id)).await.expect("job ends")
    }
    fn run_id(&self, kind: JobKind, items: &[(&str, &str)], target: (&str, &str)) -> u64 {
        let items = items.iter().map(|(s, r)| self.at(s, r)).collect();
        self.engine.submit(JobRequest { kind, items, target: self.at(target.0, target.1), on_conflict: None })
    }
    fn read(&self, source: &str, rel: &str) -> String {
        std::fs::read_to_string(self.path(source, rel)).unwrap_or_else(|_| "<missing>".into())
    }
}

fn done(info: &transfer::JobInfo) {
    assert!(matches!(info.state, JobState::Done), "{:?}", info.state);
}

#[tokio::test]
async fn copies_files_and_folders_between_local_sources() {
    let w = world(Duration::ZERO);
    w.put("a", "brief.txt", "Hallo");
    w.put("a", "Projekt/x/tief.txt", "tief");
    w.put("a", "Projekt/oben.txt", "oben");
    std::fs::create_dir_all(w.path("b", "Ziel")).unwrap();
    let info = w.run(JobKind::Copy, &[("a", "brief.txt"), ("a", "Projekt")], ("b", "Ziel")).await;
    done(&info);
    assert_eq!(info.routes, [Route::Direct]);
    assert_eq!((info.files_done, info.files_total, info.bytes_done, info.bytes_total), (3, 3, 13, 13));
    assert_eq!(w.read("b", "Ziel/Projekt/x/tief.txt"), "tief");
    assert_eq!(w.read("a", "brief.txt"), "Hallo", "a copy leaves the source");
    let events = w.events.lock().unwrap();
    assert!(events.iter().any(|e| matches!(e, Event::DirChanged { source, .. } if source.0 == "b")));
}

#[tokio::test]
async fn moves_on_the_server_and_across_sources_with_a_check() {
    let w = world(Duration::ZERO);
    w.put("a", "eins.txt", "1");
    w.put("a", "Ordner/zwei.txt", "22");
    std::fs::create_dir_all(w.path("a", "drin")).unwrap();
    let info = w.run(JobKind::Move, &[("a", "eins.txt")], ("a", "drin")).await;
    done(&info);
    assert_eq!(info.routes, [Route::Server]);
    assert_eq!((w.read("a", "drin/eins.txt"), w.read("a", "eins.txt")), ("1".into(), "<missing>".into()));

    let info = w.run(JobKind::Move, &[("a", "Ordner")], ("b", "")).await;
    done(&info);
    assert_eq!(info.routes, [Route::Direct]);
    assert_eq!(w.read("b", "Ordner/zwei.txt"), "22");
    assert!(!w.path("a", "Ordner").exists(), "the folder went once everything arrived");
}

#[tokio::test]
async fn conflicts_skip_overwrite_keep_both_and_for_all() {
    let w = world(Duration::ZERO);
    for n in ["x.txt", "y.txt", "z.txt"] {
        w.put("a", n, "neu");
        w.put("b", n, "alt");
    }
    w.answers.queue.lock().unwrap().extend([
        resolve(Resolution::Skip, false),
        resolve(Resolution::KeepBoth, false),
        resolve(Resolution::Overwrite, false),
    ]);
    let info = w.run(JobKind::Copy, &[("a", "x.txt"), ("a", "y.txt"), ("a", "z.txt")], ("b", "")).await;
    done(&info);
    assert_eq!(info.skipped.len(), 1);
    assert_eq!(
        (w.read("b", "x.txt"), w.read("b", "y.txt"), w.read("b", "y (2).txt"), w.read("b", "z.txt")),
        ("alt".into(), "alt".into(), "neu".into(), "neu".into())
    );

    // "For all": one question for three conflicts
    w.answers.asked.lock().unwrap().clear();
    w.answers.queue.lock().unwrap().push_back(resolve(Resolution::Overwrite, true));
    for n in ["x.txt", "y.txt", "z.txt"] {
        w.put("a", n, "neuer");
    }
    let info = w.run(JobKind::Copy, &[("a", "x.txt"), ("a", "y.txt"), ("a", "z.txt")], ("b", "")).await;
    done(&info);
    assert_eq!(w.answers.asked.lock().unwrap().len(), 1);
    assert_eq!(w.read("b", "x.txt"), "neuer");

    // Overwriting a folder merges into it
    w.put("a", "Mappe/neu.txt", "n");
    w.put("b", "Mappe/alt.txt", "a");
    w.answers.queue.lock().unwrap().push_back(resolve(Resolution::Overwrite, false));
    done(&w.run(JobKind::Copy, &[("a", "Mappe")], ("b", "")).await);
    assert_eq!((w.read("b", "Mappe/neu.txt"), w.read("b", "Mappe/alt.txt")), ("n".into(), "a".into()));

    // Closing the dialog cancels the job
    let info = w.run(JobKind::Copy, &[("a", "x.txt")], ("b", "")).await;
    assert!(matches!(info.state, JobState::Cancelled));
}

#[tokio::test]
async fn local_and_proton_both_ways_and_proton_to_proton_over_the_bridge() {
    let w = world(Duration::ZERO);
    w.put("a", "Fotos/bild.raw", &"r".repeat(5000));
    let info = w.run(JobKind::Copy, &[("a", "Fotos")], ("p", "")).await;
    done(&info);
    assert_eq!(info.routes, [Route::Direct]);
    assert_eq!(w.read("p", "Fotos/bild.raw").len(), 5000);

    let info = w.run(JobKind::Copy, &[("p", "Fotos")], ("q", "")).await;
    done(&info);
    assert_eq!(info.routes, [Route::Bridge]);
    assert_eq!(info.bytes_done, 5000);
    assert_eq!(w.read("q", "Fotos/bild.raw").len(), 5000);
    assert!(!w.bridge.join(info.id.to_string()).exists(), "the bridge is cleaned up");

    // Within Proton: on the server
    std::fs::create_dir_all(w.path("q", "Archiv")).unwrap();
    let info = w.run(JobKind::Move, &[("q", "Fotos")], ("q", "Archiv")).await;
    done(&info);
    assert_eq!(info.routes, [Route::Server]);

    let info = w.run(JobKind::Copy, &[("q", "Archiv/Fotos/bild.raw")], ("b", "")).await;
    done(&info);
    assert_eq!(w.read("b", "bild.raw").len(), 5000);
    assert!(std::fs::read_dir(w.path("b", "")).unwrap().all(|e| !e.unwrap().file_name().to_string_lossy().contains("quaideck-part")));
}

#[tokio::test]
async fn cancel_in_the_middle_then_retry_does_the_rest() {
    let w = world(Duration::from_millis(400));
    for n in 0..6 {
        w.put("s", &format!("Stapel/{n}.txt"), &format!("datei {n}"));
    }
    let request = JobRequest { kind: JobKind::Copy, items: vec![w.at("s", "Stapel")], target: w.at("p", ""), on_conflict: None };
    let id = w.engine.submit(request);
    tokio::time::sleep(Duration::from_millis(600)).await;
    w.engine.cancel(id);
    let info = w.engine.wait(id).await;
    assert!(matches!(info.state, JobState::Cancelled));
    assert!(info.files_done < 6, "stopped in the middle: {}", info.files_done);
    assert!(!w.bridge.join(id.to_string()).exists(), "bridge cleaned after cancel");
    let partial = info.files_done;

    w.engine.retry(id).unwrap();
    let info = w.engine.wait(id).await;
    done(&info);
    assert_eq!(info.files_done, 6);
    for n in 0..6 {
        assert_eq!(w.read("p", &format!("Stapel/{n}.txt")), format!("datei {n}"));
    }
    let _ = partial;
}

#[tokio::test]
async fn failures_are_listed_and_a_move_keeps_what_did_not_arrive() {
    let w = world(Duration::ZERO);
    w.put("s", "Mix/gut.txt", "gut");
    w.put("s", "Mix/kaputt.txt", "kaputt");
    let info = w.run(JobKind::Move, &[("s", "Mix")], ("a", "")).await;
    assert!(matches!(info.state, JobState::Failed { .. }));
    assert_eq!(info.failed.len(), 1);
    assert_eq!(w.read("a", "Mix/gut.txt"), "gut");
    assert_eq!(w.read("s", "Mix/kaputt.txt"), "kaputt", "the source of the failed file stays");
    assert!(!w.path("s", "Mix/gut.txt").exists(), "the moved one went");
    assert!(w.path("s", "Mix").exists(), "the folder stays while something in it did not arrive");
}

#[tokio::test]
async fn documents_are_skipped_and_nothing_goes_into_itself() {
    let w = world(Duration::ZERO);
    w.put("p", "Notizen.protondoc", "doc");
    w.put("p", "echt.txt", "echt");
    let info = w.run(JobKind::Copy, &[("p", "Notizen.protondoc"), ("p", "echt.txt")], ("a", "")).await;
    done(&info);
    assert_eq!(info.skipped.len(), 1);
    assert_eq!(w.read("a", "echt.txt"), "echt");

    w.put("a", "Kreis/innen/x.txt", "x");
    let info = w.run(JobKind::Copy, &[("a", "Kreis")], ("a", "Kreis/innen")).await;
    assert!(matches!(info.state, JobState::Failed { .. }));
    assert!(info.failed[0].error.hint.as_ref().unwrap().key.contains("into itself"));
}

#[test]
fn free_space_is_known() {
    assert!(transfer::free_space(Path::new("/")).unwrap() > 0);
}

/// Tauri runs synchronous commands on the main thread, outside any Tokio runtime: `submit` and
/// `retry` from there must still start the job (this used to panic and, with panic = "abort",
/// end the app on every copy or move).
#[tokio::test(flavor = "multi_thread")]
async fn submit_and_retry_from_a_thread_without_a_runtime() {
    let w = Arc::new(world(Duration::ZERO));
    w.put("a", "brief.txt", "Hallo");
    let id = {
        let w = w.clone();
        std::thread::spawn(move || {
            assert!(tokio::runtime::Handle::try_current().is_err(), "no runtime on this thread");
            w.engine.submit(JobRequest {
                kind: JobKind::Copy,
                items: vec![w.at("a", "brief.txt")],
                target: w.at("b", ""),
                on_conflict: None,
            })
        })
        .join()
        .expect("submit does not panic")
    };
    let info = tokio::time::timeout(Duration::from_secs(30), w.engine.wait(id)).await.expect("job ends");
    done(&info);
    assert_eq!(w.read("b", "brief.txt"), "Hallo");

    // Retry needs a failed or cancelled job: a source that is gone fails it
    std::fs::remove_file(w.path("a", "brief.txt")).unwrap();
    std::fs::remove_file(w.path("b", "brief.txt")).unwrap();
    let id = w.run_id(JobKind::Copy, &[("a", "brief.txt")], ("b", ""));
    let info = w.engine.wait(id).await;
    assert!(matches!(info.state, JobState::Failed { .. }), "{:?}", info.state);
    w.put("a", "brief.txt", "wieder");
    let w2 = w.clone();
    std::thread::spawn(move || w2.engine.retry(id)).join().expect("retry does not panic").unwrap();
    let info = tokio::time::timeout(Duration::from_secs(30), w.engine.wait(id)).await.expect("job ends");
    done(&info);
    assert_eq!(w.read("b", "brief.txt"), "wieder");
}
