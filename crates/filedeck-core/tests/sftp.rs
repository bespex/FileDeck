//! The SFTP provider against two real OpenSSH servers in Docker. Run with `tools/sftp-test.sh`; without
//! it (no FILEDECK_SFTP_TEST) these tests only say that they were skipped.

use async_trait::async_trait;
use filedeck_core::ask::{Answer, Asker, Question};
use filedeck_core::provider::StorageProvider;
use filedeck_core::provider::sftp::{AgentChoice, SftpOptions, SftpProvider, SshTarget, TargetSpec};
use filedeck_core::secrets::SecretCache;
use filedeck_core::{ErrorKind, SourceId};
use futures::StreamExt;
use secrecy::SecretString;
use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

const SHELL: u16 = 2222;
const STORAGE_BOX: u16 = 2223;

fn work() -> Option<PathBuf> {
    let dir = std::env::var_os("FILEDECK_SFTP_TEST").map(PathBuf::from);
    if dir.is_none() {
        eprintln!("skipped: run tools/sftp-test.sh");
    }
    dir
}

#[derive(Default)]
struct TestAsker {
    trust_host: bool,
    password: Option<&'static str>,
    passphrases: Mutex<VecDeque<&'static str>>,
    log: Mutex<Vec<String>>,
}

impl TestAsker {
    fn trusting() -> Self {
        Self { trust_host: true, ..Default::default() }
    }
    fn log(&self) -> Vec<String> {
        self.log.lock().unwrap().clone()
    }
}

#[async_trait]
impl Asker for TestAsker {
    async fn ask(&self, q: Question) -> Answer {
        let (entry, answer) = match q {
            Question::HostKey { host, port, .. } => {
                (format!("host key {host}:{port}"), if self.trust_host { Answer::Yes } else { Answer::No })
            }
            Question::Password { retry, .. } => {
                (format!("password retry={retry}"), self.password.map(|p| Answer::Secret(SecretString::from(p))).unwrap_or(Answer::Cancel))
            }
            Question::Passphrase { retry, .. } => (
                format!("passphrase retry={retry}"),
                self.passphrases.lock().unwrap().pop_front().map(|p| Answer::Secret(SecretString::from(p))).unwrap_or(Answer::Cancel),
            ),
            Question::KeyboardInteractive { .. } => ("keyboard-interactive".into(), Answer::Cancel),
            Question::Conflict { name, .. } => (format!("conflict {name}"), Answer::Cancel),
        };
        self.log.lock().unwrap().push(entry);
        answer
    }
}

fn target(work: &Path, test: &str, host: &str, port: u16, key: Option<&str>) -> SshTarget {
    let mut t = SshTarget::new(test, host, port, "fdtest");
    // Never the user's agent or ~/.ssh in tests
    t.agent = AgentChoice::Off;
    t.identity_files = key.map(|k| vec![work.join(k)]).unwrap_or_default();
    t.known_hosts = vec![work.join(format!("known_hosts_{test}"))];
    t
}

fn provider(t: SshTarget, shell: bool, asker: Arc<TestAsker>, secrets: Arc<SecretCache>) -> SftpProvider {
    SftpProvider::new(
        SourceId::new(format!("ssh:{}", t.alias)),
        TargetSpec::Fixed(Box::new(t)),
        SftpOptions { shell_allowed: shell },
        asker,
        secrets,
    )
}

#[tokio::test]
async fn shell_host_passes_the_contract() {
    let Some(work) = work() else { return };
    let asker = Arc::new(TestAsker::trusting());
    let p = provider(target(&work, "contract_shell", "127.0.0.1", SHELL, Some("id_plain")), true, asker.clone(), Arc::default());
    let root = p.root().await.expect("root");
    assert_eq!(root.as_str(), "/home/fdtest");
    let scratch = tempfile::tempdir().unwrap();
    filedeck_core::contract::run(&p, &root, scratch.path()).await;
    assert_eq!(asker.log(), vec!["host key 127.0.0.1:2222"], "one question, then the key is known");
}

#[tokio::test]
async fn storage_box_passes_the_contract_with_a_password() {
    let Some(work) = work() else { return };
    let asker = Arc::new(TestAsker { password: Some("fdpass"), ..TestAsker::trusting() });
    let p = provider(target(&work, "contract_box", "127.0.0.1", STORAGE_BOX, None), false, asker.clone(), Arc::default());
    let root = p.root().await.expect("root");
    let scratch = tempfile::tempdir().unwrap();
    // Copies on the server go through copy-data here: there is no shell
    filedeck_core::contract::run(&p, &root, scratch.path()).await;
    assert!(p.capabilities().server_copy, "copy-data was found");
    assert_eq!(asker.log(), vec!["host key 127.0.0.1:2223", "password retry=false"]);
}

#[tokio::test]
async fn host_keys_are_learned_and_checked() {
    let Some(work) = work() else { return };
    let t = target(&work, "host_keys", "127.0.0.1", SHELL, Some("id_plain"));

    let refusing = Arc::new(TestAsker::default());
    let p = provider(t.clone(), false, refusing.clone(), Arc::default());
    assert_eq!(p.connect().await.unwrap_err().kind, ErrorKind::HostKeyUnknown);
    assert!(matches!(p.status(), filedeck_core::SourceStatus::NotConnected));

    let trusting = Arc::new(TestAsker::trusting());
    provider(t.clone(), false, trusting.clone(), Arc::default()).connect().await.expect("connect");
    let again = Arc::new(TestAsker::default());
    provider(t.clone(), false, again.clone(), Arc::default()).connect().await.expect("known now");
    assert!(again.log().is_empty(), "no question for a known key: {:?}", again.log());

    // Another key of the same type on file: never connect, whatever the user would say
    let file = &t.known_hosts[0];
    let other = std::fs::read_to_string(work.join("id_locked.pub")).unwrap();
    let blob = other.split_whitespace().nth(1).unwrap();
    std::fs::write(file, format!("[127.0.0.1]:2222 ssh-ed25519 {blob}\n")).unwrap();
    let e = provider(t, false, Arc::new(TestAsker::trusting()), Arc::default()).connect().await.unwrap_err();
    assert_eq!(e.kind, ErrorKind::HostKeyChanged);
    assert!(e.hint.unwrap().key.contains("ssh-keygen -R"));
}

#[tokio::test]
async fn passphrase_is_asked_again_when_wrong_and_then_remembered() {
    let Some(work) = work() else { return };
    let secrets = Arc::new(SecretCache::new());
    let asker = Arc::new(TestAsker { passphrases: Mutex::new(VecDeque::from(["falsch", "kai-deck"])), ..TestAsker::trusting() });
    let t = target(&work, "passphrase", "127.0.0.1", SHELL, Some("id_locked"));
    let p = provider(t, false, asker.clone(), secrets.clone());
    p.connect().await.expect("connect with the passphrase");
    p.disconnect().await;
    p.connect().await.expect("reconnect");
    assert_eq!(asker.log(), vec!["host key 127.0.0.1:2222", "passphrase retry=false", "passphrase retry=true"]);
}

#[tokio::test]
async fn reconnects_without_asking_for_the_password_again() {
    let Some(work) = work() else { return };
    let asker = Arc::new(TestAsker { password: Some("fdpass"), ..TestAsker::trusting() });
    let p = provider(target(&work, "reconnect", "127.0.0.1", STORAGE_BOX, None), false, asker.clone(), Arc::default());
    let root = p.root().await.unwrap();
    assert!(p.list(&root).next().await.unwrap().is_ok());
    p.disconnect().await;
    assert!(p.list(&root).next().await.unwrap().is_ok(), "connects again on its own");
    assert_eq!(asker.log().iter().filter(|e| e.starts_with("password")).count(), 1);
}

#[tokio::test]
async fn wrong_passwords_end_in_auth_required() {
    let Some(work) = work() else { return };
    let asker = Arc::new(TestAsker { password: Some("falsch"), ..TestAsker::trusting() });
    let p = provider(target(&work, "wrong_password", "127.0.0.1", STORAGE_BOX, None), false, asker.clone(), Arc::default());
    let e = p.connect().await.unwrap_err();
    assert_eq!(e.kind, ErrorKind::AuthRequired);
    assert_eq!(asker.log().iter().filter(|e| e.starts_with("password")).count(), 3);
}

#[tokio::test]
async fn proxy_jump_reaches_a_host_behind_another() {
    let Some(work) = work() else { return };
    let asker = Arc::new(TestAsker { password: Some("fdpass"), ..TestAsker::trusting() });
    // "sftponly" is only known inside the Docker network: reachable through filedeck-shell alone
    let mut t = target(&work, "jump", "sftponly", 22, None);
    t.jumps.push(target(&work, "jump", "127.0.0.1", SHELL, Some("id_plain")));
    let p = provider(t, false, asker.clone(), Arc::default());
    let root = p.root().await.expect("through the hop");
    assert!(p.list(&root).next().await.unwrap().is_ok());
    assert_eq!(asker.log(), vec!["host key 127.0.0.1:2222", "host key sftponly:22", "password retry=false"]);
}

#[tokio::test]
async fn shell_commands_on_a_storage_box_fail_instead_of_hanging() {
    let Some(work) = work() else { return };
    let asker = Arc::new(TestAsker { password: Some("fdpass"), ..TestAsker::trusting() });
    let p = provider(target(&work, "box_shell", "127.0.0.1", STORAGE_BOX, None), true, asker, Arc::default());
    let root = p.root().await.unwrap();
    let r = tokio::time::timeout(std::time::Duration::from_secs(20), p.dir_size(&root)).await.expect("no hang");
    assert!(r.is_err(), "{r:?}");
}

// ---- M3: diagnosis and key check ----

use filedeck_core::provider::sftp::diagnose::{DiagnoseOptions, Step, StepReport, StepState, diagnose};
use filedeck_core::provider::sftp::keys::{self, Login};

/// Runs the diagnosis and returns each step's final state.
async fn diagnosis(t: &SshTarget, asker: Arc<TestAsker>, options: DiagnoseOptions) -> (bool, Vec<(Step, StepState)>) {
    let seen = Arc::new(Mutex::new(Vec::new()));
    let sink = seen.clone();
    let report = move |r: StepReport| {
        if !matches!(r.state, StepState::Running) {
            sink.lock().unwrap().push((r.step, r.state));
        }
    };
    let ok = diagnose(&SourceId::new("ssh:diag"), t, asker, &SecretCache::new(), options, &report).await;
    let steps = seen.lock().unwrap().clone();
    (ok, steps)
}

fn failed_at(steps: &[(Step, StepState)]) -> Option<(Step, String)> {
    steps.iter().find_map(|(s, st)| match st {
        StepState::Failed { error } => Some((*s, error.hint.as_ref().map(|h| h.key.clone()).unwrap_or_default())),
        _ => None,
    })
}

#[tokio::test]
async fn diagnosis_passes_on_a_good_server() {
    let Some(work) = work() else { return };
    let t = target(&work, "diag_ok", "127.0.0.1", SHELL, Some("id_plain"));
    let (ok, steps) = diagnosis(&t, Arc::new(TestAsker::trusting()), DiagnoseOptions { write_test: true, check_shell: true }).await;
    assert!(ok, "{steps:?}");
    let order: Vec<Step> = steps.iter().map(|(s, _)| *s).collect();
    assert_eq!(
        order,
        [Step::Resolve, Step::Connect, Step::Banner, Step::HostKey, Step::Login, Step::Sftp, Step::Listing, Step::Write, Step::Shell]
    );
    assert!(matches!(&steps[2].1, StepState::Ok { detail: Some(d) } if d.starts_with("SSH-2.0-OpenSSH")));
    assert!(matches!(&steps[3].1, StepState::Ok { detail: Some(d) } if d == "confirmed now"));
}

#[tokio::test]
async fn diagnosis_finds_the_storage_box_without_shell() {
    let Some(work) = work() else { return };
    let asker = Arc::new(TestAsker { password: Some("fdpass"), ..TestAsker::trusting() });
    let t = target(&work, "diag_box", "127.0.0.1", STORAGE_BOX, None);
    let (ok, steps) = diagnosis(&t, asker, DiagnoseOptions { write_test: true, check_shell: true }).await;
    assert!(!ok);
    let (step, hint) = failed_at(&steps).unwrap();
    assert_eq!(step, Step::Shell);
    assert!(hint.contains("SFTP only"), "{hint}");
}

#[tokio::test]
async fn diagnosis_names_each_failure_and_its_remedy() {
    let Some(work) = work() else { return };
    let trusting = || Arc::new(TestAsker::trusting());
    let none = DiagnoseOptions::default();

    let t = target(&work, "diag_dns", "nichts.invalid", 22, None);
    assert_eq!(failed_at(&diagnosis(&t, trusting(), none).await.1).map(|f| f.0), Some(Step::Resolve));

    let t = target(&work, "diag_refused", "127.0.0.1", 2299, None);
    let (step, hint) = failed_at(&diagnosis(&t, trusting(), none).await.1).unwrap();
    assert_eq!(step, Step::Connect);
    assert!(hint.contains("Check the port"), "{hint}");

    let mut t = target(&work, "diag_timeout", "10.255.255.1", 22, None);
    t.connect_timeout = std::time::Duration::from_secs(2);
    let (step, hint) = failed_at(&diagnosis(&t, trusting(), none).await.1).unwrap();
    assert_eq!(step, Step::Connect);
    assert!(hint.contains("does not answer") || hint.contains("cannot be reached"), "{hint}");

    // Something that is not SSH answers on the port
    let web = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = web.local_addr().unwrap().port();
    tokio::spawn(async move {
        use tokio::io::AsyncWriteExt;
        while let Ok((mut s, _)) = web.accept().await {
            let _ = s.write_all(b"HTTP/1.1 400 Bad Request\r\n\r\n").await;
        }
    });
    let t = target(&work, "diag_web", "127.0.0.1", port, None);
    let (step, hint) = failed_at(&diagnosis(&t, trusting(), none).await.1).unwrap();
    assert_eq!(step, Step::Banner);
    assert!(hint.contains("not an SSH server"), "{hint}");

    // The user does not trust the key
    let t = target(&work, "diag_reject", "127.0.0.1", SHELL, Some("id_plain"));
    assert_eq!(failed_at(&diagnosis(&t, Arc::new(TestAsker::default()), none).await.1).map(|f| f.0), Some(Step::HostKey));

    // The key changed
    let t = target(&work, "diag_changed", "127.0.0.1", SHELL, Some("id_plain"));
    let other = std::fs::read_to_string(work.join("id_locked.pub")).unwrap();
    std::fs::write(&t.known_hosts[0], format!("[127.0.0.1]:2222 ssh-ed25519 {}\n", other.split_whitespace().nth(1).unwrap())).unwrap();
    let (step, hint) = failed_at(&diagnosis(&t, trusting(), none).await.1).unwrap();
    assert_eq!(step, Step::HostKey);
    assert!(hint.contains("ssh-keygen -R"), "{hint}");

    // Wrong password
    let asker = Arc::new(TestAsker { password: Some("falsch"), ..TestAsker::trusting() });
    let t = target(&work, "diag_login", "127.0.0.1", STORAGE_BOX, None);
    let (step, hint) = failed_at(&diagnosis(&t, asker, none).await.1).unwrap();
    assert_eq!(step, Step::Login);
    assert!(hint.contains("password"), "{hint}");

    // No SFTP subsystem
    let t = target(&work, "diag_nosftp", "127.0.0.1", 2224, Some("id_plain"));
    let (step, hint) = failed_at(&diagnosis(&t, trusting(), none).await.1).unwrap();
    assert_eq!(step, Step::Sftp);
    assert!(hint.contains("Subsystem sftp"), "{hint}");
}

#[tokio::test]
async fn diagnosis_through_a_jump_skips_the_direct_steps() {
    let Some(work) = work() else { return };
    let asker = Arc::new(TestAsker { password: Some("fdpass"), ..TestAsker::trusting() });
    let mut t = target(&work, "diag_jump", "sftponly", 22, None);
    t.jumps.push(target(&work, "diag_jump", "127.0.0.1", SHELL, Some("id_plain")));
    let (ok, steps) = diagnosis(&t, asker, DiagnoseOptions::default()).await;
    assert!(ok, "{steps:?}");
    assert!(matches!(steps[0].1, StepState::Skipped { .. }));
}

#[tokio::test]
async fn key_check_tells_what_will_log_in() {
    let Some(work) = work() else { return };
    let mut t = target(&work, "keys", "127.0.0.1", SHELL, Some("id_plain"));
    let r = keys::check(&t).await;
    assert_eq!((r.agent, r.login, r.host_known), (keys::Agent::Off, Login::KeyFile, false));

    t.identity_files = vec![work.join("id_locked")];
    assert_eq!(keys::check(&t).await.login, Login::LockedKey);

    t.identity_files = vec![];
    let r = keys::check(&t).await;
    assert_eq!(r.login, Login::NoKey);
    assert!(r.hints.iter().any(|h| h.key.contains("ask for the password")));

    let open = work.join("id_open");
    std::fs::copy(work.join("id_plain"), &open).unwrap();
    std::fs::set_permissions(&open, std::os::unix::fs::PermissionsExt::from_mode(0o644)).unwrap();
    t.identity_files = vec![open];
    let r = keys::check(&t).await;
    assert!(r.files[0].too_open && r.hints.iter().any(|h| h.key.contains("chmod 600")));

    // After a connect the host is known
    let t = target(&work, "keys_known", "127.0.0.1", SHELL, Some("id_plain"));
    provider(t.clone(), false, Arc::new(TestAsker::trusting()), Arc::default()).connect().await.unwrap();
    assert!(keys::check(&t).await.host_known);
}

// ---- M5: transfers with SFTP ----

struct Sources(std::collections::HashMap<SourceId, Arc<dyn StorageProvider>>);

#[async_trait]
impl filedeck_core::open::ProviderSource for Sources {
    async fn provider(&self, id: &SourceId) -> filedeck_core::Result<Arc<dyn StorageProvider>> {
        self.0.get(id).cloned().ok_or_else(|| filedeck_core::Error::new(ErrorKind::NotFound, id.0.clone()))
    }
}

#[tokio::test]
async fn transfers_local_to_sftp_to_proton_and_within_sftp() {
    use filedeck_core::Locator;
    use filedeck_core::provider::local::LocalProvider;
    use filedeck_core::provider::proton::ProtonProvider;
    use filedeck_core::transfer::{Endpoint, Engine, JobKind, JobRequest, JobState, Route};
    let Some(work) = work() else { return };
    let local_dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(local_dir.path().join("Daten/tief")).unwrap();
    std::fs::write(local_dir.path().join("Daten/a.txt"), "aaa").unwrap();
    std::fs::write(local_dir.path().join("Daten/tief/b.bin"), vec![7u8; 300_000]).unwrap();
    let local: Arc<dyn StorageProvider> = Arc::new(LocalProvider::new(SourceId::new("local:test"), local_dir.path()));
    let sftp: Arc<dyn StorageProvider> = Arc::new(provider(
        target(&work, "transfer", "127.0.0.1", SHELL, Some("id_plain")),
        true,
        Arc::new(TestAsker::trusting()),
        Arc::default(),
    ));
    let drive = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(drive.path().join("my-files")).unwrap();
    std::fs::create_dir_all(drive.path().join("trash")).unwrap();
    std::fs::write(drive.path().join(".auth"), "").unwrap();
    let link = drive.path().join("proton-drive");
    std::os::unix::fs::symlink(env!("CARGO_BIN_EXE_fake-proton-drive"), &link).unwrap();
    let proton: Arc<dyn StorageProvider> = Arc::new(ProtonProvider::new(SourceId::new("proton:test"), link));

    let map = [local.clone(), sftp.clone(), proton.clone()].into_iter().map(|p| (p.id().clone(), p)).collect();
    let bridge = tempfile::tempdir().unwrap();
    let engine = Engine::new(
        Arc::new(Sources(map)),
        Arc::new(TestAsker::default()),
        bridge.path().join("b"),
        tokio::runtime::Handle::current(),
        |_| {},
    );
    let home = sftp.root().await.unwrap();
    let base = sftp.mkdir(&home, &format!("transfer-{}", std::process::id())).await.unwrap().locator;
    let at = |p: &Arc<dyn StorageProvider>, l: Locator| Endpoint { source: p.id().clone(), locator: l };
    let run = |request: JobRequest| {
        let engine = engine.clone();
        async move {
            let id = engine.submit(request);
            engine.wait(id).await
        }
    };

    let info = run(JobRequest {
        kind: JobKind::Copy,
        items: vec![at(&local, Locator::new(local_dir.path().join("Daten").to_string_lossy()))],
        target: at(&sftp, base.clone()),
        on_conflict: None,
    })
    .await;
    assert!(matches!(info.state, JobState::Done), "{:?}", info.state);
    assert_eq!((info.routes.clone(), info.bytes_done), (vec![Route::Direct], 300_003));
    assert_eq!(sftp.stat(&base.join("Daten/tief/b.bin")).await.unwrap().size, Some(300_000));

    let info = run(JobRequest {
        kind: JobKind::Copy,
        items: vec![at(&sftp, base.join("Daten"))],
        target: at(&proton, Locator::new("/my-files")),
        on_conflict: None,
    })
    .await;
    assert!(matches!(info.state, JobState::Done), "{:?}", info.state);
    assert_eq!(info.routes, vec![Route::Bridge]);
    assert_eq!(std::fs::read(drive.path().join("my-files/Daten/tief/b.bin")).unwrap().len(), 300_000);
    assert_eq!(std::fs::read_dir(bridge.path().join("b")).map(|d| d.count()).unwrap_or(0), 0, "nothing left in the bridge");

    // Within the server: a move is a rename; with shell commands a copy is `cp -r`
    let sub = sftp.mkdir(&base, "Ablage").await.unwrap().locator;
    let info = run(JobRequest {
        kind: JobKind::Move,
        items: vec![at(&sftp, base.join("Daten"))],
        target: at(&sftp, sub.clone()),
        on_conflict: None,
    })
    .await;
    assert!(matches!(info.state, JobState::Done), "{:?}", info.state);
    assert_eq!(info.routes, vec![Route::Server]);
    assert!(sftp.stat(&sub.join("Daten/a.txt")).await.is_ok());
    assert_eq!(sftp.stat(&base.join("Daten")).await.unwrap_err().kind, ErrorKind::NotFound);

    // A move from the server to this machine checks with sha256sum before it deletes
    let info = run(JobRequest {
        kind: JobKind::Move,
        items: vec![at(&sftp, sub.join("Daten/a.txt"))],
        target: at(&local, Locator::new(local_dir.path().to_string_lossy())),
        on_conflict: None,
    })
    .await;
    assert!(matches!(info.state, JobState::Done), "{:?}", info.state);
    assert_eq!(std::fs::read_to_string(local_dir.path().join("a.txt")).unwrap(), "aaa");
    assert_eq!(sftp.stat(&sub.join("Daten/a.txt")).await.unwrap_err().kind, ErrorKind::NotFound);

    sftp.delete(&base, filedeck_core::DeleteMode::Permanent).await.unwrap();
}

#[tokio::test]
async fn deleting_with_rm_when_shell_commands_are_allowed() {
    use filedeck_core::{DeleteMode, no_progress};
    let Some(work) = work() else { return };
    let p = provider(target(&work, "rm", "127.0.0.1", SHELL, Some("id_plain")), true, Arc::new(TestAsker::trusting()), Arc::default());
    let home = p.root().await.unwrap();
    let dir = p.mkdir(&home, &format!("rm-test-{}", std::process::id())).await.unwrap().locator;
    let scratch = tempfile::tempdir().unwrap();
    let file = scratch.path().join("x.txt");
    std::fs::write(&file, "x").unwrap();
    for n in 0..50 {
        let sub = p.mkdir(&dir, &format!("d{n}")).await.unwrap().locator;
        p.upload(&file, &sub, "x.txt", filedeck_core::Conflict::Fail, no_progress(), tokio_util::sync::CancellationToken::new())
            .await
            .unwrap();
    }
    p.delete(&dir, DeleteMode::Permanent).await.expect("rm -rf");
    assert_eq!(p.stat(&dir).await.unwrap_err().kind, ErrorKind::NotFound);
    assert_eq!(p.delete(&dir, DeleteMode::Permanent).await.unwrap_err().kind, ErrorKind::NotFound, "missing stays an error");
}

/// Folder statistics over SFTP: links are read (`read_link`) and judged inside or outside.
#[tokio::test]
async fn folder_statistics_read_links() {
    let Some(work) = work() else { return };
    // The links are made with the ssh command (the provider makes no links); never the user's config
    let made = std::process::Command::new("ssh")
        .args(["-F", "/dev/null", "-i"])
        .arg(work.join("id_plain"))
        .args([
            "-p",
            &SHELL.to_string(),
            "-o",
            "IdentitiesOnly=yes",
            "-o",
            "StrictHostKeyChecking=no",
            "-o",
            "UserKnownHostsFile=/dev/null",
            "-o",
            "BatchMode=yes",
            "-o",
            "LogLevel=ERROR",
        ])
        .args([
            "fdtest@127.0.0.1",
            "rm -rf stats && mkdir -p stats/a && printf hallo > stats/a/f && ln -s /etc stats/raus && ln -s a/f stats/innen",
        ])
        .status()
        .expect("ssh");
    assert!(made.success());
    let p = provider(target(&work, "stats", "127.0.0.1", SHELL, Some("id_plain")), true, Arc::new(TestAsker::trusting()), Arc::default());
    let at = filedeck_core::Locator::new("/home/fdtest/stats");
    let s = filedeck_core::stats::scan(&p, &at, |_| {}, tokio_util::sync::CancellationToken::new()).await.expect("scan");
    assert_eq!((s.direct, s.files, s.dirs, s.links, s.bytes, s.depth), (3, 1, 1, 2, 5, 2));
    assert_eq!(s.links_out.iter().map(|l| (l.link.name(), l.target.as_str())).collect::<Vec<_>>(), [("raus", "/etc")]);
}
