//! Questions to the user (docs/architektur.md, section 5): host key, password, passphrase,
//! keyboard-interactive. A provider asks and waits; only the operation that asked waits, everything
//! else goes on. `AskHub` hands the questions to the interface and the answers back.

use async_trait::async_trait;
use secrecy::SecretString;
use serde::Serialize;
use std::collections::HashMap;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use tokio::sync::oneshot;

use crate::model::SourceId;

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PromptText {
    pub text: String,
    /// Whether the answer may be shown while typing (a user name), or not (a code, a password).
    pub echo: bool,
}

#[derive(Clone, Debug, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Question {
    /// The server's key is not in known_hosts yet: trust it?
    #[serde(rename_all = "camelCase")]
    HostKey { source: SourceId, host: String, port: u16, algorithm: String, fingerprint: String },
    #[serde(rename_all = "camelCase")]
    Password { source: SourceId, user: String, host: String, retry: bool },
    #[serde(rename_all = "camelCase")]
    Passphrase { source: SourceId, key_path: String, retry: bool },
    /// The server asks its own questions, typically a 2FA code.
    #[serde(rename_all = "camelCase")]
    KeyboardInteractive {
        source: SourceId,
        user: String,
        host: String,
        name: String,
        instructions: String,
        prompts: Vec<PromptText>,
        retry: bool,
    },
    /// A transfer finds the name taken at the target.
    #[serde(rename_all = "camelCase")]
    Conflict {
        job: u64,
        name: String,
        /// Where, for the dialog: the target's source and folder.
        target_source: SourceId,
        target_dir: String,
        is_dir: bool,
        new_size: Option<u64>,
        new_modified: Option<chrono::DateTime<chrono::Utc>>,
        old_size: Option<u64>,
        old_modified: Option<chrono::DateTime<chrono::Utc>>,
        /// How many conflicts may still come in this job (for "for all").
        more: usize,
    },
}

/// What to do with a name that is taken at the target (D3, docs/gestaltung.md, conflict dialog).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Resolution {
    Overwrite,
    Skip,
    /// Keep both: the new one gets the first free name "name (2).ext".
    KeepBoth,
}

#[derive(Debug)]
pub enum Answer {
    Yes,
    No,
    Secret(SecretString),
    Responses(Vec<SecretString>),
    /// The answer to `Question::Conflict`; `for_all`: the same for every further conflict of the job.
    Resolve {
        resolution: Resolution,
        for_all: bool,
    },
    /// Closed without an answer: the operation stops with `Cancelled`.
    Cancel,
}

#[async_trait]
pub trait Asker: Send + Sync {
    async fn ask(&self, question: Question) -> Answer;
}

/// What the interface gets: answer it with `AskHub::answer(id, …)`.
#[derive(Clone, Debug, Serialize)]
pub struct AskRequest {
    pub id: u64,
    pub question: Question,
}

type Emit = Box<dyn Fn(AskRequest) + Send + Sync>;

pub struct AskHub {
    next: AtomicU64,
    pending: Mutex<HashMap<u64, oneshot::Sender<Answer>>>,
    emit: Emit,
}

impl AskHub {
    pub fn new(emit: impl Fn(AskRequest) + Send + Sync + 'static) -> Self {
        Self { next: AtomicU64::new(1), pending: Mutex::new(HashMap::new()), emit: Box::new(emit) }
    }

    /// Gives the answer to question `id`; false if nobody waits for it any more.
    pub fn answer(&self, id: u64, answer: Answer) -> bool {
        let sender = self.pending.lock().unwrap_or_else(|p| p.into_inner()).remove(&id);
        sender.is_some_and(|s| s.send(answer).is_ok())
    }

    /// Questions still open, e.g. for a window opened later.
    pub fn open_ids(&self) -> Vec<u64> {
        self.pending.lock().unwrap_or_else(|p| p.into_inner()).keys().copied().collect()
    }
}

#[async_trait]
impl Asker for AskHub {
    async fn ask(&self, question: Question) -> Answer {
        let id = self.next.fetch_add(1, Ordering::Relaxed);
        let (tx, rx) = oneshot::channel();
        self.pending.lock().unwrap_or_else(|p| p.into_inner()).insert(id, tx);
        (self.emit)(AskRequest { id, question });
        rx.await.unwrap_or(Answer::Cancel)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    #[tokio::test]
    async fn hub_round_trip() {
        let seen = Arc::new(Mutex::new(Vec::new()));
        let seen2 = seen.clone();
        let hub = Arc::new(AskHub::new(move |r| seen2.lock().unwrap().push(r.id)));
        let asking = {
            let hub = hub.clone();
            tokio::spawn(async move {
                hub.ask(Question::Password { source: SourceId::new("ssh:x"), user: "u".into(), host: "h".into(), retry: false }).await
            })
        };
        while seen.lock().unwrap().is_empty() {
            tokio::task::yield_now().await;
        }
        let id = seen.lock().unwrap()[0];
        assert!(hub.answer(id, Answer::Yes));
        assert!(matches!(asking.await.unwrap(), Answer::Yes));
        assert!(!hub.answer(id, Answer::Yes), "answered twice");
    }
}
