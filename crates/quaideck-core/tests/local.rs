//! The local provider against the contract.

use quaideck_core::provider::local::LocalProvider;
use quaideck_core::{Locator, SourceId};

#[tokio::test]
async fn local_passes_the_contract() {
    let area = tempfile::tempdir().unwrap();
    let scratch = tempfile::tempdir().unwrap();
    let p = LocalProvider::new(SourceId::new("local:test"), area.path());
    quaideck_core::contract::run(&p, &Locator::new(area.path().to_string_lossy()), scratch.path()).await;
}
