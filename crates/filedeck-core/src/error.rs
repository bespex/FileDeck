//! One error type for every provider. Besides the technical message it carries a hint: the next step
//! for the user, as a translatable text with values (AGENTS.md, "Sprache"). Only the provider knows the
//! cause, so it sets the hint.

use serde::Serialize;
use std::collections::BTreeMap;
use std::fmt;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum ErrorKind {
    NotFound,
    AlreadyExists,
    InvalidName,
    PermissionDenied,
    AuthRequired,
    HostKeyUnknown,
    HostKeyChanged,
    Unreachable,
    Timeout,
    Cancelled,
    Unsupported,
    NotTransferable,
    NoSpace,
    Protocol,
    Io,
}

/// The next step for the user: an English text that is also the key into the German dictionary,
/// with `{name}` placeholders filled from `params`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Hint {
    pub key: String,
    pub params: BTreeMap<String, String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Error {
    pub kind: ErrorKind,
    /// Technical detail (from the library or the server), shown on demand, not translated.
    pub message: String,
    pub hint: Option<Hint>,
}

pub type Result<T> = std::result::Result<T, Error>;

impl Error {
    pub fn new(kind: ErrorKind, message: impl Into<String>) -> Self {
        Self { kind, message: message.into(), hint: None }
    }

    pub fn hint(mut self, key: &str, params: &[(&str, &str)]) -> Self {
        self.hint = Some(Hint { key: key.to_owned(), params: params.iter().map(|(k, v)| ((*k).to_owned(), (*v).to_owned())).collect() });
        self
    }

    pub fn cancelled() -> Self {
        Self::new(ErrorKind::Cancelled, "cancelled")
    }

    pub fn unsupported(what: &str) -> Self {
        Self::new(ErrorKind::Unsupported, format!("{what} is not supported by this source"))
    }

    pub fn is(&self, kind: ErrorKind) -> bool {
        self.kind == kind
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:?}: {}", self.kind, self.message)
    }
}

impl std::error::Error for Error {}

impl From<std::io::Error> for Error {
    fn from(e: std::io::Error) -> Self {
        use std::io::ErrorKind as K;
        // EXDEV: a rename across file systems; the caller copies instead
        if e.raw_os_error() == Some(18) {
            return Self::new(ErrorKind::Unsupported, e.to_string());
        }
        let kind = match e.kind() {
            K::NotFound => ErrorKind::NotFound,
            K::PermissionDenied => ErrorKind::PermissionDenied,
            K::AlreadyExists => ErrorKind::AlreadyExists,
            K::TimedOut => ErrorKind::Timeout,
            K::StorageFull => ErrorKind::NoSpace,
            K::ConnectionRefused | K::ConnectionReset | K::ConnectionAborted | K::HostUnreachable | K::NetworkUnreachable => {
                ErrorKind::Unreachable
            }
            _ => ErrorKind::Io,
        };
        Self::new(kind, e.to_string())
    }
}
