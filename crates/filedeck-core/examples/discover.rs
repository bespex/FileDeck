//! What FileDeck finds on this machine, read-only: sources, the reachability test (TCP only) and the
//! key check per server. Writes nothing (no sources.toml, no seen.json, no known_hosts).
//! `cargo run -p filedeck-core --example discover`

use filedeck_core::paths::Paths;
use filedeck_core::provider::sftp::{SshTarget, TargetSpec, keys};
use filedeck_core::sources::{Group, Registry};

#[tokio::main]
async fn main() {
    let r = Registry::new(Paths::from_env());
    for s in r.list() {
        println!("{:<7} {:<40} {}", format!("{:?}", s.group), s.id.0, if s.new { "new" } else { "" });
    }
    println!("\nreachability (TCP, 3 s):");
    r.reachability(|id, reach| println!("  {:<30} {:?}", id.0, reach)).await;
    println!("\nkeys:");
    for s in r.list().into_iter().filter(|s| s.group == Group::Server) {
        let Ok((TargetSpec::Alias(a), _)) = r.target(&s.id).await else { continue };
        let Ok(t) = SshTarget::resolve(&a).await else { continue };
        let k = keys::check(&t).await;
        println!(
            "  {:<30} agent {:?} ({} keys), login {:?}, known {}, hints {}",
            s.id.0,
            k.agent,
            k.agent_keys,
            k.login,
            k.host_known,
            k.hints.len()
        );
    }
}
