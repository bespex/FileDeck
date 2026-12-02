//! Finding sources without asking (docs/einrichtung.md, section 1): hosts in ~/.ssh/config, local
//! places, mounted drives. Everything here reads files only; no network.

pub mod local;
pub mod rclone;
pub mod reach;
pub mod ssh_config;
pub mod ssh_input;
