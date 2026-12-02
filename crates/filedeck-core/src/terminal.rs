//! "Terminal here": finds a terminal emulator and starts it with a shell in a folder (`ShellAt` from the
//! provider). Terminals disagree on how to be told the folder and the command, so the common ones are
//! known by name; any other gets the folder as its working directory and the command after `-e`.

use crate::error::{Error, ErrorKind, Result};
use crate::provider::ShellAt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// Tried in this order when neither the setting nor `$TERMINAL` names one.
const KNOWN: &[&str] = &[
    "x-terminal-emulator",
    "gnome-terminal",
    "ptyxis",
    "konsole",
    "xfce4-terminal",
    "kitty",
    "alacritty",
    "wezterm",
    "foot",
    "tilix",
    "terminator",
    "xterm",
];

/// Opens a terminal window. `choice`: the program from the settings (empty or `None`: find one).
pub fn launch(choice: Option<&str>, at: &ShellAt) -> Result<()> {
    let program = find(choice).ok_or_else(|| {
        Error::new(ErrorKind::NotFound, "no terminal found").hint("No terminal was found. Name one under Settings → Terminal.", &[])
    })?;
    let (program, flavour) = resolve(&program, which);
    let mut cmd = Command::new(&program);
    cmd.args(args(&flavour, at));
    if let Some(cwd) = &at.cwd {
        cmd.current_dir(cwd);
    }
    // The terminal lives on its own: no pipes to us, reaped by a thread so it leaves no zombie
    let mut child = cmd.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn().map_err(|e| {
        let name = program.to_string_lossy().into_owned();
        Error::new(ErrorKind::Io, format!("{name}: {e}")).hint("The terminal “{name}” could not be started.", &[("name", &name)])
    })?;
    std::thread::spawn(move || child.wait());
    Ok(())
}

fn find(choice: Option<&str>) -> Option<PathBuf> {
    let named = choice
        .map(str::trim)
        .filter(|c| !c.is_empty())
        .map(str::to_owned)
        .or_else(|| std::env::var("TERMINAL").ok().filter(|t| !t.is_empty()));
    match named {
        Some(name) => which(&name),
        None => KNOWN.iter().find_map(|n| which(n)),
    }
}

fn which(name: &str) -> Option<PathBuf> {
    if name.contains('/') {
        return Path::new(name).is_file().then(|| PathBuf::from(name));
    }
    std::env::split_paths(&std::env::var_os("PATH")?).map(|d| d.join(name)).find(|p| p.is_file())
}

/// The program to start and how to talk to it. A link such as `x-terminal-emulator` may lead to a
/// front script (Debian's `gnome-terminal.wrapper`) that knows only xterm's options and silently drops
/// the rest, `--` and the command with them. So a known terminal behind the link is started itself;
/// anything else gets xterm's options, which every such front understands.
fn resolve(program: &Path, which: impl Fn(&str) -> Option<PathBuf>) -> (PathBuf, String) {
    let real = flavour(program);
    let named = program.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    if named == real {
        return (program.to_owned(), real);
    }
    match KNOWN.contains(&real.as_str()).then(|| which(&real)).flatten() {
        Some(direct) => (direct, real),
        None => (program.to_owned(), "xterm".to_owned()),
    }
}

/// Which terminal it really is: `x-terminal-emulator` is a link (Debian alternatives) to one of them.
fn flavour(program: &Path) -> String {
    let real = std::fs::canonicalize(program).unwrap_or_else(|_| program.to_owned());
    let name = real.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    // gnome-terminal.wrapper is Debian's front for gnome-terminal and understands its options too
    name.split('.').next().unwrap_or_default().to_owned()
}

/// The arguments for a terminal of this flavour: where to start, and the command if there is one.
fn args(flavour: &str, at: &ShellAt) -> Vec<String> {
    let dir = at.cwd.as_ref().map(|d| d.to_string_lossy().into_owned());
    let mut out = Vec::new();
    let cmd = &at.command;
    // (option for the folder, joined with "="?, what comes before the command)
    let (dir_opt, joined, before): (Option<&str>, bool, Option<&str>) = match flavour {
        "gnome-terminal" | "ptyxis" => (Some("--working-directory"), true, Some("--")),
        "xfce4-terminal" | "terminator" => (Some("--working-directory"), true, Some("-x")),
        "konsole" => (Some("--workdir"), false, Some("-e")),
        "kitty" => (Some("--directory"), false, None),
        "alacritty" => (Some("--working-directory"), false, Some("-e")),
        "foot" => (Some("--working-directory"), true, None),
        "tilix" => (Some("--working-directory"), true, Some("-e")),
        "wezterm" => {
            out.push("start".to_owned());
            (Some("--cwd"), false, Some("--"))
        }
        // Others start in their working directory (set by `launch`)
        _ => (None, false, Some("-e")),
    };
    if let (Some(opt), Some(dir)) = (dir_opt, &dir) {
        if joined {
            out.push(format!("{opt}={dir}"));
        } else {
            out.extend([opt.to_owned(), dir.clone()]);
        }
    }
    if !cmd.is_empty() {
        if flavour == "tilix" {
            // tilix takes the command as one string
            out.extend(["-e".to_owned(), cmd.iter().map(|a| shell_quote(a)).collect::<Vec<_>>().join(" ")]);
        } else {
            out.extend(before.map(str::to_owned));
            out.extend(cmd.iter().cloned());
        }
    }
    out
}

fn shell_quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', "'\\''"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(dir: Option<&str>, cmd: &[&str]) -> ShellAt {
        ShellAt { cwd: dir.map(PathBuf::from), command: cmd.iter().map(|s| s.to_string()).collect() }
    }

    #[test]
    fn arguments_per_terminal() {
        let local = at(Some("/home/kai/a b"), &[]);
        assert_eq!(args("gnome-terminal", &local), ["--working-directory=/home/kai/a b"]);
        assert_eq!(args("konsole", &local), ["--workdir", "/home/kai/a b"]);
        assert_eq!(args("xterm", &local), Vec::<String>::new());
        let ssh = at(None, &["ssh", "-t", "box", "exec sh -c 'x'"]);
        assert_eq!(args("gnome-terminal", &ssh), ["--", "ssh", "-t", "box", "exec sh -c 'x'"]);
        assert_eq!(args("kitty", &ssh), ["ssh", "-t", "box", "exec sh -c 'x'"]);
        assert_eq!(args("wezterm", &ssh), ["start", "--", "ssh", "-t", "box", "exec sh -c 'x'"]);
        assert_eq!(args("xterm", &ssh), ["-e", "ssh", "-t", "box", "exec sh -c 'x'"]);
        assert_eq!(args("tilix", &ssh), ["-e", "'ssh' '-t' 'box' 'exec sh -c '\\''x'\\'''"]);
    }

    #[test]
    fn a_front_script_is_bypassed_or_spoken_to_like_xterm() {
        let tmp = tempfile::tempdir().unwrap();
        let wrapper = tmp.path().join("gnome-terminal.wrapper");
        std::fs::write(&wrapper, "").unwrap();
        let link = tmp.path().join("x-terminal-emulator");
        std::os::unix::fs::symlink(&wrapper, &link).unwrap();
        let real = tmp.path().join("gnome-terminal");
        let found = real.clone();
        // gnome-terminal itself is there: start it, with its own options
        assert_eq!(resolve(&link, |n| (n == "gnome-terminal").then(|| found.clone())), (real, "gnome-terminal".to_owned()));
        // it is not: the front gets xterm's -e
        assert_eq!(resolve(&link, |_| None), (link.clone(), "xterm".to_owned()));
        // a terminal named directly stays as it is
        let kitty = tmp.path().join("kitty");
        std::fs::write(&kitty, "").unwrap();
        assert_eq!(resolve(&kitty, |_| None), (kitty.clone(), "kitty".to_owned()));
    }

    #[test]
    fn flavour_follows_links() {
        let tmp = tempfile::tempdir().unwrap();
        let real = tmp.path().join("gnome-terminal.wrapper");
        std::fs::write(&real, "").unwrap();
        let link = tmp.path().join("x-terminal-emulator");
        std::os::unix::fs::symlink(&real, &link).unwrap();
        assert_eq!(flavour(&link), "gnome-terminal");
    }
}
