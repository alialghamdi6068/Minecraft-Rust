//! Minecraft-Rust launcher and native performance primitives.
 //!
 //! The native API is deliberately isolated from Minecraft internals. A Fabric
 //! integration module can call it in batches; it must never change game state
 //! unless the result has been validated against the Java implementation.

mod store;
pub mod config;
pub mod installer;
pub mod native;
pub use installer::{FabricInstaller, InstallError, InstallResult};
pub use config::{LauncherConfig, SavedServer, ConfigError, validate_server_address};
pub use store::{Account, Store, StoreError};
