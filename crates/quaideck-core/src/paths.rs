//! Where QuaiDeck and the tools it reads keep their files. Passed around instead of read from the
//! environment everywhere, so tests run against a temporary home and never touch the real one.

use std::path::PathBuf;

#[derive(Clone, Debug)]
pub struct Paths {
    pub home: PathBuf,
    /// ~/.ssh/config
    pub ssh_config: PathBuf,
    /// ~/.config (XDG_CONFIG_HOME)
    pub config_home: PathBuf,
    /// ~/.config/quaideck
    pub config_dir: PathBuf,
    /// ~/.local/state/quaideck
    pub state_dir: PathBuf,
    /// ~/.cache/quaideck: the bridge (D9) and opened remote files (D16)
    pub cache_dir: PathBuf,
    /// /proc/self/mountinfo
    pub mountinfo: PathBuf,
}

fn xdg(var: &str, home: &std::path::Path, fallback: &str) -> PathBuf {
    std::env::var_os(var).map(PathBuf::from).filter(|p| p.is_absolute()).unwrap_or_else(|| home.join(fallback))
}

impl Paths {
    pub fn from_env() -> Self {
        let home = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("/"));
        let config_home = xdg("XDG_CONFIG_HOME", &home, ".config");
        let state_home = xdg("XDG_STATE_HOME", &home, ".local/state");
        let cache_home = xdg("XDG_CACHE_HOME", &home, ".cache");
        Self {
            cache_dir: cache_home.join("quaideck"),
            ssh_config: home.join(".ssh/config"),
            config_dir: config_home.join("quaideck"),
            state_dir: state_home.join("quaideck"),
            config_home,
            mountinfo: PathBuf::from("/proc/self/mountinfo"),
            home,
        }
    }

    /// Everything below `home`, for tests.
    pub fn under(home: impl Into<PathBuf>) -> Self {
        let home = home.into();
        Self {
            ssh_config: home.join(".ssh/config"),
            config_home: home.join(".config"),
            config_dir: home.join(".config/quaideck"),
            state_dir: home.join(".local/state/quaideck"),
            cache_dir: home.join(".cache/quaideck"),
            mountinfo: home.join("mountinfo"),
            home,
        }
    }

    pub fn sources_file(&self) -> PathBuf {
        self.config_dir.join("sources.toml")
    }

    pub fn bridge_dir(&self) -> PathBuf {
        self.cache_dir.join("bridge")
    }

    pub fn open_dir(&self) -> PathBuf {
        self.cache_dir.join("open")
    }

    pub fn seen_file(&self) -> PathBuf {
        self.state_dir.join("seen.json")
    }
}
