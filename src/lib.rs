//! Minecraft-Rust launcher and native performance primitives.
//!
//! The native API is isolated from Minecraft internals. A Fabric integration
//! module can call it in batches; it must not change game state unless its
//! output has been validated against the Java implementation.

mod store;

pub mod config;
pub mod installer;
pub mod native;

pub use config::{ConfigError, LauncherConfig, SavedServer, validate_server_address};
pub use installer::{FabricInstaller, InstallError, InstallResult};
pub use store::{Account, Store, StoreError};
