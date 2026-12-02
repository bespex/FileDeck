//! FileDeck's core: the storage providers behind one interface, the questions they ask the user and
//! the secrets kept while the program runs. No Tauri in here, so everything can be tested on its own
//! (docs/architektur.md).

pub mod ask;
pub mod config;
pub mod discovery;
pub mod error;
pub mod model;
pub mod open;
pub mod opened;
pub mod paths;
pub mod provider;
pub mod secrets;
pub mod sources;
pub mod stats;
pub mod terminal;
pub mod transfer;

#[cfg(feature = "contract")]
pub mod contract;

pub use error::{Error, ErrorKind, Hint, Result};
pub use model::*;
