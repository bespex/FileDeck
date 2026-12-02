//! "Set up a key" (D37): one run in a terminal makes a key (`ssh-keygen`, only if it is missing),
//! brings it to the server (`ssh-copy-id`) and, with an agent running, adds it there (`ssh-add`). The
//! passphrase and the server's password are typed in the terminal only; FileDeck never sees them.
//!
//! The user is led through it: before every step the terminal says in the app's language what comes
//! (the texts come from the interface, which translates them), and the script writes the step it is
//! at into a status file, so the panel can show the progress and check again once it is done.

use super::server_ops::quote;
use super::target::SshTarget;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// What the run will do, shown in the panel before it starts (and to copy, for doing it by hand).
#[derive(Clone, Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct KeySetupPlan {
    pub key_path: PathBuf,
    /// The key is there already: the run only brings it to the server.
    pub key_exists: bool,
    /// A Hetzner Storage Box: `ssh-copy-id -s` (it has no shell to append with).
    pub storage_box: bool,
    /// The commands as one would type them.
    pub commands: Vec<String>,
}

/// The sentences of the run, translated by the interface. Every one is shown as it is.
#[derive(Clone, Debug, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct KeySetupTexts {
    pub title: String,
    pub step_key: String,
    pub key_exists: String,
    pub key_explain: String,
    pub step_copy: String,
    pub copy_explain: String,
    pub step_agent: String,
    pub agent_explain: String,
    pub done: String,
    pub failed_key: String,
    pub failed_copy: String,
    pub press_enter: String,
}

/// `name` becomes part of the key's file name: `~/.ssh/filedeck_<name>`.
fn key_path(home: &Path, name: &str) -> PathBuf {
    let clean: String = name.chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '.' { c } else { '_' }).collect();
    home.join(".ssh").join(format!("filedeck_{}", if clean.is_empty() { "server".into() } else { clean }))
}

fn is_storage_box(t: &SshTarget) -> bool {
    t.hostname.ends_with(".your-storagebox.de")
}

/// The arguments of `ssh-copy-id` after `-i <key>`: the host's alias where the ssh-config knows it (its
/// port, user and ProxyJump come from there), else every part given.
fn copy_args(t: &SshTarget, alias: Option<&str>) -> Vec<String> {
    let mut out = Vec::new();
    if is_storage_box(t) {
        out.push("-s".to_owned());
    }
    match alias {
        Some(a) => out.push(a.to_owned()),
        None => {
            out.extend(["-p".to_owned(), t.port.to_string()]);
            if !t.jumps.is_empty() {
                let hops: Vec<String> = t
                    .jumps
                    .iter()
                    .map(|j| format!("{}{}:{}", if j.user.is_empty() { String::new() } else { format!("{}@", j.user) }, j.hostname, j.port))
                    .collect();
                out.extend(["-o".to_owned(), format!("ProxyJump={}", hops.join(","))]);
            }
            out.push(if t.user.is_empty() { t.hostname.clone() } else { format!("{}@{}", t.user, t.hostname) });
        }
    }
    out
}

pub fn plan(target: &SshTarget, alias: Option<&str>, name: &str, home: &Path) -> KeySetupPlan {
    let key = key_path(home, name);
    let shown = |args: &[String]| {
        args.iter()
            .map(|a| if a.chars().all(|c| c.is_ascii_alphanumeric() || "-_./@:=,~".contains(c)) { a.clone() } else { quote(a) })
            .collect::<Vec<_>>()
            .join(" ")
    };
    let k = key.to_string_lossy().into_owned();
    let mut commands = vec![
        shown(&["ssh-keygen".into(), "-t".into(), "ed25519".into(), "-f".into(), k.clone()]),
        shown(&[vec!["ssh-copy-id".to_owned(), "-i".into(), format!("{k}.pub")], copy_args(target, alias)].concat()),
        shown(&["ssh-add".into(), k]),
    ];
    let key_exists = key.is_file();
    if key_exists {
        commands.remove(0);
    }
    KeySetupPlan { key_path: key, key_exists, storage_box: is_storage_box(target), commands }
}

/// The script for `sh`. It writes `keygen`, `copy`, `agent`, `done` or `failed:<step>` into `status`.
pub fn script(target: &SshTarget, alias: Option<&str>, plan: &KeySetupPlan, texts: &KeySetupTexts, status: &Path) -> String {
    let q = quote;
    let key = plan.key_path.to_string_lossy().into_owned();
    let copy: Vec<String> = copy_args(target, alias).iter().map(|a| q(a)).collect();
    let comment = format!("filedeck@{}", alias.unwrap_or(&target.hostname));
    format!(
        r#"#!/bin/sh
# Made by FileDeck for setting up a key (D37). Removed after the run.
status={status}
mark() {{ printf '%s' "$1" > "$status"; }}
say() {{ printf '%s\n' "$1"; }}
head() {{ printf '\n\033[1m%s\033[0m\n' "$1"; }}
finish() {{ printf '\n%s ' {enter}; read -r _; rm -f "$0"; exit "$1"; }}
fail() {{ mark "failed:$1"; printf '\n\033[31m%s\033[0m\n' "$2"; finish 1; }}
clear 2>/dev/null
printf '\033[1m%s\033[0m\n' {title}
mark keygen
head {step_key}
if [ -f {key} ]; then
  say {key_exists}
else
  say {key_explain}
  say ''
  ssh-keygen -t ed25519 -f {key} -C {comment} || fail keygen {failed_key}
fi
mark copy
head {step_copy}
say {copy_explain}
say ''
ssh-copy-id -i {key_pub} {copy} || fail copy {failed_copy}
if [ -n "$SSH_AUTH_SOCK" ]; then
  mark agent
  head {step_agent}
  say {agent_explain}
  say ''
  ssh-add {key} || true
fi
mark done
printf '\n\033[32m%s\033[0m\n' {done}
finish 0
"#,
        status = q(&status.to_string_lossy()),
        enter = q(&texts.press_enter),
        title = q(&texts.title),
        step_key = q(&texts.step_key),
        key = q(&key),
        key_pub = q(&format!("{key}.pub")),
        key_exists = q(&texts.key_exists),
        key_explain = q(&texts.key_explain),
        comment = q(&comment),
        failed_key = q(&texts.failed_key),
        step_copy = q(&texts.step_copy),
        copy_explain = q(&texts.copy_explain),
        copy = copy.join(" "),
        failed_copy = q(&texts.failed_copy),
        step_agent = q(&texts.step_agent),
        agent_explain = q(&texts.agent_explain),
        done = q(&texts.done),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn target(host: &str, port: u16, user: &str) -> SshTarget {
        SshTarget::new(host, host, port, user)
    }

    #[test]
    fn storage_box_gets_sftp_mode_and_its_port() {
        let home = tempfile::tempdir().unwrap();
        let p = plan(&target("u123.your-storagebox.de", 23, "u123"), None, "box", home.path());
        assert!(p.storage_box);
        assert!(!p.key_exists);
        assert_eq!(p.commands.len(), 3);
        assert!(
            p.commands[1].contains("ssh-copy-id -i") && p.commands[1].ends_with("-s -p 23 u123@u123.your-storagebox.de"),
            "{}",
            p.commands[1]
        );
        assert!(p.key_path.ends_with(".ssh/filedeck_box"));
    }

    #[test]
    fn an_alias_is_reached_by_its_name_and_an_existing_key_is_kept() {
        let home = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(home.path().join(".ssh")).unwrap();
        std::fs::write(home.path().join(".ssh/filedeck_my_host"), "key").unwrap();
        let p = plan(&target("example.org", 22, "kai"), Some("myhost"), "my host", home.path());
        assert!(p.key_exists);
        assert_eq!(p.commands.len(), 2, "no ssh-keygen for a key that is there");
        assert!(p.commands[0].ends_with("filedeck_my_host.pub myhost"), "{}", p.commands[0]);
    }

    #[test]
    fn the_script_quotes_what_it_shows_and_marks_its_steps() {
        let home = tempfile::tempdir().unwrap();
        let t = target("example.org", 2222, "kai");
        let p = plan(&t, None, "x", home.path());
        let texts = KeySetupTexts { title: "It's \"FileDeck\"".into(), ..Default::default() };
        let s = script(&t, None, &p, &texts, &home.path().join("st"));
        assert!(s.contains(r#"'It'\''s "FileDeck"'"#), "the title quoted for sh");
        for m in ["mark keygen", "mark copy", "mark agent", "mark done", "fail copy"] {
            assert!(s.contains(m), "{m}");
        }
        assert!(s.contains("'-p' '2222' 'kai@example.org'"));
    }

    /// Runs the script with stand-ins for the ssh tools: the status file follows the steps.
    fn run(copy_exit: i32) -> (String, bool) {
        use std::os::unix::fs::PermissionsExt;
        let home = tempfile::tempdir().unwrap();
        let bin = home.path().join("bin");
        std::fs::create_dir_all(&bin).unwrap();
        std::fs::create_dir_all(home.path().join(".ssh")).unwrap();
        for (name, body) in [("ssh-keygen", "touch \"$4\""), ("ssh-copy-id", &format!("exit {copy_exit}")), ("ssh-add", "exit 0")] {
            let f = bin.join(name);
            std::fs::write(&f, format!("#!/bin/sh\n{body}\n")).unwrap();
            std::fs::set_permissions(&f, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        let t = target("example.org", 22, "kai");
        let p = plan(&t, None, "x", home.path());
        let status = home.path().join("status");
        let file = home.path().join("setup.sh");
        std::fs::write(&file, script(&t, None, &p, &KeySetupTexts::default(), &status)).unwrap();
        let path = format!("{}:{}", bin.display(), std::env::var("PATH").unwrap_or_default());
        let mut child = std::process::Command::new("sh")
            .arg(&file)
            .env("PATH", path)
            .env("SSH_AUTH_SOCK", "/nowhere")
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::null())
            .spawn()
            .unwrap();
        {
            use std::io::Write;
            child.stdin.take().unwrap().write_all(b"\n").unwrap();
        }
        child.wait().unwrap();
        (std::fs::read_to_string(&status).unwrap(), file.exists())
    }

    #[test]
    fn the_run_reports_its_steps_and_removes_itself() {
        assert_eq!(run(0), ("done".to_owned(), false));
        assert_eq!(run(1), ("failed:copy".to_owned(), false));
    }
}
