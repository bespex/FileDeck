//! Lists the home folder of a host from ~/.ssh/config, read-only: `cargo run -p filedeck-core
//! --example list_host -- <alias>`. Prints only counts. Every question is answered with "no", so
//! known_hosts stays as it is and no password is sent.

use async_trait::async_trait;
use filedeck_core::SourceId;
use filedeck_core::ask::{Answer, Asker, Question};
use filedeck_core::provider::StorageProvider;
use filedeck_core::provider::sftp::{SftpOptions, SftpProvider, TargetSpec};
use futures::StreamExt;
use std::sync::Arc;

struct No;

#[async_trait]
impl Asker for No {
    async fn ask(&self, q: Question) -> Answer {
        eprintln!("question (answered no): {}", serde_json::to_value(&q).unwrap()["kind"]);
        Answer::Cancel
    }
}

#[tokio::main]
async fn main() {
    let alias = std::env::args().nth(1).expect("host alias");
    let p = SftpProvider::new(
        SourceId::new(format!("ssh:{alias}")),
        TargetSpec::Alias(alias),
        SftpOptions::default(),
        Arc::new(No),
        Arc::default(),
    );
    let started = std::time::Instant::now();
    let root = match p.root().await {
        Ok(r) => r,
        Err(e) => {
            println!("error: {:?} – hint: {:?}", e.kind, e.hint.map(|h| h.key));
            return;
        }
    };
    let connected = started.elapsed();
    let mut entries = 0;
    let mut batches = p.list(&root);
    while let Some(b) = batches.next().await {
        entries += b.expect("listing").len();
    }
    println!("connected in {connected:?}, {entries} entries in the home folder, listed after {:?}", started.elapsed());
}
