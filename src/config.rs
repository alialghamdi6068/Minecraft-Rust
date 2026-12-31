//! Persistent launcher configuration and saved server profiles.
use std::{fs, io, path::PathBuf};
use directories::ProjectDirs;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SavedServer {
    pub name: String,
    pub address: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct LauncherConfig {
    pub selected_version: String,
    pub java_path: String,
    pub min_memory_mb: u32,
    pub max_memory_mb: u32,
    pub show_hints: bool,
    pub servers: Vec<SavedServer>,
}
impl Default for LauncherConfig {
    fn default() -> Self {
        Self {
            selected_version: String::new(),
            java_path: String::new(),
            min_memory_mb: 1024,
            max_memory_mb: 4096,
            show_hints: true,
            servers: Vec::new(),
        }
    }
}
#[derive(Debug, thiserror::Error)]
pub enum ConfigError {
    #[error("I/O error: {0}")]
    Io(#[from] io::Error),
    #[error("Invalid configuration: {0}")]
    Json(#[from] serde_json::Error),
    #[error("Application data directory is unavailable")]
    MissingDirectory,
}
impl LauncherConfig {
    pub fn game_directory() -> Result<PathBuf, ConfigError> {
        let dirs = ProjectDirs::from("dev", "Ali", "Minecraft-Rust").ok_or(ConfigError::MissingDirectory)?;
        Ok(dirs.data_dir().join("game"))
    }
    pub fn path() -> Result<PathBuf, ConfigError> {
        let dirs = ProjectDirs::from("dev", "Ali", "Minecraft-Rust")
            .ok_or(ConfigError::MissingDirectory)?;
        Ok(dirs.config_dir().join("launcher.json"))
    }
    pub fn load() -> Result<Self, ConfigError> {
        let path = Self::path()?;
        if !path.exists() { return Ok(Self::default()); }
        let bytes = fs::read(path)?;
        Ok(serde_json::from_slice(&bytes)?)
    }
    pub fn save(&self) -> Result<(), ConfigError> {
        let path = Self::path()?;
        let parent = path.parent().ok_or(ConfigError::MissingDirectory)?;
        fs::create_dir_all(parent)?;
        let temp = path.with_extension("json.tmp");
        let bytes = serde_json::to_vec_pretty(self)?;
        fs::write(&temp, bytes)?;
        fs::rename(&temp, &path)?;
        Ok(())
    }
    pub fn validate(&self) -> Result<(), &'static str> {
        if !(512..=32768).contains(&self.min_memory_mb) { return Err("Minimum memory must be 512–32768 MB"); }
        if !(512..=32768).contains(&self.max_memory_mb) { return Err("Maximum memory must be 512–32768 MB"); }
        if self.min_memory_mb > self.max_memory_mb { return Err("Minimum memory cannot exceed maximum memory"); }
        if self.servers.len() > 100 { return Err("At most 100 saved servers are supported"); }
        for server in &self.servers {
            if server.name.trim().is_empty() || server.name.len() > 48 { return Err("Server name must be 1–48 characters"); }
            validate_server_address(&server.address)?;
        }
        Ok(())
    }
}
pub fn validate_server_address(value: &str) -> Result<(), &'static str> {
    let value = value.trim();
    if value.is_empty() || value.len() > 255 || value.chars().any(|ch| matches!(ch, '/' | '\\' | ' ')) {
        return Err("Enter a host name or IP address, optionally followed by :port");
    }
    let (host, port) = match value.rsplit_once(':') {
        Some((host, port)) if !host.contains(':') => (host, Some(port)),
        _ => (value, None),
    };
    if host.is_empty() || host.starts_with('.') || host.ends_with('.') { return Err("Invalid server host"); }
    if let Some(port) = port {
        let number: u16 = port.parse().map_err(|_| "Port must be between 1 and 65535")?;
        if number == 0 { return Err("Port must be between 1 and 65535"); }
    }
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn server_addresses_are_validated() {
        assert!(validate_server_address("play.example.net").is_ok());
        assert!(validate_server_address("127.0.0.1:25565").is_ok());
        assert!(validate_server_address("bad host").is_err());
        assert!(validate_server_address("example.net:0").is_err());
        assert!(validate_server_address("example.net:abc").is_err());
    }
    #[test] fn defaults_are_safe() {
        let config = LauncherConfig::default();
        assert_eq!(config.min_memory_mb, 1024);
        assert_eq!(config.max_memory_mb, 4096);
        assert!(config.validate().is_ok());
    }
}
