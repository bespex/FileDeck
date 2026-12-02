//! The cheap test at start (D10): does anything answer on the port? A TCP connection only, no SSH
//! session, at most four at once, three seconds each.

use futures::StreamExt;
use serde::Serialize;
use std::time::Duration;

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "state", rename_all = "camelCase")]
pub enum Reach {
    Reachable,
    Unreachable {
        reason: String,
    },
    /// Behind a ProxyJump: not reachable directly, not tested.
    Skipped,
}

pub struct Probe {
    pub key: String,
    pub host: String,
    pub port: u16,
    pub via_jump: bool,
}

pub const PARALLEL: usize = 4;
pub const TIMEOUT: Duration = Duration::from_secs(3);

pub async fn reach(host: &str, port: u16, timeout: Duration) -> Reach {
    match tokio::time::timeout(timeout, tokio::net::TcpStream::connect((host, port))).await {
        Ok(Ok(_)) => Reach::Reachable,
        Ok(Err(e)) => Reach::Unreachable { reason: e.to_string() },
        Err(_) => Reach::Unreachable { reason: "timeout".into() },
    }
}

/// Tests every probe, reporting each result as it comes (the source bar's dots fill one by one).
pub async fn reach_all(probes: Vec<Probe>, timeout: Duration, mut report: impl FnMut(String, Reach)) {
    let mut results = futures::stream::iter(probes)
        .map(|p| async move {
            let r = if p.via_jump { Reach::Skipped } else { reach(&p.host, p.port, timeout).await };
            (p.key, r)
        })
        .buffer_unordered(PARALLEL);
    while let Some((key, r)) = results.next().await {
        report(key, r);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn reachable_refused_skipped() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let open = listener.local_addr().unwrap().port();
        let closed = {
            let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
            l.local_addr().unwrap().port()
        };
        let probes = vec![
            Probe { key: "a".into(), host: "127.0.0.1".into(), port: open, via_jump: false },
            Probe { key: "b".into(), host: "127.0.0.1".into(), port: closed, via_jump: false },
            Probe { key: "c".into(), host: "hidden".into(), port: 22, via_jump: true },
        ];
        let mut got = Vec::new();
        reach_all(probes, Duration::from_secs(2), |k, r| got.push((k, r))).await;
        got.sort_by(|a, b| a.0.cmp(&b.0));
        assert_eq!(got[0].1, Reach::Reachable);
        assert!(matches!(got[1].1, Reach::Unreachable { .. }));
        assert_eq!(got[2].1, Reach::Skipped);
    }
}
