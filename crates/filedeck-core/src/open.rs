//! A provider for every source in the source bar, made on first use and kept (one SSH connection per host,
//! one Proton CLI per account). Settings that change how a source is reached (D7, "Allow shell
//! commands") take effect after `forget`.

use crate::ask::Asker;
use crate::error::{Error, ErrorKind, Result};
use crate::model::SourceId;
use crate::provider::StorageProvider;
use crate::provider::local::LocalProvider;
use crate::provider::proton::ProtonProvider;
use crate::provider::rclone::{RcloneProvider, rcd::Rcd};
use crate::provider::sftp::SftpProvider;
use crate::secrets::SecretCache;
use crate::sources::{Origin, Registry};
use async_trait::async_trait;
use std::collections::HashMap;
use std::sync::Arc;

/// Where the transfer engine gets its providers from; tests give their own.
#[async_trait]
pub trait ProviderSource: Send + Sync {
    async fn provider(&self, id: &SourceId) -> Result<Arc<dyn StorageProvider>>;
}

pub struct Providers {
    registry: Arc<Registry>,
    asker: Arc<dyn Asker>,
    secrets: Arc<SecretCache>,
    open: tokio::sync::Mutex<HashMap<SourceId, Arc<dyn StorageProvider>>>,
    /// One rclone daemon for all rclone sources, made on first use.
    rcd: std::sync::OnceLock<Arc<Rcd>>,
}

/// The local folder of opened remote files, as a source for the upload back (D16).
pub const OPENED: &str = "local:opened";

/// Any local path, for files that come from another program (dropped or pasted, M9). Local locators
/// are absolute paths, so one provider rooted at `/` reaches all of them; it is not in the source bar.
pub const SYSTEM: &str = "local:system";

impl Providers {
    /// `opened`: the folder of opened remote files, reachable as source `local:opened`.
    pub fn new(registry: Arc<Registry>, asker: Arc<dyn Asker>, secrets: Arc<SecretCache>, opened: std::path::PathBuf) -> Self {
        let mut open: HashMap<SourceId, Arc<dyn StorageProvider>> = HashMap::new();
        let id = SourceId::new(OPENED);
        open.insert(id.clone(), Arc::new(LocalProvider::new(id, opened)));
        let id = SourceId::new(SYSTEM);
        open.insert(id.clone(), Arc::new(LocalProvider::new(id, "/")));
        Self { registry, asker, secrets, open: tokio::sync::Mutex::new(open), rcd: std::sync::OnceLock::new() }
    }

    /// The next use makes the provider anew (after a change of its settings).
    pub async fn forget(&self, id: &SourceId) {
        if let Some(p) = self.open.lock().await.remove(id) {
            p.disconnect().await;
        }
    }

    /// The providers made so far, e.g. to follow their status.
    pub async fn opened(&self) -> Vec<Arc<dyn StorageProvider>> {
        self.open.lock().await.values().cloned().collect()
    }
}

#[async_trait]
impl ProviderSource for Providers {
    async fn provider(&self, id: &SourceId) -> Result<Arc<dyn StorageProvider>> {
        let mut open = self.open.lock().await;
        if let Some(p) = open.get(id) {
            return Ok(p.clone());
        }
        let info = self.registry.list().into_iter().find(|s| s.id == *id).ok_or_else(|| {
            Error::new(ErrorKind::NotFound, format!("no source {id}")).hint("This source is not in the source bar any more.", &[])
        })?;
        let p: Arc<dyn StorageProvider> = match info.origin {
            Origin::Place { path, .. } => Arc::new(LocalProvider::new(id.clone(), path)),
            Origin::SshHost { .. } | Origin::OwnServer { .. } => {
                let (spec, options) = self.registry.target(id).await?;
                Arc::new(SftpProvider::new(id.clone(), spec, options, self.asker.clone(), self.secrets.clone()))
            }
            Origin::Cloud { cli } => Arc::new(ProtonProvider::new(id.clone(), cli.into())),
            Origin::Rclone { remote, kind } => {
                let (bin, config) = self
                    .registry
                    .rclone()
                    .ok_or_else(|| Error::new(ErrorKind::NotFound, "rclone not found").hint("rclone is not installed any more.", &[]))?;
                let rcd = self.rcd.get_or_init(|| Arc::new(Rcd::new(bin, config, &self.registry.paths().runtime_dir))).clone();
                Arc::new(RcloneProvider::new(id.clone(), remote, kind, rcd))
            }
            Origin::Gone => {
                return Err(Error::new(ErrorKind::NotFound, format!("{id} left ~/.ssh/config"))
                    .hint("This server is not in ~/.ssh/config any more.", &[]));
            }
        };
        open.insert(id.clone(), p.clone());
        Ok(p)
    }
}
