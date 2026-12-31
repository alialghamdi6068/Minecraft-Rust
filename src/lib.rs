//! Persistent local identity storage for Minecraft-Rust.
//!
//! This module stores launcher-local credentials only. It does not authenticate
//! with Mojang/Microsoft and does not grant access to online-mode servers.

mod store;
pub mod config;
pub use config::{LauncherConfig, SavedServer, ConfigError, validate_server_address};\npub mod config;\npub use config::{LauncherConfig, SavedServer, ConfigError, validate_server_address};

pub use store::{Account, Store, StoreError};
