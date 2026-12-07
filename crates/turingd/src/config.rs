use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Config {
    #[serde(default)]
    pub server: ServerConfig,
    #[serde(default)]
    pub display: DisplayConfig,
    #[serde(default)]
    pub health: HealthConfig,
    #[serde(default)]
    pub storage: StorageConfig,
    #[serde(default = "default_sources")]
    pub source: Vec<SourceConfig>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ServerConfig {
    #[serde(default = "default_port")]
    pub port: u16,
    #[serde(default = "default_true")]
    pub bind_tailnet: bool,
    #[serde(default)]
    pub tls_cert: Option<PathBuf>,
    #[serde(default)]
    pub tls_key: Option<PathBuf>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DisplayConfig {
    #[serde(default = "default_timezone")]
    pub timezone: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HealthConfig {
    #[serde(default = "default_stall_amber")]
    pub stall_amber_secs: u64,
    #[serde(default = "default_stall_red")]
    pub stall_red_secs: u64,
    #[serde(default = "default_scoring_stall_amber")]
    pub scoring_stall_amber_secs: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StorageConfig {
    #[serde(default)]
    pub state_dir: Option<PathBuf>,
    #[serde(default)]
    pub cache_dir: Option<PathBuf>,
    #[serde(default = "default_mp4_cap")]
    pub mp4_cache_max_bytes: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SourceConfig {
    pub adapter: String,
    pub root: PathBuf,
}

fn default_port() -> u16 {
    7878
}
fn default_true() -> bool {
    true
}
fn default_timezone() -> String {
    "America/Chicago".to_string()
}
fn default_stall_amber() -> u64 {
    360
}
fn default_stall_red() -> u64 {
    900
}
fn default_scoring_stall_amber() -> u64 {
    600
}
fn default_mp4_cap() -> u64 {
    2 * 1024 * 1024 * 1024 // 2 GB
}
fn default_sources() -> Vec<SourceConfig> {
    vec![SourceConfig {
        adapter: "world_models".to_string(),
        root: PathBuf::from("/home/owen/code/research/world-models"),
    }]
}

impl Default for ServerConfig {
    fn default() -> Self {
        Self {
            port: default_port(),
            bind_tailnet: true,
            tls_cert: None,
            tls_key: None,
        }
    }
}

impl Default for DisplayConfig {
    fn default() -> Self {
        Self {
            timezone: default_timezone(),
        }
    }
}

impl Default for HealthConfig {
    fn default() -> Self {
        Self {
            stall_amber_secs: default_stall_amber(),
            stall_red_secs: default_stall_red(),
            scoring_stall_amber_secs: default_scoring_stall_amber(),
        }
    }
}

impl Default for StorageConfig {
    fn default() -> Self {
        Self {
            state_dir: None,
            cache_dir: None,
            mp4_cache_max_bytes: default_mp4_cap(),
        }
    }
}

impl Default for Config {
    fn default() -> Self {
        Self {
            server: ServerConfig::default(),
            display: DisplayConfig::default(),
            health: HealthConfig::default(),
            storage: StorageConfig::default(),
            source: default_sources(),
        }
    }
}

pub fn home_dir() -> PathBuf {
    std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/tmp"))
}

/// `~/.config/turing/turingd.toml`. Falls back to the Run Viewer's old
/// `~/.config/runviewer/config.toml` when only that one exists.
pub fn default_config_path() -> PathBuf {
    let new = home_dir().join(".config/turing/turingd.toml");
    let old = home_dir().join(".config/runviewer/config.toml");
    if !new.exists() && old.exists() { old } else { new }
}

impl Config {
    pub fn state_dir(&self) -> PathBuf {
        self.storage
            .state_dir
            .clone()
            .unwrap_or_else(|| home_dir().join(".local/state/turing"))
    }

    pub fn mp4_cache_dir(&self) -> PathBuf {
        self.storage
            .cache_dir
            .clone()
            .unwrap_or_else(|| home_dir().join(".cache/turing/mp4"))
    }

    pub fn load_or_create(path_override: Option<&Path>) -> Result<Self, String> {
        let path = path_override
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("TURINGD_CONFIG").map(PathBuf::from))
            .or_else(|| std::env::var_os("RUNVIEWER_CONFIG").map(PathBuf::from))
            .unwrap_or_else(default_config_path);

        if path.is_file() {
            let text = fs::read_to_string(&path)
                .map_err(|e| format!("failed to read {}: {e}", path.display()))?;
            let cfg: Config = toml::from_str(&text)
                .map_err(|e| format!("failed to parse {}: {e}", path.display()))?;
            return Ok(cfg);
        }

        let cfg = Config::default();
        if path_override.is_none() && std::env::var_os("RUNVIEWER_CONFIG").is_none() {
            if let Some(parent) = path.parent() {
                let _ = fs::create_dir_all(parent);
            }
            let default_toml = r#"[server]
port = 7878
bind_tailnet = true

[display]
timezone = "America/Chicago"

[[source]]
adapter = "world_models"
root = "/home/owen/code/research/world-models"
"#;
            let _ = fs::write(&path, default_toml);
        }
        Ok(cfg)
    }
}
