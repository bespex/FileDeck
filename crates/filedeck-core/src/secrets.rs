//! Passwords and passphrases while the program runs (D5): only in memory, zeroed when dropped, never
//! written and never logged. So a reconnect after standby needs no question.

use secrecy::{ExposeSecret, SecretString};
use std::collections::HashMap;
use std::sync::Mutex;

#[derive(Default)]
pub struct SecretCache {
    map: Mutex<HashMap<String, SecretString>>,
}

impl SecretCache {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn password_key(user: &str, host: &str, port: u16) -> String {
        format!("pw:{user}@{host}:{port}")
    }

    pub fn passphrase_key(path: &str) -> String {
        format!("pp:{path}")
    }

    pub fn get(&self, key: &str) -> Option<SecretString> {
        let map = self.map.lock().unwrap_or_else(|p| p.into_inner());
        map.get(key).map(|s| SecretString::from(s.expose_secret().to_owned()))
    }

    pub fn put(&self, key: String, secret: SecretString) {
        self.map.lock().unwrap_or_else(|p| p.into_inner()).insert(key, secret);
    }

    pub fn forget(&self, key: &str) {
        self.map.lock().unwrap_or_else(|p| p.into_inner()).remove(key);
    }

    /// Forgets everything, e.g. on "Passwort nicht merken".
    pub fn clear(&self) {
        self.map.lock().unwrap_or_else(|p| p.into_inner()).clear();
    }
}
