//! The transfer engine (M5, docs/architektur.md section 6): copy and move between any two sources as
//! jobs in a queue. A job is planned (conflicts asked per top-level item, folders expanded), then its
//! files run a few at a time on the best route: on the server within one source, directly where this
//! machine is one side, over the bridge between two remote sources (D9). A move deletes the source
//! only after the copy was checked. Progress reaches the interface at most ten times a second.

use crate::ask::{Answer, Asker, Question, Resolution};
use crate::error::{Error, ErrorKind, Result};
use crate::model::*;
use crate::open::ProviderSource;
use crate::provider::{StorageProvider, exists_error, numbered_name, part_name};
use futures::StreamExt;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, Weak};
use std::time::{Duration, Instant};
use tokio::sync::Semaphore;
use tokio_util::sync::CancellationToken;

/// Files of one job at once (each provider limits further: SFTP 4, Proton 2).
const FILES_AT_ONCE: usize = 3;
/// Jobs at once; the queue keeps its order for starting.
const JOBS_AT_ONCE: usize = 2;
const EMIT_EVERY: Duration = Duration::from_millis(100);
/// Kept free on the disk of the bridge beyond what the transfer needs.
const SPACE_MARGIN: u64 = 256 * 1024 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum JobKind {
    Copy,
    Move,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Endpoint {
    pub source: SourceId,
    pub locator: Locator,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct JobRequest {
    pub kind: JobKind,
    pub items: Vec<Endpoint>,
    /// The folder the items go into.
    pub target: Endpoint,
    /// Decided beforehand: no question on a conflict (D16, an opened file written back).
    #[serde(default)]
    pub on_conflict: Option<Resolution>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Route {
    /// Within one source, by the server.
    Server,
    /// This machine is one side.
    Direct,
    /// Between two remote sources, through the bridge folder.
    Bridge,
}

#[derive(Clone, Debug, Serialize)]
#[serde(tag = "state", rename_all = "camelCase")]
pub enum JobState {
    Waiting,
    Running,
    Done,
    Failed { error: Error },
    Cancelled,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Note {
    pub name: String,
    pub error: Error,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct JobInfo {
    pub id: u64,
    pub kind: JobKind,
    /// Names of the items, for the transfer line.
    pub items: Vec<String>,
    pub sources: Vec<SourceId>,
    pub target: Endpoint,
    pub state: JobState,
    pub routes: Vec<Route>,
    pub bytes_done: u64,
    pub bytes_total: u64,
    pub files_done: usize,
    pub files_total: usize,
    /// The file moving right now.
    pub current: Option<String>,
    /// Left out on purpose: skipped in a conflict, Proton documents, links to folders.
    pub skipped: Vec<Note>,
    pub failed: Vec<Note>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum Event {
    Job {
        job: Box<JobInfo>,
    },
    /// Something was written into or removed from `dir`: an open pane reloads.
    DirChanged {
        source: SourceId,
        dir: Locator,
    },
}

struct Slot {
    info: JobInfo,
    request: JobRequest,
    cancel: CancellationToken,
    /// Files done in an earlier run: a retry does only the rest.
    done: HashSet<String>,
    /// The answer for every further conflict ("for all").
    for_all: Option<Resolution>,
    /// Answers per item, so a retry does not ask again.
    decided: HashMap<String, Resolution>,
    last_emit: Instant,
}

struct Inner {
    providers: Arc<dyn ProviderSource>,
    asker: Arc<dyn Asker>,
    bridge: PathBuf,
    jobs: Mutex<BTreeMap<u64, Slot>>,
    next: AtomicU64,
    running: Semaphore,
    emit: Box<dyn Fn(Event) + Send + Sync>,
    /// Jobs start here, not on "the current runtime": the window calls `submit` and `retry` from
    /// threads that have none (Tauri's synchronous commands run on the main thread).
    runtime: tokio::runtime::Handle,
}

#[derive(Clone)]
pub struct Engine {
    inner: Arc<Inner>,
}

/// One top-level item after its conflict was settled.
struct Unit {
    key: String,
    source: Arc<dyn StorageProvider>,
    item: Endpoint,
    entry: FileEntry,
    /// The name at the target (a new one for "keep both").
    name: String,
    overwrite: bool,
    existed: bool,
    route: Route,
}

struct FileTask {
    key: String,
    unit: usize,
    source: Arc<dyn StorageProvider>,
    at: Locator,
    size: Option<u64>,
    dir: Locator,
    name: String,
    conflict: Conflict,
    route: Route,
}

/// Removes the job's bridge folder whatever happens.
struct BridgeGuard(PathBuf);

impl Drop for BridgeGuard {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

pub fn free_space(path: &Path) -> Option<u64> {
    use std::os::unix::ffi::OsStrExt;
    let c = std::ffi::CString::new(path.as_os_str().as_bytes()).ok()?;
    let mut s: libc::statvfs = unsafe { std::mem::zeroed() };
    // SAFETY: a valid C string and a zeroed struct of the right type
    (unsafe { libc::statvfs(c.as_ptr(), &mut s) } == 0).then(|| s.f_bavail as u64 * s.f_frsize as u64)
}

fn hint(error: Error, key: &str, params: &[(&str, &str)]) -> Error {
    if error.hint.is_some() { error } else { error.hint(key, params) }
}

fn summary(failed: usize, total: usize) -> Error {
    let (n, t) = (failed.to_string(), total.to_string());
    Error::new(ErrorKind::Io, format!("{failed} of {total} failed"))
        .hint("{failed} of {total} items failed. Retry repeats only those.", &[("failed", &n), ("total", &t)])
}

impl Engine {
    /// `bridge`: the folder for remote-to-remote transfers (D9); what a crash left there is removed now.
    /// `runtime`: where the jobs run, whichever thread submits them.
    pub fn new(
        providers: Arc<dyn ProviderSource>,
        asker: Arc<dyn Asker>,
        bridge: PathBuf,
        runtime: tokio::runtime::Handle,
        emit: impl Fn(Event) + Send + Sync + 'static,
    ) -> Self {
        let _ = std::fs::remove_dir_all(&bridge);
        Self {
            inner: Arc::new(Inner {
                providers,
                asker,
                bridge,
                jobs: Mutex::new(BTreeMap::new()),
                next: AtomicU64::new(1),
                running: Semaphore::new(JOBS_AT_ONCE),
                emit: Box::new(emit),
                runtime,
            }),
        }
    }

    /// Queues a job; it starts as soon as a place is free.
    pub fn submit(&self, request: JobRequest) -> u64 {
        let id = self.inner.next.fetch_add(1, Ordering::Relaxed);
        let info = JobInfo {
            id,
            kind: request.kind,
            items: request.items.iter().map(|i| i.locator.name().to_owned()).collect(),
            sources: request.items.iter().map(|i| i.source.clone()).collect::<std::collections::BTreeSet<_>>().into_iter().collect(),
            target: request.target.clone(),
            state: JobState::Waiting,
            routes: Vec::new(),
            bytes_done: 0,
            bytes_total: 0,
            files_done: 0,
            files_total: 0,
            current: None,
            skipped: Vec::new(),
            failed: Vec::new(),
        };
        let for_all = request.on_conflict;
        let slot = Slot {
            info: info.clone(),
            request,
            cancel: CancellationToken::new(),
            done: HashSet::new(),
            for_all,
            decided: HashMap::new(),
            last_emit: Instant::now(),
        };
        self.inner.jobs.lock().unwrap_or_else(|p| p.into_inner()).insert(id, slot);
        (self.inner.emit)(Event::Job { job: Box::new(info) });
        self.start(id);
        id
    }

    fn start(&self, id: u64) {
        let inner = Arc::downgrade(&self.inner);
        self.inner.runtime.spawn(run(inner, id));
    }

    pub fn cancel(&self, id: u64) {
        let token = self.inner.jobs.lock().unwrap_or_else(|p| p.into_inner()).get(&id).map(|s| s.cancel.clone());
        if let Some(t) = token {
            t.cancel();
        }
    }

    /// Runs a failed or cancelled job again; what was done stays done, answers to conflicts stay.
    pub fn retry(&self, id: u64) -> Result<()> {
        {
            let mut jobs = self.inner.jobs.lock().unwrap_or_else(|p| p.into_inner());
            let slot = jobs.get_mut(&id).ok_or_else(|| Error::new(ErrorKind::NotFound, format!("no job {id}")))?;
            if !matches!(slot.info.state, JobState::Failed { .. } | JobState::Cancelled) {
                return Err(Error::new(ErrorKind::Unsupported, "only a failed or cancelled job can be retried"));
            }
            slot.cancel = CancellationToken::new();
            slot.info.state = JobState::Waiting;
            slot.info.failed.clear();
            slot.info.skipped.clear();
            (self.inner.emit)(Event::Job { job: Box::new(slot.info.clone()) });
        }
        self.start(id);
        Ok(())
    }

    pub fn jobs(&self) -> Vec<JobInfo> {
        self.inner.jobs.lock().unwrap_or_else(|p| p.into_inner()).values().map(|s| s.info.clone()).collect()
    }

    pub fn job(&self, id: u64) -> Option<JobInfo> {
        self.inner.jobs.lock().unwrap_or_else(|p| p.into_inner()).get(&id).map(|s| s.info.clone())
    }

    /// Removes finished jobs (done, failed, cancelled) from the list.
    pub fn clear_finished(&self) {
        self.inner
            .jobs
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .retain(|_, s| matches!(s.info.state, JobState::Waiting | JobState::Running));
    }

    /// Waits until the job has ended; for tests and scripts.
    pub async fn wait(&self, id: u64) -> JobInfo {
        loop {
            if let Some(info) = self.job(id)
                && matches!(info.state, JobState::Done | JobState::Failed { .. } | JobState::Cancelled)
            {
                return info;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    }
}

impl Inner {
    /// Changes the job's info; tells the interface on `force` or when the last word is 100 ms old.
    fn update(&self, id: u64, force: bool, f: impl FnOnce(&mut JobInfo)) {
        let mut jobs = self.jobs.lock().unwrap_or_else(|p| p.into_inner());
        let Some(slot) = jobs.get_mut(&id) else { return };
        f(&mut slot.info);
        if force || slot.last_emit.elapsed() >= EMIT_EVERY {
            slot.last_emit = Instant::now();
            (self.emit)(Event::Job { job: Box::new(slot.info.clone()) });
        }
    }

    fn changed(&self, source: &SourceId, dir: &Locator) {
        (self.emit)(Event::DirChanged { source: source.clone(), dir: dir.clone() });
    }

    fn slot<T>(&self, id: u64, f: impl FnOnce(&mut Slot) -> T) -> Option<T> {
        self.jobs.lock().unwrap_or_else(|p| p.into_inner()).get_mut(&id).map(f)
    }

    async fn decide(&self, id: u64, key: &str, question: Question) -> Result<Resolution> {
        if let Some(r) = self.slot(id, |s| s.for_all.or_else(|| s.decided.get(key).copied())).flatten() {
            return Ok(r);
        }
        let (resolution, for_all) = match self.asker.ask(question).await {
            Answer::Resolve { resolution, for_all } => (resolution, for_all),
            Answer::Cancel => return Err(Error::cancelled()),
            _ => (Resolution::Skip, false),
        };
        self.slot(id, |s| {
            s.decided.insert(key.to_owned(), resolution);
            if for_all {
                s.for_all = Some(resolution);
            }
        });
        Ok(resolution)
    }
}

async fn run(inner: Weak<Inner>, id: u64) {
    let Some(engine) = inner.upgrade() else { return };
    let Ok(_place) = engine.running.acquire().await else { return };
    let Some(cancel) = engine.slot(id, |s| s.cancel.clone()) else { return };
    engine.update(id, true, |i| i.state = JobState::Running);
    let bridge = engine.bridge.join(id.to_string());
    let guard = BridgeGuard(bridge.clone());
    let result = tokio::select! {
        r = execute(&engine, id, &cancel, &bridge) => r,
        _ = cancel.cancelled() => Err(Error::cancelled()),
    };
    drop(guard);
    engine.update(id, true, |i| {
        i.current = None;
        i.state = match result {
            Err(e) if e.is(ErrorKind::Cancelled) => JobState::Cancelled,
            Err(error) => JobState::Failed { error },
            Ok(()) if i.failed.is_empty() => JobState::Done,
            Ok(()) => JobState::Failed { error: summary(i.failed.len(), i.files_total.max(i.failed.len())) },
        };
    });
}

fn route_for(same: bool, kind: JobKind, from: &dyn StorageProvider, to: &dyn StorageProvider) -> Route {
    let (f, t) = (from.capabilities(), to.capabilities());
    if same && (if kind == JobKind::Copy { f.server_copy } else { f.server_move }) {
        Route::Server
    } else if f.local_paths || t.local_paths {
        Route::Direct
    } else {
        Route::Bridge
    }
}

async fn free_name(to: &dyn StorageProvider, dir: &Locator, name: &str) -> Result<String> {
    for n in 2..1000 {
        let candidate = numbered_name(name, n);
        match to.stat(&dir.join(&candidate)).await {
            Err(e) if e.is(ErrorKind::NotFound) => return Ok(candidate),
            Err(e) => return Err(e),
            Ok(_) => {}
        }
    }
    Err(exists_error(name))
}

async fn execute(inner: &Arc<Inner>, id: u64, cancel: &CancellationToken, bridge: &Path) -> Result<()> {
    let (request, done) = inner.slot(id, |s| (s.request.clone(), s.done.clone())).ok_or_else(Error::cancelled)?;
    // Every run counts from the start; what an earlier run did is counted as done below
    inner.update(id, true, |i| {
        i.bytes_done = 0;
        i.bytes_total = 0;
        i.files_done = 0;
        i.files_total = 0;
    });
    let target = inner.providers.provider(&request.target.source).await?;
    let target_dir = request.target.locator.clone();

    // 1. Plan: every item, its conflict and its route
    let mut units: Vec<Unit> = Vec::new();
    let total_items = request.items.len();
    for (index, item) in request.items.iter().enumerate() {
        let key = format!("{}|{}", item.source, item.locator);
        let name = item.locator.name().to_owned();
        let fail = |error: Error| inner.update(id, true, |i| i.failed.push(Note { name: name.clone(), error }));
        let source = match inner.providers.provider(&item.source).await {
            Ok(p) => p,
            Err(e) => {
                fail(e);
                continue;
            }
        };
        let entry = match source.stat(&item.locator).await {
            Ok(e) => e,
            Err(e) => {
                fail(e);
                continue;
            }
        };
        let same = item.source == request.target.source;
        if same
            && (target_dir == item.locator || target_dir.as_str().starts_with(&format!("{}/", item.locator.as_str().trim_end_matches('/'))))
        {
            fail(Error::new(ErrorKind::InvalidName, "into itself").hint("A folder cannot be copied or moved into itself.", &[]));
            continue;
        }
        if same && request.kind == JobKind::Move && item.locator.parent().as_ref() == Some(&target_dir) {
            continue; // already there
        }
        if entry.flags.not_transferable {
            let error = Error::new(ErrorKind::NotTransferable, format!("{} cannot be transferred", entry.name))
                .hint("“{name}” is a Proton Docs document. It can only be opened in Proton Drive itself.", &[("name", &entry.name)]);
            inner.update(id, true, |i| i.skipped.push(Note { name: entry.name.clone(), error }));
            continue;
        }
        let existing = match target.stat(&target_dir.join(&entry.name)).await {
            Ok(e) => Some(e),
            Err(e) if e.is(ErrorKind::NotFound) => None,
            Err(e) => return Err(e),
        };
        let resolution = match &existing {
            None => None,
            Some(old) => {
                let question = Question::Conflict {
                    job: id,
                    name: entry.name.clone(),
                    target_source: request.target.source.clone(),
                    target_dir: target_dir.0.clone(),
                    is_dir: entry.kind.is_dir_like(),
                    new_size: entry.size,
                    new_modified: entry.modified,
                    old_size: old.size,
                    old_modified: old.modified,
                    more: total_items - index - 1,
                };
                Some(inner.decide(id, &key, question).await?)
            }
        };
        if resolution == Some(Resolution::Skip) {
            let error = exists_error(&entry.name).hint("“{name}” was skipped: it already exists at the target.", &[("name", &entry.name)]);
            inner.update(id, true, |i| i.skipped.push(Note { name: entry.name.clone(), error }));
            continue;
        }
        let new_name = if resolution == Some(Resolution::KeepBoth) {
            free_name(&*target, &target_dir, &entry.name).await?
        } else {
            entry.name.clone()
        };
        let route = route_for(same, request.kind, &*source, &*target);
        units.push(Unit {
            key,
            source,
            item: item.clone(),
            overwrite: resolution == Some(Resolution::Overwrite),
            existed: existing.is_some(),
            name: new_name,
            entry,
            route,
        });
    }
    let mut routes: Vec<Route> = units.iter().map(|u| u.route).collect();
    routes.dedup();
    inner.update(id, true, |i| i.routes = routes);

    // 2. Units the server handles; what it cannot do falls back to files
    let mut file_units: Vec<usize> = Vec::new();
    for (index, unit) in units.iter_mut().enumerate() {
        if unit.route != Route::Server {
            file_units.push(index);
            continue;
        }
        if done.contains(&unit.key) {
            inner.update(id, false, |i| {
                i.files_total += 1;
                i.files_done += 1;
            });
            continue;
        }
        inner.update(id, true, |i| {
            i.files_total += 1;
            i.bytes_total += unit.entry.size.unwrap_or(0);
            i.current = Some(unit.entry.name.clone());
        });
        match server_unit(inner, &request, &*target, unit).await {
            Ok(()) => {
                inner.slot(id, |s| s.done.insert(unit.key.clone()));
                inner.update(id, true, |i| {
                    i.files_done += 1;
                    i.bytes_done += unit.entry.size.unwrap_or(0);
                });
                inner.changed(&request.target.source, &target_dir);
                if request.kind == JobKind::Move
                    && let Some(parent) = unit.item.locator.parent()
                {
                    inner.changed(&unit.item.source, &parent);
                }
            }
            Err(e) if e.is(ErrorKind::Unsupported) => {
                inner.update(id, false, |i| {
                    i.files_total -= 1;
                    i.bytes_total -= unit.entry.size.unwrap_or(0);
                });
                unit.route =
                    if unit.source.capabilities().local_paths || target.capabilities().local_paths { Route::Direct } else { Route::Bridge };
                file_units.push(index);
            }
            Err(e) => inner.update(id, true, |i| i.failed.push(Note { name: unit.entry.name.clone(), error: e })),
        }
    }

    // 3. Expand folders into files; folders are made at the target now
    let mut tasks: Vec<FileTask> = Vec::new();
    for &index in &file_units {
        let unit = &units[index];
        if let Err(e) = expand(inner, id, &request, &*target, unit, index, &mut tasks).await {
            if e.is(ErrorKind::Cancelled) {
                return Err(e);
            }
            inner.update(id, true, |i| i.failed.push(Note { name: unit.entry.name.clone(), error: e }));
        }
    }
    let bytes: u64 = tasks.iter().map(|t| t.size.unwrap_or(0)).sum();
    inner.update(id, true, |i| {
        i.files_total += tasks.len();
        i.bytes_total += bytes;
    });

    // 4. Room for the bridge: the biggest files that may be on their way at once
    if tasks.iter().any(|t| t.route == Route::Bridge) {
        let mut sizes: Vec<u64> = tasks.iter().filter(|t| t.route == Route::Bridge).map(|t| t.size.unwrap_or(0)).collect();
        sizes.sort_unstable_by(|a, b| b.cmp(a));
        let need: u64 = sizes.iter().take(FILES_AT_ONCE).sum();
        std::fs::create_dir_all(bridge)?;
        if let Some(free) = free_space(bridge)
            && free < need + SPACE_MARGIN
        {
            let (need_s, free_s) = (format!("{} MB", need / 1_000_000 + 1), format!("{} MB", free / 1_000_000));
            return Err(Error::new(ErrorKind::NoSpace, format!("bridge needs {need_s}, {free_s} free")).hint(
                "Not enough free space for the transfer between the two sources: {need} needed in {path}, {free} free.",
                &[("need", &need_s), ("path", &bridge.display().to_string()), ("free", &free_s)],
            ));
        }
    }

    // 5. The files, a few at a time
    let failed_units: Arc<Mutex<HashSet<usize>>> = Arc::default();
    let results = futures::stream::iter(tasks.into_iter().enumerate())
        .map(|(n, task)| {
            let failed_units = failed_units.clone();
            let target = target.clone();
            let request = &request;
            let done = &done;
            async move {
                if done.contains(&task.key) {
                    inner.update(id, false, |i| {
                        i.files_done += 1;
                        i.bytes_done += task.size.unwrap_or(0);
                    });
                    return Ok(());
                }
                inner.update(id, true, |i| i.current = Some(task.name.clone()));
                let r = file(inner, id, request, &*target, &task, &bridge.join(n.to_string()), cancel).await;
                match r {
                    Ok(()) => {
                        inner.slot(id, |s| s.done.insert(task.key.clone()));
                        inner.update(id, false, |i| i.files_done += 1);
                        Ok(())
                    }
                    Err(e) if e.is(ErrorKind::Cancelled) => Err(e),
                    Err(e) => {
                        failed_units.lock().unwrap_or_else(|p| p.into_inner()).insert(task.unit);
                        inner.update(id, true, |i| i.failed.push(Note { name: task.name.clone(), error: e }));
                        Ok(())
                    }
                }
            }
        })
        .buffer_unordered(FILES_AT_ONCE)
        .collect::<Vec<_>>()
        .await;
    if let Some(Err(e)) = results.into_iter().find(|r| r.is_err()) {
        return Err(e);
    }

    // 6. A moved folder goes when everything in it arrived
    if request.kind == JobKind::Move {
        let failed = failed_units.lock().unwrap_or_else(|p| p.into_inner()).clone();
        for (index, unit) in units.iter().enumerate() {
            if file_units.contains(&index) && unit.entry.kind.is_dir_like() && !failed.contains(&index) {
                let skipped_inside = inner
                    .slot(id, |s| s.info.skipped.iter().any(|n| n.name.starts_with(&format!("{}/", unit.entry.name))))
                    .unwrap_or(false);
                if skipped_inside {
                    continue;
                }
                unit.source.delete(&unit.item.locator, DeleteMode::Permanent).await?;
                if let Some(parent) = unit.item.locator.parent() {
                    inner.changed(&unit.item.source, &parent);
                }
            }
        }
    }
    Ok(())
}

/// Copy or move of one item by the server itself.
async fn server_unit(inner: &Inner, request: &JobRequest, target: &dyn StorageProvider, unit: &Unit) -> Result<()> {
    let dir = &request.target.locator;
    if unit.overwrite && unit.existed {
        let mode = if target.capabilities().trash { DeleteMode::Trash } else { DeleteMode::Permanent };
        target.delete(&dir.join(&unit.name), mode).await?;
        inner.changed(&request.target.source, dir);
    }
    match request.kind {
        JobKind::Copy => unit.source.server_copy(&unit.item.locator, dir, &unit.name).await,
        JobKind::Move if unit.name == unit.entry.name => unit.source.server_move(&unit.item.locator, dir).await,
        JobKind::Move => {
            unit.source.server_copy(&unit.item.locator, dir, &unit.name).await?;
            unit.source.delete(&unit.item.locator, DeleteMode::Permanent).await
        }
    }
}

/// The files of one item, its folders made at the target on the way.
async fn expand(
    inner: &Inner,
    id: u64,
    request: &JobRequest,
    target: &dyn StorageProvider,
    unit: &Unit,
    index: usize,
    tasks: &mut Vec<FileTask>,
) -> Result<()> {
    let dir = &request.target.locator;
    let file_conflict = if unit.overwrite { Conflict::Overwrite } else { Conflict::Fail };
    if !unit.entry.kind.is_dir_like() {
        tasks.push(FileTask {
            key: unit.key.clone(),
            unit: index,
            source: unit.source.clone(),
            at: unit.item.locator.clone(),
            size: unit.entry.size,
            dir: dir.clone(),
            name: unit.name.clone(),
            conflict: file_conflict,
            route: unit.route,
        });
        return Ok(());
    }
    // Overwriting a folder merges into it; otherwise it is new
    let root = dir.join(&unit.name);
    if !(unit.overwrite && unit.existed) {
        match target.mkdir(dir, &unit.name).await {
            Ok(_) => inner.changed(&request.target.source, dir),
            Err(e) if e.is(ErrorKind::AlreadyExists) && unit.overwrite => {}
            Err(e) => return Err(e),
        }
        // The folder is this job's own now: a retry writes into it without asking
        inner.slot(id, |s| s.decided.insert(unit.key.clone(), Resolution::Overwrite));
    }
    let mut queue = vec![(unit.item.locator.clone(), root, unit.entry.name.clone())];
    while let Some((from, to, shown)) = queue.pop() {
        let mut listing = unit.source.list(&from);
        while let Some(batch) = listing.next().await {
            for entry in batch? {
                let shown_child = format!("{shown}/{}", entry.name);
                let skip = |reason: Error| inner.update(id, true, |i| i.skipped.push(Note { name: shown_child.clone(), error: reason }));
                if entry.flags.not_transferable {
                    skip(Error::new(ErrorKind::NotTransferable, entry.name.clone()).hint(
                        "“{name}” is a Proton Docs document. It can only be opened in Proton Drive itself.",
                        &[("name", &entry.name)],
                    ));
                    continue;
                }
                match entry.kind {
                    EntryKind::Dir => {
                        match target.mkdir(&to, &entry.name).await {
                            Ok(_) => {}
                            Err(e) if e.is(ErrorKind::AlreadyExists) && unit.overwrite => {}
                            Err(e) => return Err(e),
                        }
                        queue.push((entry.locator.clone(), to.join(&entry.name), shown_child));
                    }
                    EntryKind::File | EntryKind::Symlink { target: Some(LinkTarget::File) } => tasks.push(FileTask {
                        key: format!("{}|{}", unit.item.source, entry.locator),
                        unit: index,
                        source: unit.source.clone(),
                        at: entry.locator.clone(),
                        size: entry.size,
                        dir: to.clone(),
                        name: entry.name.clone(),
                        conflict: file_conflict,
                        route: unit.route,
                    }),
                    // Links to folders could loop; other kinds (devices, sockets) are no files
                    _ => skip(
                        Error::new(ErrorKind::Unsupported, entry.name.clone())
                            .hint("“{name}” is a link to a folder or a special file and was left out.", &[("name", &entry.name)]),
                    ),
                }
            }
        }
    }
    Ok(())
}

/// One file on its route; for a move, checked and then deleted at the source.
async fn file(
    inner: &Arc<Inner>,
    id: u64,
    request: &JobRequest,
    target: &dyn StorageProvider,
    task: &FileTask,
    bridge: &Path,
    cancel: &CancellationToken,
) -> Result<()> {
    // Progress of this file, added to the job's
    let last = Arc::new(AtomicU64::new(0));
    let weight = if task.route == Route::Bridge { 2 } else { 1 };
    let half = Arc::new(AtomicU64::new(0));
    let progress_for = |phase: u64| -> Progress {
        let (last, half, inner) = (last.clone(), half.clone(), Arc::downgrade(inner));
        Arc::new(move |done: u64, _total: Option<u64>| {
            // Bridge: download and upload each count half
            let now = if weight == 2 { (phase * half.load(Ordering::Relaxed) + done) / 2 } else { done };
            let before = last.swap(now, Ordering::Relaxed);
            if let Some(inner) = inner.upgrade() {
                inner.update(id, false, |i| i.bytes_done = (i.bytes_done + now).saturating_sub(before));
            }
        })
    };
    let source = &*task.source;
    let at_local = source.capabilities().local_paths;
    let to_local = target.capabilities().local_paths;
    let result = match task.route {
        Route::Direct if at_local => target
            .upload(Path::new(task.at.as_str()), &task.dir, &task.name, task.conflict, progress_for(0), cancel.clone())
            .await
            .map(|_| ()),
        Route::Direct if to_local => {
            let dir = PathBuf::from(task.dir.as_str());
            let final_path = dir.join(&task.name);
            if final_path.symlink_metadata().is_ok() && task.conflict == Conflict::Fail {
                return Err(exists_error(&task.name));
            }
            let part = dir.join(part_name(&task.name));
            let r = source.download(&task.at, &part, progress_for(0), cancel.clone()).await;
            match r {
                Ok(()) => std::fs::rename(&part, &final_path).map_err(Error::from),
                Err(e) => {
                    let _ = std::fs::remove_file(&part);
                    Err(e)
                }
            }
        }
        _ => {
            std::fs::create_dir_all(bridge)?;
            let between = bridge.join(&task.name);
            let down = source.download(&task.at, &between, progress_for(0), cancel.clone()).await;
            let r = match down {
                Ok(()) => {
                    half.store(task.size.unwrap_or_else(|| std::fs::metadata(&between).map(|m| m.len()).unwrap_or(0)), Ordering::Relaxed);
                    target.upload(&between, &task.dir, &task.name, task.conflict, progress_for(1), cancel.clone()).await.map(|_| ())
                }
                Err(e) => Err(e),
            };
            // Only the file in transit is ever in the bridge (D9)
            let _ = std::fs::remove_dir_all(bridge);
            r
        }
    };
    result.map_err(|e| hint(e, "“{name}” could not be transferred.", &[("name", &task.name)]))?;
    // Bytes of this file count fully once it arrived
    let arrived = task.size.unwrap_or(0);
    let counted = last.swap(arrived, Ordering::Relaxed);
    inner.update(id, false, |i| i.bytes_done = (i.bytes_done + arrived).saturating_sub(counted));
    inner.changed(&request.target.source, &task.dir);

    if request.kind == JobKind::Move {
        verify(source, target, task).await?;
        source.delete(&task.at, DeleteMode::Permanent).await?;
        if let Some(parent) = task.at.parent() {
            inner.changed(&task.source.id().clone(), &parent);
        }
    }
    Ok(())
}

/// Before a move deletes the source: the copy has the same size, and the same checksum where both
/// sides can tell (local, SFTP with shell commands allowed; D7).
async fn verify(source: &dyn StorageProvider, target: &dyn StorageProvider, task: &FileTask) -> Result<()> {
    let arrived = target.stat(&task.dir.join(&task.name)).await?;
    let original = source.stat(&task.at).await?;
    let comparable = !arrived.flags.size_estimated && !original.flags.size_estimated;
    if comparable
        && let (Some(a), Some(b)) = (arrived.size, original.size)
        && a != b
    {
        let (a, b) = (a.to_string(), b.to_string());
        return Err(Error::new(ErrorKind::Io, format!("size {a} at the target, {b} at the source")).hint(
            "The copy of “{name}” differs in size ({copy} instead of {original} bytes). The original was kept.",
            &[("name", &task.name), ("copy", &a), ("original", &b)],
        ));
    }
    if source.capabilities().checksum && target.capabilities().checksum {
        let (a, b) = (source.checksum(&task.at).await?, target.checksum(&task.dir.join(&task.name)).await?);
        if a != b {
            return Err(Error::new(ErrorKind::Io, "checksums differ")
                .hint("The copy of “{name}” differs from the original. The original was kept.", &[("name", &task.name)]));
        }
    }
    Ok(())
}
