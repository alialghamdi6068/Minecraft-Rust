//! Downloads official Minecraft assets and a Fabric loader profile.
use std::{fs, path::{Path, PathBuf}, time::Duration};
use serde_json::{Value, json};
use sha1::{Digest, Sha1};

const MANIFEST: &str = "https://piston-meta.mojang.com/mc/game/version_manifest_v2.json";
const FABRIC_META: &str = "https://meta.fabricmc.net/v2";

#[derive(Debug, thiserror::Error)]
pub enum InstallError {
    #[error("Network error: {0}")]
    Network(#[from] reqwest::Error),
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("Invalid metadata: {0}")]
    Metadata(String),
    #[error("Download checksum mismatch: {0}")]
    Checksum(PathBuf),
    #[error("No stable Fabric loader is available for Minecraft {0}")]
    NoLoader(String),
}
#[derive(Debug, Clone)]
pub struct InstallResult {
    pub game_version: String,
    pub loader_version: String,
    pub profile_id: String,
    pub game_directory: PathBuf,
    pub downloaded_libraries: usize,
    pub downloaded_assets: usize,
}
pub struct FabricInstaller {
    client: reqwest::blocking::Client,
    root: PathBuf,
}
impl FabricInstaller {
    pub fn new(root: impl Into<PathBuf>) -> Result<Self, InstallError> {
        let client = reqwest::blocking::Client::builder()
            .timeout(Duration::from_secs(90))
            .user_agent("Minecraft-Rust/0.3 (Fabric installer)")
            .build()?;
        Ok(Self { client, root: root.into() })
    }

    pub fn install(&self, game_version: &str) -> Result<InstallResult, InstallError> {
        if game_version.is_empty() || game_version.len() > 32 ||
            !game_version.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'-' || b == b'_') {
            return Err(InstallError::Metadata("Invalid Minecraft version identifier".into()));
        }
        let manifest: Value = self.get_json(MANIFEST)?;
        let versions = manifest["versions"].as_array()
            .ok_or_else(|| InstallError::Metadata("Version manifest has no versions array".into()))?;
        let version = versions.iter().find(|v| v["id"].as_str() == Some(game_version))
            .ok_or_else(|| InstallError::Metadata(format!("Minecraft version {game_version} was not found")))?;
        let version_url = version["url"].as_str()
            .ok_or_else(|| InstallError::Metadata("Version manifest entry has no URL".into()))?;
        let game_meta: Value = self.get_json(version_url)?;
        let version_dir = self.root.join("versions").join(game_version);
        fs::create_dir_all(&version_dir)?;
        self.write_json(&version_dir.join(format!("{game_version}.json")), &game_meta)?;

        let client = game_meta["downloads"]["client"].clone();
        self.download_object(
            client["url"].as_str().ok_or_else(|| InstallError::Metadata("Client JAR URL is missing".into()))?,
            &version_dir.join(format!("{game_version}.jar")),
            client["sha1"].as_str(),
        )?;

        let mut library_count = 0;
        if let Some(libraries) = game_meta["libraries"].as_array() {
            for library in libraries {
                if !library_allowed(library) { continue; }
                if let Some(artifact) = library["downloads"]["artifact"].as_object() {
                    let path = artifact.get("path").and_then(Value::as_str)
                        .ok_or_else(|| InstallError::Metadata("Library artifact path is missing".into()))?;
                    let url = artifact.get("url").and_then(Value::as_str)
                        .ok_or_else(|| InstallError::Metadata(format!("Library URL missing for {path}")))?;
                    let destination = safe_join(&self.root.join("libraries"), path)?;
                    self.download_object(url, &destination, artifact.get("sha1").and_then(Value::as_str))?;
                    library_count += 1;
                }
            }
        }

        let index = game_meta["assetIndex"].clone();
        let index_id = index["id"].as_str()
            .ok_or_else(|| InstallError::Metadata("Asset index ID is missing".into()))?;
        let index_url = index["url"].as_str()
            .ok_or_else(|| InstallError::Metadata("Asset index URL is missing".into()))?;
        let index_path = self.root.join("assets").join("indexes").join(format!("{index_id}.json"));
        self.download_object(index_url, &index_path, index["sha1"].as_str())?;
        let asset_index: Value = serde_json::from_slice(&fs::read(&index_path)?)
            .map_err(|e| InstallError::Metadata(format!("Invalid asset index: {e}")))?;
        let objects = asset_index["objects"].as_object()
            .ok_or_else(|| InstallError::Metadata("Asset index has no objects map".into()))?;
        let mut asset_count = 0;
        for object in objects.values() {
            let hash = object["hash"].as_str()
                .ok_or_else(|| InstallError::Metadata("Asset object has no hash".into()))?;
            if hash.len() != 40 || !hash.bytes().all(|b| b.is_ascii_hexdigit()) {
                return Err(InstallError::Metadata("Invalid asset SHA-1".into()));
            }
            let relative = format!("{}/{}", &hash[..2], hash);
            let destination = self.root.join("assets").join("objects").join(&relative);
            if !destination.exists() {
                let url = format!("https://resources.download.minecraft.net/{relative}");
                self.download_object(&url, &destination, Some(hash))?;
                asset_count += 1;
            }
        }

        let loaders_url = format!("{FABRIC_META}/versions/loader/{game_version}");
        let loaders: Value = self.get_json(&loaders_url)?;
        let loader = loaders.as_array().and_then(|items| items.iter().find(|item| item["loader"]["stable"].as_bool() == Some(true)))
            .ok_or_else(|| InstallError::NoLoader(game_version.into()))?;
        let loader_version = loader["loader"]["version"].as_str()
            .ok_or_else(|| InstallError::Metadata("Fabric loader version is missing".into()))?;
        let profile_url = format!("{FABRIC_META}/versions/loader/{game_version}/{loader_version}/profile/json");
        let profile: Value = self.get_json(&profile_url)?;
        let profile_id = profile["id"].as_str()
            .ok_or_else(|| InstallError::Metadata("Fabric profile ID is missing".into()))?.to_owned();

        if let Some(libraries) = profile["libraries"].as_array() {
            for library in libraries {
                if let Some(artifact) = library["downloads"]["artifact"].as_object() {
                    let path = artifact.get("path").and_then(Value::as_str)
                        .ok_or_else(|| InstallError::Metadata("Fabric library path is missing".into()))?;
                    let url = artifact.get("url").and_then(Value::as_str)
                        .ok_or_else(|| InstallError::Metadata(format!("Fabric library URL missing for {path}")))?;
                    let destination = safe_join(&self.root.join("libraries"), path)?;
                    self.download_object(url, &destination, artifact.get("sha1").and_then(Value::as_str))?;
                    library_count += 1;
                } else if let Some(name) = library["name"].as_str() {
                    let (path, file) = maven_path(name)?;
                    let base = library["url"].as_str().unwrap_or("https://libraries.minecraft.net/");
                    let url = format!("{}{}", base.trim_end_matches('/'), format!("/{path}"));
                    let destination = safe_join(&self.root.join("libraries"), &path)?;
                    self.download_object(&url, &destination, None)?;
                    let _ = file;
                    library_count += 1;
                }
            }
        }
        let profile_dir = self.root.join("versions").join(&profile_id);
        fs::create_dir_all(&profile_dir)?;
        self.write_json(&profile_dir.join(format!("{profile_id}.json")), &profile)?;
        let marker = json!({
            "minecraft": game_version,
            "loader": loader_version,
            "profile": profile_id,
            "installed_at_unix": std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_secs()
        });
        self.write_json(&profile_dir.join("minecraft-rust-install.json"), &marker)?;

        Ok(InstallResult {
            game_version: game_version.into(),
            loader_version: loader_version.into(),
            profile_id,
            game_directory: self.root.clone(),
            downloaded_libraries: library_count,
            downloaded_assets: asset_count,
        })
    }

    fn get_json(&self, url: &str) -> Result<Value, InstallError> {
        Ok(self.client.get(url).send()?.error_for_status()?.json()?)
    }
    fn write_json(&self, path: &Path, value: &Value) -> Result<(), InstallError> {
        if let Some(parent) = path.parent() { fs::create_dir_all(parent)?; }
        let bytes = serde_json::to_vec_pretty(value)
            .map_err(|e| InstallError::Metadata(e.to_string()))?;
        atomic_write(path, &bytes)?;
        Ok(())
    }
    fn download_object(&self, url: &str, path: &Path, expected_sha1: Option<&str>) -> Result<(), InstallError> {
        if path.exists() {
            if let Some(expected) = expected_sha1 {
                let existing = fs::read(path)?;
                if sha1_hex(&existing).eq_ignore_ascii_case(expected) { return Ok(()); }
            } else if fs::metadata(path)?.len() > 0 { return Ok(()); }
        }
        let response = self.client.get(url).send()?.error_for_status()?;
        let bytes = response.bytes()?;
        if let Some(expected) = expected_sha1 {
            if !sha1_hex(&bytes).eq_ignore_ascii_case(expected) {
                return Err(InstallError::Checksum(path.to_path_buf()));
            }
        }
        if let Some(parent) = path.parent() { fs::create_dir_all(parent)?; }
        atomic_write(path, &bytes)?;
        Ok(())
    }
}
fn maven_path(name: &str) -> Result<(String, String), InstallError> {
    let parts: Vec<&str> = name.split(':').collect();
    if parts.len() < 3 || parts.len() > 4 || parts.iter().any(|part| part.is_empty()) {
        return Err(InstallError::Metadata(format!("Invalid Maven coordinate: {name}")));
    }
    let group = parts[0].replace('.', "/");
    let artifact = parts[1];
    let version = parts[2];
    let classifier = parts.get(3).map(|value| format!("-{value}")).unwrap_or_default();
    let file = format!("{artifact}-{version}{classifier}.jar");
    let path = format!("{group}/{artifact}/{version}/{file}");
    Ok((path, file))
}
fn sha1_hex(bytes: &[u8]) -> String {
    let digest = Sha1::digest(bytes);
    digest.iter().map(|b| format!("{b:02x}")).collect()
}
fn safe_join(root: &Path, relative: &str) -> Result<PathBuf, InstallError> {
    let path = Path::new(relative);
    if path.is_absolute() || path.components().any(|part| matches!(part, std::path::Component::ParentDir | std::path::Component::RootDir | std::path::Component::Prefix(_))) {
        return Err(InstallError::Metadata("Unsafe artifact path in remote metadata".into()));
    }
    Ok(root.join(path))
}
fn atomic_write(path: &Path, bytes: &[u8]) -> Result<(), std::io::Error> {
    let temp = path.with_extension(format!("{}.tmp", path.extension().and_then(|s| s.to_str()).unwrap_or("data")));
    fs::write(&temp, bytes)?;
    fs::rename(temp, path)
}
fn library_allowed(library: &Value) -> bool {
    let Some(rules) = library["rules"].as_array() else { return true; };
    let mut allowed = false;
    for rule in rules {
        let os = rule["os"]["name"].as_str();
        let matches = os.is_none_or(|name| name == "windows");
        if matches {
            allowed = rule["action"].as_str() == Some("allow");
        }
    }
    allowed
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn resolves_maven_coordinates() {
        let (path, _) = maven_path("net.fabricmc:fabric-loader:0.16.10").unwrap();
        assert_eq!(path, "net/fabricmc/fabric-loader/0.16.10/fabric-loader-0.16.10.jar");
        assert!(maven_path("broken").is_err());
    }
    #[test] fn rejects_path_traversal() {
        assert!(safe_join(Path::new("libraries"), "org/example/lib.jar").is_ok());
        assert!(safe_join(Path::new("libraries"), "../../evil.jar").is_err());
        assert!(safe_join(Path::new("libraries"), "/absolute.jar").is_err());
    }
    #[test] fn applies_windows_library_rules() {
        assert!(library_allowed(&json!({"rules":[{"action":"allow","os":{"name":"windows"}}]})));
        assert!(!library_allowed(&json!({"rules":[{"action":"allow","os":{"name":"osx"}}]})));
        assert!(!library_allowed(&json!({"rules":[{"action":"disallow","os":{"name":"windows"}}]})));
        assert!(library_allowed(&json!({})));
    }
}
