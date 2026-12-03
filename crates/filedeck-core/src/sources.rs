//! All sources for the source bar (docs/architektur.md, section 4): discovered places and hosts with the
//! user's changes from `sources.toml` and the servers made in FileDeck. The registry reads everything
//! anew when a watched file changes (~/.ssh/config with its includes, user-dirs.dirs, GTK bookmarks,
//! sources.toml) or a drive comes or goes, and tells its subscribers.

use crate::config::{Override, OwnServer, Seen, SourcesFile, Target};
use crate::discovery::local::{self, Place, PlaceKind};
use crate::discovery::reach::{self, Probe, Reach};
use crate::discovery::ssh_config::{self, SshConfig};
use crate::error::{Error, ErrorKind, Result};
use crate::model::SourceId;
use crate::paths::Paths;
use crate::provider::sftp::{SftpOptions, SshTarget, TargetSpec};
use futures::StreamExt;
use notify::Watcher;
use serde::Serialize;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::sync::watch;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Group {
    Local,
    Server,
    Cloud,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum Origin {
    #[serde(rename_all = "camelCase")]
    Place { kind: PlaceKind, path: String },
    /// From ~/.ssh/config; what the block itself says, for display.
    #[serde(rename_all = "camelCase")]
    SshHost { alias: String, hostname: Option<String>, user: Option<String>, port: Option<u16>, file: String, line: usize },
    #[serde(rename_all = "camelCase")]
    OwnServer { hostname: String, user: Option<String>, port: u16, identity_file: Option<String>, proxy_jump: Option<String> },
    /// Was in ~/.ssh/config and is not any more: stays until the user removes it.
    Gone,
    /// Proton Drive through its CLI.
    Cloud { cli: String },
    /// A remote of rclone (M6c): its name in rclone.conf and its type ("drive", "s3" …).
    #[serde(rename_all = "camelCase")]
    Rclone { remote: String, kind: String },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SourceInfo {
    pub id: SourceId,
    pub name: String,
    pub group: Group,
    pub origin: Origin,
    pub hidden: bool,
    /// Hidden by FileDeck itself: a Git service, which offers no SFTP (D17).
    pub auto_hidden: bool,
    /// Not seen by the user yet: the green "new" in the source bar.
    pub new: bool,
    pub start: Option<String>,
    pub shell: bool,
}

struct Inner {
    places: Vec<Place>,
    ssh: SshConfig,
    file: SourcesFile,
    /// The error of a sources.toml that cannot be read; FileDeck then writes nothing to it.
    file_error: Option<Error>,
    seen: Seen,
    /// The proton-drive CLI, if there is one.
    proton: Option<PathBuf>,
    /// The rclone program and the remotes of its configuration (none without the program).
    rclone: Option<PathBuf>,
    remotes: Vec<crate::discovery::rclone::Remote>,
}

pub struct Registry {
    paths: Paths,
    inner: Mutex<Inner>,
    tx: watch::Sender<Vec<SourceInfo>>,
    /// The targets (D48), told apart from the sources: a new target changes no source.
    targets: watch::Sender<Vec<Target>>,
    watcher: Mutex<Option<notify::RecommendedWatcher>>,
}

/// `proton_cli = "…"` in config.toml, which the interface owns (src-tauri/src/settings.rs).
fn configured_cli(paths: &Paths) -> Option<PathBuf> {
    let text = std::fs::read_to_string(paths.config_dir.join("config.toml")).ok()?;
    let table: toml::Table = toml::from_str(&text).ok()?;
    let value = table.get("proton_cli")?.as_str()?;
    let path = match value.strip_prefix("~/") {
        Some(rest) => paths.home.join(rest),
        None => PathBuf::from(value),
    };
    Some(path)
}

/// Hosts of Git services: in ~/.ssh/config for git, but without SFTP (D17).
const GIT_SERVICES: [&str; 7] =
    ["github.com", "ssh.github.com", "gitlab.com", "altssh.gitlab.com", "bitbucket.org", "altssh.bitbucket.org", "codeberg.org"];

fn is_git_service(origin: &Origin) -> bool {
    match origin {
        Origin::SshHost { alias, hostname, .. } => {
            let name = hostname.as_deref().unwrap_or(alias).to_ascii_lowercase();
            GIT_SERVICES.contains(&name.as_str())
        }
        Origin::OwnServer { hostname, .. } => GIT_SERVICES.contains(&hostname.to_ascii_lowercase().as_str()),
        _ => false,
    }
}

fn place_id(p: &Place) -> String {
    match p.kind {
        PlaceKind::Home => "local:home".into(),
        PlaceKind::Mount => format!("local:mount:{}", p.path.display()),
        _ => format!("local:{}", p.path.display()),
    }
}

impl Registry {
    pub fn new(paths: Paths) -> Arc<Self> {
        let inner = Self::read(&paths);
        let targets = watch::Sender::new(inner.file.target.clone());
        let registry =
            Arc::new(Self { paths, inner: Mutex::new(inner), tx: watch::Sender::new(Vec::new()), targets, watcher: Mutex::new(None) });
        let list = registry.build();
        registry.tx.send_replace(list);
        registry
    }

    fn read(paths: &Paths) -> Inner {
        let (file, file_error) = match SourcesFile::load(&paths.sources_file()) {
            Ok(f) => (f, None),
            Err(e) => (SourcesFile::default(), Some(e)),
        };
        Inner {
            places: local::discover(paths),
            ssh: ssh_config::read(&paths.ssh_config, &paths.home),
            file,
            file_error,
            seen: Seen::load(&paths.seen_file()),
            proton: crate::provider::proton::cli::find(configured_cli(paths).as_deref(), &paths.home),
            rclone: crate::discovery::rclone::find(&paths.home),
            remotes: crate::discovery::rclone::read(&paths.rclone_config),
        }
    }

    /// The rclone program and its configuration, when there is the program.
    pub fn rclone(&self) -> Option<(PathBuf, PathBuf)> {
        self.lock().rclone.clone().map(|bin| (bin, self.paths.rclone_config.clone()))
    }

    pub fn paths(&self) -> &Paths {
        &self.paths
    }

    /// The proton-drive CLI FileDeck uses (`None`: none found; the welcome window says so).
    pub fn proton_cli(&self) -> Option<PathBuf> {
        self.lock().proton.clone()
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(|p| p.into_inner())
    }

    fn build(&self) -> Vec<SourceInfo> {
        let inner = self.lock();
        let ov = |id: &str| inner.file.source.get(id).cloned().unwrap_or_default();
        // New until seen: opened once, or the whole source list taken over in the welcome window
        let is_new = |id: &str| id != "local:home" && !inner.seen.ids.contains(id);
        let mut out = Vec::new();
        let mut push = |id: String, name: String, group: Group, origin: Origin| {
            let o = ov(&id);
            let auto_hidden = is_git_service(&origin) && !o.shown;
            out.push(SourceInfo {
                new: is_new(&id),
                name: o.name.clone().unwrap_or(name),
                hidden: o.hidden || auto_hidden,
                auto_hidden,
                start: o.start.clone(),
                shell: o.shell,
                id: SourceId::new(id),
                group,
                origin,
            });
        };
        for p in &inner.places {
            push(place_id(p), p.name.clone(), Group::Local, Origin::Place { kind: p.kind, path: p.path.display().to_string() });
        }
        for h in &inner.ssh.hosts {
            push(
                format!("ssh:{}", h.alias),
                h.alias.clone(),
                Group::Server,
                Origin::SshHost {
                    alias: h.alias.clone(),
                    hostname: h.hostname.clone(),
                    user: h.user.clone(),
                    port: h.port,
                    file: h.file.display().to_string(),
                    line: h.line,
                },
            );
        }
        for (id, s) in &inner.file.own {
            push(
                id.clone(),
                s.name.clone(),
                Group::Server,
                Origin::OwnServer {
                    hostname: s.hostname.clone(),
                    user: s.user.clone(),
                    port: s.port,
                    identity_file: s.identity_file.clone(),
                    proxy_jump: s.proxy_jump.clone(),
                },
            );
        }
        if let Some(cli) = &inner.proton {
            push("proton:default".into(), "Proton Drive".into(), Group::Cloud, Origin::Cloud { cli: cli.display().to_string() });
        }
        if inner.rclone.is_some() {
            for r in &inner.remotes {
                push(
                    format!("rclone:{}", r.name),
                    r.name.clone(),
                    Group::Cloud,
                    Origin::Rclone { remote: r.name.clone(), kind: r.kind.clone() },
                );
            }
        }
        // Hosts the user saw that left ~/.ssh/config: never silently gone (start folders hang on them)
        for id in inner.seen.ids.iter().filter(|id| id.starts_with("ssh:")) {
            if !inner.ssh.hosts.iter().any(|h| format!("ssh:{}", h.alias) == **id) {
                push(id.clone(), id["ssh:".len()..].to_owned(), Group::Server, Origin::Gone);
            }
        }
        let rank = |id: &SourceId| inner.file.order.iter().position(|o| *o == id.0).unwrap_or(usize::MAX);
        out.sort_by_key(|s| (s.group as u8, rank(&s.id)));
        out
    }

    /// Reads everything again; tells subscribers if the list changed.
    pub fn rescan(&self) -> bool {
        let fresh = Self::read(&self.paths);
        self.targets.send_if_modified(|t| std::mem::replace(t, fresh.file.target.clone()) != fresh.file.target);
        *self.lock() = fresh;
        let list = self.build();
        let changed = *self.tx.borrow() != list;
        if changed {
            self.tx.send_replace(list);
        }
        changed
    }

    pub fn list(&self) -> Vec<SourceInfo> {
        self.tx.borrow().clone()
    }

    pub fn subscribe(&self) -> watch::Receiver<Vec<SourceInfo>> {
        self.tx.subscribe()
    }

    /// The error of sources.toml, if it cannot be read.
    pub fn file_error(&self) -> Option<Error> {
        self.lock().file_error.clone()
    }

    fn change(&self, edit: impl FnOnce(&mut SourcesFile)) -> Result<()> {
        {
            let mut inner = self.lock();
            if let Some(e) = &inner.file_error {
                return Err(e.clone());
            }
            edit(&mut inner.file);
            inner.file.source.retain(|_, o| !o.is_empty());
            inner.file.save(&self.paths.sources_file())?;
            let targets = inner.file.target.clone();
            self.targets.send_if_modified(|t| std::mem::replace(t, targets.clone()) != targets);
        }
        let list = self.build();
        self.tx.send_replace(list);
        Ok(())
    }

    /// The user saw these sources (or, with `None`, took over the whole source list): their "new" goes.
    pub fn mark_seen(&self, ids: Option<&[SourceId]>) -> Result<()> {
        let current: Vec<String> = self.list().into_iter().map(|s| s.id.0).collect();
        {
            let mut inner = self.lock();
            match ids {
                None => {
                    inner.seen.initialized = true;
                    inner.seen.ids.extend(current);
                }
                Some(ids) => inner.seen.ids.extend(ids.iter().map(|i| i.0.clone())),
            }
            inner.seen.save(&self.paths.seen_file())?;
        }
        let list = self.build();
        self.tx.send_replace(list);
        Ok(())
    }

    /// What the user changed about a source so far.
    pub fn override_of(&self, id: &SourceId) -> Override {
        self.lock().file.source.get(&id.0).cloned().unwrap_or_default()
    }

    pub fn set_override(&self, id: &SourceId, o: Override) -> Result<()> {
        self.change(|f| {
            f.source.insert(id.0.clone(), o);
        })
    }

    pub fn targets(&self) -> Vec<Target> {
        self.targets.borrow().clone()
    }

    pub fn subscribe_targets(&self) -> watch::Receiver<Vec<Target>> {
        self.targets.subscribe()
    }

    /// The whole list at once: the interface adds, renames, sorts and removes, the order is the user's.
    /// The same folder twice is kept once.
    pub fn set_targets(&self, targets: Vec<Target>) -> Result<()> {
        let mut seen = std::collections::HashSet::new();
        let targets: Vec<Target> = targets.into_iter().filter(|t| seen.insert((t.source.clone(), t.path.clone()))).collect();
        self.change(|f| f.target = targets)
    }

    pub fn set_order(&self, order: &[SourceId]) -> Result<()> {
        self.change(|f| f.order = order.iter().map(|i| i.0.clone()).collect())
    }

    pub fn add_own(&self, server: OwnServer) -> Result<SourceId> {
        let id = format!("ssh-own:{}", uuid::Uuid::new_v4().simple());
        self.change(|f| {
            f.own.insert(id.clone(), server);
        })?;
        // Made by the user just now: never "new"
        let id = SourceId::new(id);
        self.mark_seen(Some(std::slice::from_ref(&id)))?;
        Ok(id)
    }

    /// Changes an own server (the assistant's "Edit"); what the user set about it otherwise stays.
    pub fn update_own(&self, id: &SourceId, server: OwnServer) -> Result<()> {
        if !self.lock().file.own.contains_key(&id.0) {
            return Err(Error::new(ErrorKind::NotFound, id.0.clone()));
        }
        self.change(|f| {
            f.own.insert(id.0.clone(), server);
        })
    }

    /// Removes a source: an own server and what was kept about it; a host gone from ~/.ssh/config is
    /// forgotten. A source that is still discovered cannot be removed, only hidden.
    pub fn remove(&self, id: &SourceId) -> Result<()> {
        let info = self.list().into_iter().find(|s| s.id == *id).ok_or_else(|| Error::new(ErrorKind::NotFound, id.0.clone()))?;
        match info.origin {
            Origin::OwnServer { .. } | Origin::Gone => {
                self.change(|f| {
                    f.own.remove(&id.0);
                    f.source.remove(&id.0);
                    // Its targets would point nowhere
                    f.target.retain(|t| t.source != id.0);
                    f.order.retain(|o| *o != id.0);
                })?;
                {
                    let mut inner = self.lock();
                    inner.seen.ids.remove(&id.0);
                    inner.seen.save(&self.paths.seen_file())?;
                }
                let list = self.build();
                self.tx.send_replace(list);
                Ok(())
            }
            _ => Err(Error::new(ErrorKind::Unsupported, "discovered source")
                .hint("This source comes from your system. FileDeck can hide it, but not remove it.", &[])),
        }
    }

    /// How to reach a server source.
    pub async fn target(&self, id: &SourceId) -> Result<(TargetSpec, SftpOptions)> {
        let (own, shell) = {
            let inner = self.lock();
            (inner.file.own.get(&id.0).cloned(), inner.file.shell_allowed(&id.0))
        };
        let options = SftpOptions { shell_allowed: shell };
        if let Some(alias) = id.0.strip_prefix("ssh:") {
            return Ok((TargetSpec::Alias(alias.to_owned()), options));
        }
        let own = own.ok_or_else(|| Error::new(ErrorKind::NotFound, format!("no server {id}")))?;
        let t = SshTarget::from_parts(
            &own.name,
            &own.hostname,
            Some(own.port),
            own.user.as_deref(),
            own.identity_file.as_deref(),
            own.proxy_jump.as_deref(),
        )
        .await?;
        Ok((TargetSpec::Fixed(Box::new(t)), options))
    }

    /// The cheap test at start (D10) for every visible server; results come one by one.
    pub async fn reachability(&self, mut report: impl FnMut(SourceId, Reach)) {
        let servers: Vec<SourceId> =
            self.list().into_iter().filter(|s| s.group == Group::Server && !s.hidden && s.origin != Origin::Gone).map(|s| s.id).collect();
        // Resolving runs `ssh -G` once per host; a few at a time
        let probes: Vec<Probe> = futures::stream::iter(servers)
            .map(|id| async move {
                let t = match self.target(&id).await {
                    Ok((TargetSpec::Alias(a), _)) => SshTarget::resolve(&a).await.ok(),
                    Ok((TargetSpec::Fixed(t), _)) => Some(*t),
                    Err(_) => None,
                }?;
                Some(Probe { key: id.0, host: t.hostname.clone(), port: t.port, via_jump: !t.jumps.is_empty() })
            })
            .buffer_unordered(reach::PARALLEL)
            .filter_map(|p| async move { p })
            .collect()
            .await;
        reach::reach_all(probes, reach::TIMEOUT, |key, r| report(SourceId::new(key), r)).await;
    }

    /// Watches the files the sources come from and the mounted drives; calls `rescan` on change.
    pub fn watch(self: &Arc<Self>) -> Result<()> {
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<()>();
        let mut watcher = notify::recommended_watcher(move |event: notify::Result<notify::Event>| {
            if event.is_ok_and(|e| !e.kind.is_access()) {
                let _ = tx.send(());
            }
        })
        .map_err(|e| Error::new(ErrorKind::Io, e.to_string()))?;
        for dir in self.watched_dirs() {
            let _ = watcher.watch(&dir, notify::RecursiveMode::NonRecursive);
        }
        *self.watcher.lock().unwrap_or_else(|p| p.into_inner()) = Some(watcher);

        // Changes come in bursts (an editor writes, renames, touches): wait until it is quiet
        let me = Arc::downgrade(self);
        tokio::spawn(async move {
            while rx.recv().await.is_some() {
                tokio::time::sleep(Duration::from_millis(300)).await;
                while rx.try_recv().is_ok() {}
                let Some(r) = me.upgrade() else { break };
                if r.rescan() {
                    r.rewatch();
                }
            }
        });
        // /proc/self/mountinfo cannot be watched by inotify: a look every five seconds
        let me = Arc::downgrade(self);
        let mountinfo = self.paths.mountinfo.clone();
        tokio::spawn(async move {
            let mut last = std::fs::read_to_string(&mountinfo).unwrap_or_default();
            loop {
                tokio::time::sleep(Duration::from_secs(5)).await;
                let Some(r) = me.upgrade() else { break };
                let now = std::fs::read_to_string(&mountinfo).unwrap_or_default();
                if now != last {
                    last = now;
                    r.rescan();
                }
            }
        });
        Ok(())
    }

    fn watched_dirs(&self) -> Vec<PathBuf> {
        let inner = self.lock();
        let mut dirs: Vec<PathBuf> = vec![
            self.paths.ssh_config.parent().map(PathBuf::from).unwrap_or_default(),
            self.paths.config_home.clone(),
            self.paths.config_home.join("gtk-3.0"),
            self.paths.config_dir.clone(),
            self.paths.rclone_config.parent().map(PathBuf::from).unwrap_or_default(),
        ];
        dirs.extend(inner.ssh.files.iter().filter_map(|f| f.parent().map(PathBuf::from)));
        dirs.extend(inner.ssh.include_dirs.iter().cloned());
        dirs.sort();
        dirs.dedup();
        dirs.retain(|d| d.is_dir());
        dirs
    }

    /// New includes may name new folders: watch them as well.
    fn rewatch(&self) {
        let dirs = self.watched_dirs();
        if let Some(w) = self.watcher.lock().unwrap_or_else(|p| p.into_inner()).as_mut() {
            for dir in dirs {
                let _ = w.watch(&dir, notify::RecursiveMode::NonRecursive);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn home() -> (tempfile::TempDir, Paths) {
        let dir = tempfile::tempdir().unwrap();
        let paths = Paths::under(dir.path());
        std::fs::create_dir_all(dir.path().join(".ssh")).unwrap();
        std::fs::create_dir_all(dir.path().join(".config/gtk-3.0")).unwrap();
        std::fs::create_dir_all(dir.path().join("Dokumente")).unwrap();
        std::fs::write(dir.path().join(".config/user-dirs.dirs"), "XDG_DOCUMENTS_DIR=\"$HOME/Dokumente\"\nXDG_MUSIC_DIR=\"$HOME/Musik\"\n")
            .unwrap();
        std::fs::write(&paths.ssh_config, "Host box\n  HostName box.example.org\nHost *\n  User x\n").unwrap();
        (dir, paths)
    }

    #[tokio::test]
    async fn merges_discovery_changes_and_seen() {
        let (_dir, paths) = home();
        let r = Registry::new(paths.clone());
        let ids: Vec<String> = r.list().iter().map(|s| s.id.0.clone()).collect();
        let docs = format!("local:{}", paths.home.join("Dokumente").display());
        assert_eq!(ids, vec!["local:home".to_owned(), docs.clone(), "ssh:box".into()], "Musik does not exist");
        assert!(r.list().iter().all(|s| s.new == (s.id.0 != "local:home")), "everything is new before the welcome");

        r.mark_seen(None).unwrap();
        assert!(r.list().iter().all(|s| !s.new));
        r.set_override(&SourceId::new("ssh:box"), Override { shell: true, name: Some("Kiste".into()), ..Default::default() }).unwrap();
        r.set_order(&[SourceId::new(docs.clone()), SourceId::new("local:home")]).unwrap();
        let own = r
            .add_own(OwnServer {
                name: "Storage".into(),
                hostname: "u1.example.org".into(),
                port: 23,
                user: None,
                identity_file: None,
                proxy_jump: None,
            })
            .unwrap();

        // A new host appears, the old one leaves ~/.ssh/config
        std::fs::write(&paths.ssh_config, "Host neu\n").unwrap();
        assert!(r.rescan());
        let list = r.list();
        let by = |id: &str| list.iter().find(|s| s.id.0 == id).unwrap().clone();
        assert_eq!(list[0].id.0, docs, "own order");
        assert!(by("ssh:neu").new);
        assert_eq!(by("ssh:box").origin, Origin::Gone);
        assert_eq!(by("ssh:box").name, "Kiste");
        assert!(!by(&own.0).shell && !by(&own.0).new);
        assert!(r.target(&SourceId::new("ssh:box")).await.unwrap().1.shell_allowed);

        // Targets (D48): the same folder once, and gone with their source
        let inbox = Target { source: "ssh:box".into(), path: "/srv/inbox".into(), name: None, hidden: false };
        let home = Target { source: "local:home".into(), path: "/tmp".into(), name: Some("Ablage".into()), hidden: true };
        let mut seen = r.subscribe_targets();
        r.set_targets(vec![inbox.clone(), home.clone(), inbox.clone()]).unwrap();
        assert!(seen.has_changed().unwrap());
        assert_eq!(*seen.borrow_and_update(), vec![inbox.clone(), home.clone()]);
        r.rescan();
        assert!(!seen.has_changed().unwrap(), "reading the same file again tells nobody");

        r.remove(&SourceId::new("ssh:box")).unwrap();
        assert_eq!(r.targets(), vec![home]);
        r.remove(&own).unwrap();
        assert!(r.remove(&SourceId::new("ssh:neu")).is_err(), "discovered: hide only");
        let left: Vec<String> = r.list().iter().map(|s| s.id.0.clone()).collect();
        assert_eq!(left.len(), 3);
        assert!(!std::fs::read_to_string(paths.sources_file()).unwrap().contains("Kiste"));
    }

    #[tokio::test]
    async fn git_hosts_hide_themselves_until_shown() {
        let (_dir, paths) = home();
        std::fs::write(&paths.ssh_config, "Host github.com\nHost gh\n  HostName GitHub.com\nHost box\n").unwrap();
        let r = Registry::new(paths);
        let by = |r: &Registry, id: &str| r.list().into_iter().find(|s| s.id.0 == id).unwrap();
        assert!(by(&r, "ssh:github.com").auto_hidden && by(&r, "ssh:gh").hidden);
        assert!(!by(&r, "ssh:box").hidden);
        r.set_override(&SourceId::new("ssh:gh"), Override { shown: true, ..Default::default() }).unwrap();
        assert!(!by(&r, "ssh:gh").hidden && !by(&r, "ssh:gh").auto_hidden);
    }

    #[tokio::test]
    async fn rclone_remotes_appear_under_cloud() {
        let (_dir, paths) = home();
        // A program named rclone in ~/.local/bin, so the test does not depend on rclone being installed
        let bin = paths.home.join(".local/bin/rclone");
        std::fs::create_dir_all(bin.parent().unwrap()).unwrap();
        std::fs::write(&bin, "#!/bin/sh\n").unwrap();
        std::fs::set_permissions(&bin, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
        std::fs::create_dir_all(paths.rclone_config.parent().unwrap()).unwrap();
        std::fs::write(&paths.rclone_config, "[GDRIVE]\ntype = drive\ntoken = {}\n\n[box-s3]\ntype = s3\n").unwrap();
        let r = Registry::new(paths);
        let remotes: Vec<_> = r.list().into_iter().filter(|s| matches!(s.origin, Origin::Rclone { .. })).collect();
        assert_eq!(
            remotes.iter().map(|s| (s.id.0.as_str(), s.group)).collect::<Vec<_>>(),
            [("rclone:GDRIVE", Group::Cloud), ("rclone:box-s3", Group::Cloud)]
        );
        assert_eq!(remotes[0].origin, Origin::Rclone { remote: "GDRIVE".into(), kind: "drive".into() });
        assert!(r.rclone().is_some());
    }

    #[tokio::test]
    async fn proton_appears_with_its_cli() {
        let (_dir, paths) = home();
        let cli = paths.home.join("tools/pd");
        std::fs::create_dir_all(cli.parent().unwrap()).unwrap();
        std::fs::write(&cli, "#!/bin/sh\n").unwrap();
        std::fs::set_permissions(&cli, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
        std::fs::create_dir_all(&paths.config_dir).unwrap();
        std::fs::write(paths.config_dir.join("config.toml"), "language = \"de\"\nproton_cli = \"~/tools/pd\"\n").unwrap();
        let r = Registry::new(paths);
        let cloud = r.list().into_iter().find(|s| s.group == Group::Cloud).expect("Proton Drive");
        assert_eq!(cloud.id.0, "proton:default");
        assert_eq!(cloud.origin, Origin::Cloud { cli: cli.display().to_string() });
    }

    #[tokio::test]
    async fn a_broken_sources_file_is_not_overwritten() {
        let (_dir, paths) = home();
        std::fs::create_dir_all(&paths.config_dir).unwrap();
        std::fs::write(paths.sources_file(), "order = [").unwrap();
        let r = Registry::new(paths.clone());
        assert!(r.file_error().is_some());
        assert!(r.set_order(&[]).is_err());
        assert_eq!(std::fs::read_to_string(paths.sources_file()).unwrap(), "order = [");
    }

    #[tokio::test]
    async fn notices_changes_of_the_ssh_config() {
        let (_dir, paths) = home();
        let r = Registry::new(paths.clone());
        r.watch().unwrap();
        let mut rx = r.subscribe();
        rx.borrow_and_update();
        std::fs::write(&paths.ssh_config, "Host box\nHost dazu\n").unwrap();
        tokio::time::timeout(Duration::from_secs(5), rx.changed()).await.expect("noticed").unwrap();
        assert!(r.list().iter().any(|s| s.id.0 == "ssh:dazu"));
    }
}
