//! Environment and `server.env` driven server configuration.
//!
//! Precedence (highest first) is process environment variables, then
//! `${SERVER_DATA_DIR}/server.env`, then built-in defaults. The config file
//! path can be overridden with `HYBRIDMC_CONFIG_FILE`; `SERVER_DATA_DIR` and
//! `HYBRIDMC_CONFIG_FILE` are bootstrap-only and must come from the process
//! environment.

use std::collections::BTreeMap;
use std::fmt::Display;
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::path::{Path, PathBuf};
use std::str::FromStr;
use std::sync::{Arc, RwLock};
use std::time::Duration;

use mc_protocol::packets::configuration::{
    MAX_RESOURCE_PACK_PROMPT_CHARS, MAX_RESOURCE_PACK_URL_CHARS, RESOURCE_PACK_SHA1_CHARS,
};

use crate::config_file::{self, CONFIG_FILE_NAME};
use crate::datapack::DatapackState;
use crate::error::ServerError;

pub const DEFAULT_PORT: u16 = 25565;
pub const DEFAULT_HOST: IpAddr = IpAddr::V4(Ipv4Addr::UNSPECIFIED);
pub const DEFAULT_DATA_DIR: &str = "/data";
pub const DEFAULT_MOTD: &str = "HybridMC-RS";
pub const DEFAULT_MAX_PLAYERS: usize = 60;
pub const DEFAULT_MAX_CONNECTIONS: usize = 128;
pub const DEFAULT_COMPRESSION_THRESHOLD: i32 = 256;
pub const DEFAULT_KEEPALIVE_INTERVAL_SECS: u64 = 15;
pub const DEFAULT_KEEPALIVE_TIMEOUT_SECS: u64 = 30;
pub const DEFAULT_HANDSHAKE_TIMEOUT_SECS: u64 = 30;
pub const DEFAULT_LOGIN_TIMEOUT_SECS: u64 = 30;
pub const DEFAULT_ANALYSIS_ENABLED: bool = true;
pub const DEFAULT_ANALYSIS_INTERVAL_SECS: u64 = 30;
pub const DEFAULT_STANDBY_IDLE_SECS: u64 = 120;
pub const DEFAULT_SESSION_SERVER_URL: &str = "https://sessionserver.mojang.com";
pub const DEFAULT_VIEW_DISTANCE: u8 = 8;
pub const DEFAULT_HARD_RSS_LIMIT_MB: u64 = 5800;
pub const DEFAULT_CHUNK_CACHE_MB: usize = 2048;
pub const MIN_VIEW_DISTANCE: u8 = 2;
pub const MAX_VIEW_DISTANCE: u8 = 32;
pub const DEFAULT_WORLD_NAME: &str = "world";
pub const DEFAULT_RESOURCE_PACK_HTTP_PORT: u16 = 25566;
pub const DEFAULT_RSS_SAMPLE_INTERVAL_SECS: u64 = 10;

/// Metadata for one persistently configurable key (`config list/get/set`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ConfigKey {
    pub name: &'static str,
    pub default_value: &'static str,
    pub description: &'static str,
}

/// All keys accepted by `mc_server config` and `server.env`.
pub const CONFIG_KEYS: &[ConfigKey] = &[
    ConfigKey {
        name: "SERVER_HOST",
        default_value: "0.0.0.0",
        description: "TCP bind IP address",
    },
    ConfigKey {
        name: "SERVER_PORT",
        default_value: "25565",
        description: "TCP bind port (falls back to platform PORT; default 25565)",
    },
    ConfigKey {
        name: "MOTD",
        default_value: DEFAULT_MOTD,
        description: "Server list description text",
    },
    ConfigKey {
        name: "MAX_PLAYERS",
        default_value: "60",
        description: "Advertised player capacity",
    },
    ConfigKey {
        name: "MAX_CONNECTIONS",
        default_value: "128",
        description: "Hard cap on simultaneous TCP connections",
    },
    ConfigKey {
        name: "COMPRESSION_THRESHOLD",
        default_value: "256",
        description: "Zlib threshold in bytes; -1 disables compression",
    },
    ConfigKey {
        name: "KEEPALIVE_INTERVAL_SECS",
        default_value: "15",
        description: "Seconds between play-state KeepAlive packets",
    },
    ConfigKey {
        name: "KEEPALIVE_TIMEOUT_SECS",
        default_value: "30",
        description: "KeepAlive response timeout in seconds",
    },
    ConfigKey {
        name: "HANDSHAKE_TIMEOUT_SECS",
        default_value: "30",
        description: "Handshake/status timeout in seconds",
    },
    ConfigKey {
        name: "LOGIN_TIMEOUT_SECS",
        default_value: "30",
        description: "Login/configuration idle timeout in seconds",
    },
    ConfigKey {
        name: "ONLINE_MODE",
        default_value: "false",
        description: "Require Mojang authentication (needs online-mode build)",
    },
    ConfigKey {
        name: "SESSION_SERVER_URL",
        default_value: DEFAULT_SESSION_SERVER_URL,
        description: "Mojang session server base URL",
    },
    ConfigKey {
        name: "ANALYSIS_ENABLED",
        default_value: "true",
        description: "Write periodic performance analysis reports",
    },
    ConfigKey {
        name: "ANALYSIS_INTERVAL_SECS",
        default_value: "30",
        description: "Seconds between performance reports",
    },
    ConfigKey {
        name: "STANDBY_IDLE_SECS",
        default_value: "120",
        description: "Zero-player seconds before 1 TPS standby",
    },
    ConfigKey {
        name: "VIEW_DISTANCE",
        default_value: "8",
        description: "Base view distance (2-32)",
    },
    ConfigKey {
        name: "HARD_RSS_LIMIT_MB",
        default_value: "5800",
        description: "Hard RSS guardrail in MiB",
    },
    ConfigKey {
        name: "CHUNK_CACHE_MB",
        default_value: "2048",
        description: "Decoded chunk cache budget in MiB",
    },
    ConfigKey {
        name: "RSS_SAMPLE_INTERVAL_SECS",
        default_value: "10",
        description: "RSS sampling interval in seconds",
    },
    ConfigKey {
        name: "WORLD_NAME",
        default_value: DEFAULT_WORLD_NAME,
        description: "Active world (world/ or worlds/<name>/)",
    },
    ConfigKey {
        name: "RESOURCE_PACK_PATH",
        default_value: "",
        description: "Local resource pack zip relative to data dir (served by built-in HTTP)",
    },
    ConfigKey {
        name: "RESOURCE_PACK_URL",
        default_value: "",
        description: "Explicit external resource pack URL (alternative to RESOURCE_PACK_PATH)",
    },
    ConfigKey {
        name: "RESOURCE_PACK_SHA1",
        default_value: "",
        description: "Required 40-char SHA-1 for the active resource pack",
    },
    ConfigKey {
        name: "RESOURCE_PACK_REQUIRED",
        default_value: "false",
        description: "Mark the pushed resource pack as required",
    },
    ConfigKey {
        name: "RESOURCE_PACK_PROMPT",
        default_value: "",
        description: "Optional resource pack prompt text",
    },
    ConfigKey {
        name: "RESOURCE_PACK_HTTP_PORT",
        default_value: "25566",
        description: "Built-in pack HTTP port; 0 disables it",
    },
    ConfigKey {
        name: "RESOURCE_PACK_HTTP_HOST",
        default_value: "",
        description: "Pack HTTP bind IP (defaults to SERVER_HOST)",
    },
    ConfigKey {
        name: "RESOURCE_PACK_PUBLIC_URL",
        default_value: "",
        description: "Client-facing base URL used to derive RESOURCE_PACK_PATH URL",
    },
    ConfigKey {
        name: "JVM_ENABLED",
        default_value: "false",
        description: "Start the embedded OpenJDK 21 JVM and load plugins/*.jar",
    },
    ConfigKey {
        name: "SHIM_JAR_PATH",
        default_value: DEFAULT_SHIM_JAR_PATH,
        description: "Path to bukkit-shim.jar",
    },
    ConfigKey {
        name: "MIN_JVM_HEAP",
        default_value: DEFAULT_MIN_JVM_HEAP,
        description: "Embedded JVM -Xms",
    },
    ConfigKey {
        name: "MAX_JVM_HEAP",
        default_value: DEFAULT_MAX_JVM_HEAP,
        description: "Embedded JVM -Xmx",
    },
    ConfigKey {
        name: "JVM_OPTS",
        default_value: DEFAULT_JVM_OPTS,
        description: "Extra JVM options (whitespace separated)",
    },
];

/// Look up metadata for a persistent configuration key.
#[must_use]
pub fn find_config_key(name: &str) -> Option<&'static ConfigKey> {
    CONFIG_KEYS.iter().find(|key| key.name == name)
}

/// Validate a world/content name: ASCII alphanumeric start, then alphanumeric,
/// `_`, `-`, or `.`, at most 64 characters, never `.`/`..` or a trailing dot.
#[must_use]
pub fn is_safe_name(name: &str) -> bool {
    if name.is_empty() || name.len() > 64 || name.ends_with('.') {
        return false;
    }
    let mut bytes = name.bytes();
    let Some(first) = bytes.next() else {
        return false;
    };
    if !first.is_ascii_alphanumeric() {
        return false;
    }
    bytes.all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-' | b'.'))
}

/// Validate a world name (`world` or a safe directory name under `worlds/`).
pub fn validate_world_name(name: &str) -> Result<(), String> {
    if is_safe_name(name) {
        Ok(())
    } else {
        Err(format!(
            "WORLD_NAME {name:?} must be 1-64 characters of ASCII letters, digits, '_', '-' or '.', starting with a letter or digit"
        ))
    }
}

/// Normalize and validate a relative resource-pack path under the data dir.
pub fn normalize_relative_zip_path(raw: &str) -> Result<String, String> {
    if raw.len() > 256 {
        return Err("path is longer than 256 characters".into());
    }
    if raw.starts_with('/') || raw.ends_with('/') || raw.contains('\\') || raw.contains('\0') {
        return Err("path must be a relative forward-slash path to a .zip file".into());
    }
    let mut components = Vec::new();
    for component in raw.split('/') {
        if component.is_empty() || component == "." || component == ".." {
            return Err("path must not contain empty, '.' or '..' segments".into());
        }
        if component.len() > 64
            || !component
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'_' | b'-'))
            || component.starts_with('.')
        {
            return Err(format!(
                "path segment {component:?} may only use ASCII letters, digits, '.', '_' or '-' and must not start with '.'"
            ));
        }
        components.push(component);
    }
    let Some(file_name) = components.last() else {
        return Err("path is empty".into());
    };
    if !file_name.to_ascii_lowercase().ends_with(".zip") {
        return Err("path must point to a .zip file".into());
    }
    Ok(components.join("/"))
}
pub const DEFAULT_SHIM_JAR_PATH: &str = "/app/lib/bukkit-shim.jar";
pub const DEFAULT_MIN_JVM_HEAP: &str = "512M";
pub const DEFAULT_MAX_JVM_HEAP: &str = "2G";
pub const DEFAULT_JVM_OPTS: &str =
    "-XX:+UseZGC -XX:+ZGenerational -XX:+ZUncommit -XX:ZUncommitDelay=60 -XX:MaxMetaspaceSize=256M";

/// Optional resource pack pushed by the server during configuration.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResourcePackConfig {
    pub url: String,
    /// Lowercase 40-character SHA-1 hex digest.
    pub sha1: String,
    pub required: bool,
    pub prompt: Option<String>,
}

/// Runtime configuration, populated from environment variables.
#[derive(Debug, Clone)]
pub struct ServerConfig {
    /// TCP address to bind (`SERVER_HOST` + `SERVER_PORT`).
    pub bind_addr: SocketAddr,
    /// Persistent volume root (`SERVER_DATA_DIR`).
    pub data_dir: PathBuf,
    /// MOTD shown in the server list (`MOTD`).
    pub motd: String,
    /// Advertised player capacity (`MAX_PLAYERS`, default 60).
    pub max_players: usize,
    /// Hard cap on simultaneous TCP connections (`MAX_CONNECTIONS`).
    pub max_connections: usize,
    /// Compression threshold; a negative value disables compression.
    pub compression_threshold: i32,
    /// Interval between play-state KeepAlive packets.
    pub keepalive_interval: Duration,
    /// Maximum time to wait for a KeepAlive response before disconnecting.
    pub keepalive_timeout: Duration,
    /// Maximum time a connection may stay in handshake/status.
    pub handshake_timeout: Duration,
    /// Maximum idle time allowed in login/configuration.
    pub login_timeout: Duration,
    /// Require Mojang session authentication (feature-gated).
    pub online_mode: bool,
    /// Base URL of the Mojang session server (`SESSION_SERVER_URL`).
    pub session_server_url: String,
    /// Enable the background performance analysis task (`ANALYSIS_ENABLED`).
    pub analysis_enabled: bool,
    /// Interval between performance reports (`ANALYSIS_INTERVAL_SECS`).
    pub analysis_interval: Duration,
    /// Zero-player time before entering standby hibernation (`STANDBY_IDLE_SECS`).
    pub standby_idle: Duration,
    /// Base view distance advertised to chunk streaming (`VIEW_DISTANCE`).
    pub view_distance: u8,
    /// Hard RSS ceiling in MiB (`HARD_RSS_LIMIT_MB`).
    pub hard_rss_limit_mb: u64,
    /// Byte budget for the decoded chunk cache (`CHUNK_CACHE_MB`).
    pub chunk_cache_mb: usize,
    /// Optional resource pack dispatched when players join configuration.
    pub resource_pack: Option<ResourcePackConfig>,
    /// How often process RSS is sampled for scaling (`RSS_SAMPLE_INTERVAL_SECS`).
    pub rss_sample_interval: Duration,
    /// Enable the embedded JVM & Bukkit shim (`JVM_ENABLED`, default `false`).
    pub jvm_enabled: bool,
    /// Path to `bukkit-shim.jar` (`SHIM_JAR_PATH`).
    pub shim_jar_path: PathBuf,
    /// Minimum JVM heap (`MIN_JVM_HEAP`).
    pub min_jvm_heap: String,
    /// Maximum JVM heap (`MAX_JVM_HEAP`).
    pub max_jvm_heap: String,
    /// Extra JVM options split on whitespace (`JVM_OPTS`).
    pub jvm_opts: Vec<String>,
    /// Active world name (`WORLD_NAME`, default `world`).
    pub world_name: String,
    /// Local resource pack zip relative to `data_dir` (`RESOURCE_PACK_PATH`).
    pub resource_pack_path: Option<String>,
    /// Bind address for the built-in resource pack HTTP server.
    pub resource_pack_http_bind: SocketAddr,
    /// Optional client-facing base URL for `RESOURCE_PACK_PATH`.
    pub resource_pack_public_url: Option<String>,
    /// Active datapack state (functions + tags), reloadable via `/reload`.
    pub datapacks: Arc<RwLock<DatapackState>>,
}

impl Default for ServerConfig {
    fn default() -> Self {
        Self {
            bind_addr: SocketAddr::new(DEFAULT_HOST, DEFAULT_PORT),
            data_dir: PathBuf::from(DEFAULT_DATA_DIR),
            motd: DEFAULT_MOTD.to_owned(),
            max_players: DEFAULT_MAX_PLAYERS,
            max_connections: DEFAULT_MAX_CONNECTIONS,
            compression_threshold: DEFAULT_COMPRESSION_THRESHOLD,
            keepalive_interval: Duration::from_secs(DEFAULT_KEEPALIVE_INTERVAL_SECS),
            keepalive_timeout: Duration::from_secs(DEFAULT_KEEPALIVE_TIMEOUT_SECS),
            handshake_timeout: Duration::from_secs(DEFAULT_HANDSHAKE_TIMEOUT_SECS),
            login_timeout: Duration::from_secs(DEFAULT_LOGIN_TIMEOUT_SECS),
            online_mode: false,
            session_server_url: DEFAULT_SESSION_SERVER_URL.to_owned(),
            analysis_enabled: DEFAULT_ANALYSIS_ENABLED,
            analysis_interval: Duration::from_secs(DEFAULT_ANALYSIS_INTERVAL_SECS),
            standby_idle: Duration::from_secs(DEFAULT_STANDBY_IDLE_SECS),
            view_distance: DEFAULT_VIEW_DISTANCE,
            hard_rss_limit_mb: DEFAULT_HARD_RSS_LIMIT_MB,
            chunk_cache_mb: DEFAULT_CHUNK_CACHE_MB,
            resource_pack: None,
            rss_sample_interval: Duration::from_secs(10),
            jvm_enabled: false,
            shim_jar_path: PathBuf::from(DEFAULT_SHIM_JAR_PATH),
            min_jvm_heap: DEFAULT_MIN_JVM_HEAP.to_owned(),
            max_jvm_heap: DEFAULT_MAX_JVM_HEAP.to_owned(),
            jvm_opts: DEFAULT_JVM_OPTS
                .split_whitespace()
                .map(str::to_owned)
                .collect(),
            world_name: DEFAULT_WORLD_NAME.to_owned(),
            resource_pack_path: None,
            resource_pack_http_bind: SocketAddr::new(DEFAULT_HOST, DEFAULT_RESOURCE_PACK_HTTP_PORT),
            resource_pack_public_url: None,
            datapacks: Arc::new(RwLock::new(DatapackState::default())),
        }
    }
}

/// Directory for the configured world: `world/` for the default name, else
/// `worlds/<name>/`.
#[must_use]
pub fn world_dir_for(data_dir: &Path, world_name: &str) -> PathBuf {
    if world_name == DEFAULT_WORLD_NAME {
        data_dir.join(DEFAULT_WORLD_NAME)
    } else {
        data_dir.join("worlds").join(world_name)
    }
}

/// Resolve the process environment data directory with the shared default.
#[must_use]
pub fn env_data_dir() -> PathBuf {
    std::env::var("SERVER_DATA_DIR")
        .ok()
        .filter(|value| !value.trim().is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(DEFAULT_DATA_DIR))
}

/// Resolve the persistent config path from `HYBRIDMC_CONFIG_FILE` or the data dir.
#[must_use]
pub fn env_config_file() -> PathBuf {
    std::env::var("HYBRIDMC_CONFIG_FILE")
        .ok()
        .filter(|value| !value.trim().is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| env_data_dir().join(CONFIG_FILE_NAME))
}

impl ServerConfig {
    /// Parse configuration from process environment over `server.env`.
    pub fn from_env() -> Result<Self, ServerError> {
        Self::load_with_lookup(|key| std::env::var(key).ok())
    }

    /// Load `${SERVER_DATA_DIR}/server.env` (or `HYBRIDMC_CONFIG_FILE`) and
    /// merge process environment overrides on top of it.
    pub fn load_with_lookup<F>(env: F) -> Result<Self, ServerError>
    where
        F: Fn(&str) -> Option<String>,
    {
        let data_dir = env("SERVER_DATA_DIR")
            .filter(|value| !value.trim().is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from(DEFAULT_DATA_DIR));
        let config_path = env("HYBRIDMC_CONFIG_FILE")
            .filter(|value| !value.trim().is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(|| data_dir.join(CONFIG_FILE_NAME));
        let file_values = config_file::read(&config_path)
            .map_err(|err| ServerError::Config(format!("{}: {err}", config_path.display())))?;
        Self::from_file_and_lookup(&file_values, &env)
    }

    /// Parse from a parsed `server.env` map plus a process-env lookup. Process
    /// environment variables take precedence; empty environment values are
    /// treated as unset so platform placeholders do not mask the file.
    pub fn from_file_and_lookup<F>(
        file: &BTreeMap<String, String>,
        env: &F,
    ) -> Result<Self, ServerError>
    where
        F: Fn(&str) -> Option<String>,
    {
        Self::from_lookup(|key| {
            if key == "SERVER_DATA_DIR" || key == "HYBRIDMC_CONFIG_FILE" {
                return env(key);
            }
            env(key)
                .filter(|value| !value.trim().is_empty())
                .or_else(|| file.get(key).cloned())
        })
    }

    /// Path to the active world directory (`world/` or `worlds/<name>/`).
    #[must_use]
    pub fn world_dir(&self) -> PathBuf {
        world_dir_for(&self.data_dir, &self.world_name)
    }

    /// `true` when a local resource pack should be served by the built-in
    /// bounded HTTP server.
    #[must_use]
    pub fn serves_local_resource_pack(&self) -> bool {
        self.resource_pack_path.is_some() && self.resource_pack_http_bind.port() != 0
    }

    /// Parse configuration from an arbitrary key/value lookup (testable).
    pub fn from_lookup<F>(lookup: F) -> Result<Self, ServerError>
    where
        F: Fn(&str) -> Option<String>,
    {
        let mut errors = Vec::new();

        let host: IpAddr = parse_env(&lookup, "SERVER_HOST", DEFAULT_HOST, &mut errors);
        // Autoscaling platforms commonly inject `PORT`; SERVER_PORT wins when set.
        let port: u16 = if lookup("SERVER_PORT").is_some_and(|value| !value.trim().is_empty()) {
            parse_env(&lookup, "SERVER_PORT", DEFAULT_PORT, &mut errors)
        } else if lookup("PORT").is_some_and(|value| !value.trim().is_empty()) {
            parse_env(&lookup, "PORT", DEFAULT_PORT, &mut errors)
        } else {
            DEFAULT_PORT
        };
        let data_dir = lookup("SERVER_DATA_DIR")
            .filter(|value| !value.trim().is_empty())
            .unwrap_or_else(|| DEFAULT_DATA_DIR.to_owned());
        let motd = lookup("MOTD").unwrap_or_else(|| DEFAULT_MOTD.to_owned());
        let max_players: usize =
            parse_env(&lookup, "MAX_PLAYERS", DEFAULT_MAX_PLAYERS, &mut errors);
        let max_connections: usize = parse_env(
            &lookup,
            "MAX_CONNECTIONS",
            DEFAULT_MAX_CONNECTIONS,
            &mut errors,
        );
        let compression_threshold: i32 = parse_env(
            &lookup,
            "COMPRESSION_THRESHOLD",
            DEFAULT_COMPRESSION_THRESHOLD,
            &mut errors,
        );
        let keepalive_interval_secs: u64 = parse_env(
            &lookup,
            "KEEPALIVE_INTERVAL_SECS",
            DEFAULT_KEEPALIVE_INTERVAL_SECS,
            &mut errors,
        );
        let keepalive_timeout_secs: u64 = parse_env(
            &lookup,
            "KEEPALIVE_TIMEOUT_SECS",
            DEFAULT_KEEPALIVE_TIMEOUT_SECS,
            &mut errors,
        );
        let handshake_timeout_secs: u64 = parse_env(
            &lookup,
            "HANDSHAKE_TIMEOUT_SECS",
            DEFAULT_HANDSHAKE_TIMEOUT_SECS,
            &mut errors,
        );
        let login_timeout_secs: u64 = parse_env(
            &lookup,
            "LOGIN_TIMEOUT_SECS",
            DEFAULT_LOGIN_TIMEOUT_SECS,
            &mut errors,
        );
        let online_mode: bool = parse_env(&lookup, "ONLINE_MODE", false, &mut errors);
        let session_server_url = lookup("SESSION_SERVER_URL")
            .map(|value| value.trim().trim_end_matches('/').to_owned())
            .filter(|value| !value.is_empty())
            .unwrap_or_else(|| DEFAULT_SESSION_SERVER_URL.to_owned());
        let analysis_enabled: bool = parse_env(
            &lookup,
            "ANALYSIS_ENABLED",
            DEFAULT_ANALYSIS_ENABLED,
            &mut errors,
        );
        let analysis_interval_secs: u64 = parse_env(
            &lookup,
            "ANALYSIS_INTERVAL_SECS",
            DEFAULT_ANALYSIS_INTERVAL_SECS,
            &mut errors,
        );
        let standby_idle_secs: u64 = parse_env(
            &lookup,
            "STANDBY_IDLE_SECS",
            DEFAULT_STANDBY_IDLE_SECS,
            &mut errors,
        );
        let view_distance: u8 =
            parse_env(&lookup, "VIEW_DISTANCE", DEFAULT_VIEW_DISTANCE, &mut errors);
        let hard_rss_limit_mb: u64 = parse_env(
            &lookup,
            "HARD_RSS_LIMIT_MB",
            DEFAULT_HARD_RSS_LIMIT_MB,
            &mut errors,
        );
        let chunk_cache_mb: usize = parse_env(
            &lookup,
            "CHUNK_CACHE_MB",
            DEFAULT_CHUNK_CACHE_MB,
            &mut errors,
        );
        let rss_sample_interval_secs: u64 = parse_env(
            &lookup,
            "RSS_SAMPLE_INTERVAL_SECS",
            DEFAULT_RSS_SAMPLE_INTERVAL_SECS,
            &mut errors,
        );
        let world_name = lookup("WORLD_NAME")
            .map(|value| value.trim().to_owned())
            .filter(|value| !value.is_empty())
            .unwrap_or_else(|| DEFAULT_WORLD_NAME.to_owned());
        let resource_pack_http_port: u16 = parse_env(
            &lookup,
            "RESOURCE_PACK_HTTP_PORT",
            DEFAULT_RESOURCE_PACK_HTTP_PORT,
            &mut errors,
        );
        let resource_pack_http_host: IpAddr =
            match lookup("RESOURCE_PACK_HTTP_HOST").filter(|value| !value.trim().is_empty()) {
                Some(_) => parse_env(&lookup, "RESOURCE_PACK_HTTP_HOST", host, &mut errors),
                None => host,
            };
        let resource_pack_public_url = lookup("RESOURCE_PACK_PUBLIC_URL")
            .map(|value| value.trim().trim_end_matches('/').to_owned())
            .filter(|value| !value.is_empty());
        if let Some(base) = &resource_pack_public_url {
            if !(base.starts_with("http://") || base.starts_with("https://")) {
                errors.push("RESOURCE_PACK_PUBLIC_URL must start with http:// or https://".into());
            }
            if base.chars().count() > MAX_RESOURCE_PACK_URL_CHARS {
                errors.push(format!(
                    "RESOURCE_PACK_PUBLIC_URL must be at most {MAX_RESOURCE_PACK_URL_CHARS} characters"
                ));
            }
        }
        let resource_pack_path = match lookup("RESOURCE_PACK_PATH")
            .map(|value| value.trim().to_owned())
            .filter(|value| !value.is_empty())
        {
            Some(raw) => match normalize_relative_zip_path(&raw) {
                Ok(normalized) => Some(normalized),
                Err(message) => {
                    errors.push(format!("RESOURCE_PACK_PATH: {message}"));
                    None
                }
            },
            None => None,
        };
        let resource_pack = parse_resource_pack(
            &lookup,
            host,
            resource_pack_http_port,
            resource_pack_path.as_deref(),
            resource_pack_public_url.as_deref(),
            &mut errors,
        );
        let jvm_enabled: bool = parse_env(&lookup, "JVM_ENABLED", false, &mut errors);
        let shim_jar_path = lookup("SHIM_JAR_PATH")
            .map(|v| v.trim().to_owned())
            .filter(|v| !v.is_empty())
            .unwrap_or_else(|| DEFAULT_SHIM_JAR_PATH.to_owned());
        let min_jvm_heap = lookup("MIN_JVM_HEAP")
            .map(|v| v.trim().to_owned())
            .filter(|v| !v.is_empty())
            .unwrap_or_else(|| DEFAULT_MIN_JVM_HEAP.to_owned());
        let max_jvm_heap = lookup("MAX_JVM_HEAP")
            .map(|v| v.trim().to_owned())
            .filter(|v| !v.is_empty())
            .unwrap_or_else(|| DEFAULT_MAX_JVM_HEAP.to_owned());
        let jvm_opts: Vec<String> = lookup("JVM_OPTS")
            .unwrap_or_else(|| DEFAULT_JVM_OPTS.to_owned())
            .split_whitespace()
            .map(str::to_owned)
            .collect();

        let config = Self {
            bind_addr: SocketAddr::new(host, port),
            data_dir: PathBuf::from(data_dir),
            motd,
            max_players,
            max_connections,
            compression_threshold,
            keepalive_interval: Duration::from_secs(keepalive_interval_secs),
            keepalive_timeout: Duration::from_secs(keepalive_timeout_secs),
            handshake_timeout: Duration::from_secs(handshake_timeout_secs),
            login_timeout: Duration::from_secs(login_timeout_secs),
            online_mode,
            session_server_url,
            analysis_enabled,
            analysis_interval: Duration::from_secs(analysis_interval_secs),
            standby_idle: Duration::from_secs(standby_idle_secs),
            view_distance,
            hard_rss_limit_mb,
            chunk_cache_mb,
            resource_pack,
            rss_sample_interval: Duration::from_secs(rss_sample_interval_secs),
            jvm_enabled,
            shim_jar_path: PathBuf::from(shim_jar_path),
            min_jvm_heap,
            max_jvm_heap,
            jvm_opts,
            world_name,
            resource_pack_path,
            resource_pack_http_bind: SocketAddr::new(
                resource_pack_http_host,
                resource_pack_http_port,
            ),
            resource_pack_public_url,
            datapacks: Arc::new(RwLock::new(DatapackState::default())),
        };

        if let Err(message) = validate_world_name(&config.world_name) {
            errors.push(message);
        }
        if config.max_players == 0 {
            errors.push("MAX_PLAYERS must be at least 1".into());
        }
        if config.max_connections == 0 {
            errors.push("MAX_CONNECTIONS must be at least 1".into());
        }
        if config.max_connections < config.max_players {
            errors.push(format!(
                "MAX_CONNECTIONS ({}) must be >= MAX_PLAYERS ({})",
                config.max_connections, config.max_players
            ));
        }
        if config.compression_threshold < -1 {
            errors.push("COMPRESSION_THRESHOLD must be -1 (disabled) or >= 0".into());
        }
        if config.keepalive_interval.is_zero() {
            errors.push("KEEPALIVE_INTERVAL_SECS must be greater than zero".into());
        }
        if config.keepalive_timeout.is_zero() {
            errors.push("KEEPALIVE_TIMEOUT_SECS must be greater than zero".into());
        }
        if config.handshake_timeout.is_zero() {
            errors.push("HANDSHAKE_TIMEOUT_SECS must be greater than zero".into());
        }
        if config.login_timeout.is_zero() {
            errors.push("LOGIN_TIMEOUT_SECS must be greater than zero".into());
        }
        if config.keepalive_timeout < config.keepalive_interval {
            errors.push("KEEPALIVE_TIMEOUT_SECS must be >= KEEPALIVE_INTERVAL_SECS".into());
        }
        if !(config.session_server_url.starts_with("http://")
            || config.session_server_url.starts_with("https://"))
        {
            errors.push("SESSION_SERVER_URL must start with http:// or https://".into());
        }
        #[cfg(not(feature = "online-mode"))]
        if config.online_mode {
            errors.push("ONLINE_MODE=true requires a build with `--features online-mode`".into());
        }
        if config.analysis_enabled && config.analysis_interval.is_zero() {
            errors.push("ANALYSIS_INTERVAL_SECS must be greater than zero".into());
        }
        if config.standby_idle.is_zero() {
            errors.push("STANDBY_IDLE_SECS must be greater than zero".into());
        }
        if !(MIN_VIEW_DISTANCE..=MAX_VIEW_DISTANCE).contains(&config.view_distance) {
            errors.push(format!(
                "VIEW_DISTANCE must be between {MIN_VIEW_DISTANCE} and {MAX_VIEW_DISTANCE}"
            ));
        }
        if config.hard_rss_limit_mb == 0 {
            errors.push("HARD_RSS_LIMIT_MB must be greater than zero".into());
        }
        if config.chunk_cache_mb == 0 {
            errors.push("CHUNK_CACHE_MB must be greater than zero".into());
        }
        if config.rss_sample_interval.is_zero() {
            errors.push("RSS_SAMPLE_INTERVAL_SECS must be greater than zero".into());
        }

        if errors.is_empty() {
            Ok(config)
        } else {
            Err(ServerError::Config(errors.join("; ")))
        }
    }
}

fn parse_resource_pack<F>(
    lookup: &F,
    host: IpAddr,
    http_port: u16,
    local_path: Option<&str>,
    public_url: Option<&str>,
    errors: &mut Vec<String>,
) -> Option<ResourcePackConfig>
where
    F: Fn(&str) -> Option<String>,
{
    let explicit_url = lookup("RESOURCE_PACK_URL")
        .map(|v| v.trim().to_owned())
        .filter(|v| !v.is_empty());
    let sha1 = lookup("RESOURCE_PACK_SHA1")
        .map(|v| v.trim().to_owned())
        .filter(|v| !v.is_empty());
    let prompt = lookup("RESOURCE_PACK_PROMPT")
        .map(|v| v.trim().to_owned())
        .filter(|v| !v.is_empty());
    let required: bool = parse_env(lookup, "RESOURCE_PACK_REQUIRED", false, errors);

    if explicit_url.is_some() && local_path.is_some() {
        errors.push(
            "RESOURCE_PACK_URL cannot be combined with RESOURCE_PACK_PATH; use one mode".into(),
        );
        return None;
    }

    let url = if let Some(url) = explicit_url {
        if url.chars().count() > MAX_RESOURCE_PACK_URL_CHARS {
            errors.push(format!(
                "RESOURCE_PACK_URL must be at most {MAX_RESOURCE_PACK_URL_CHARS} characters"
            ));
        }
        if !(url.starts_with("http://") || url.starts_with("https://")) {
            errors.push("RESOURCE_PACK_URL must start with http:// or https://".into());
        }
        url
    } else if let Some(relative_path) = local_path {
        let Some(file_name) = relative_path.rsplit('/').next() else {
            errors.push("RESOURCE_PACK_PATH has no file name".into());
            return None;
        };
        let base = if let Some(base) = public_url {
            base.to_owned()
        } else if http_port != 0 {
            let advertise_host = if host.is_unspecified() {
                IpAddr::V4(Ipv4Addr::LOCALHOST)
            } else {
                host
            };
            match advertise_host {
                IpAddr::V4(ip) => format!("http://{ip}:{http_port}"),
                IpAddr::V6(ip) => format!("http://[{ip}]:{http_port}"),
            }
        } else {
            errors.push(
                "RESOURCE_PACK_PATH requires RESOURCE_PACK_PUBLIC_URL or a non-zero RESOURCE_PACK_HTTP_PORT"
                    .into(),
            );
            return None;
        };
        let derived = format!("{base}/resourcepacks/{file_name}");
        if derived.chars().count() > MAX_RESOURCE_PACK_URL_CHARS {
            errors.push(format!(
                "derived resource pack URL must be at most {MAX_RESOURCE_PACK_URL_CHARS} characters"
            ));
        }
        derived
    } else {
        if sha1.is_some() {
            errors.push(
                "RESOURCE_PACK_URL or RESOURCE_PACK_PATH is required when RESOURCE_PACK_SHA1 is set"
                    .into(),
            );
        }
        return None;
    };

    let Some(sha1) = sha1 else {
        let key = if local_path.is_some() {
            "RESOURCE_PACK_PATH"
        } else {
            "RESOURCE_PACK_URL"
        };
        errors.push(format!("RESOURCE_PACK_SHA1 is required when {key} is set"));
        return None;
    };
    if sha1.len() != RESOURCE_PACK_SHA1_CHARS || !sha1.bytes().all(|b| b.is_ascii_hexdigit()) {
        errors.push(format!(
            "RESOURCE_PACK_SHA1 must be exactly {RESOURCE_PACK_SHA1_CHARS} hexadecimal characters"
        ));
    }
    if let Some(prompt) = &prompt {
        if prompt.chars().count() > MAX_RESOURCE_PACK_PROMPT_CHARS {
            errors.push(format!(
                "RESOURCE_PACK_PROMPT must be at most {MAX_RESOURCE_PACK_PROMPT_CHARS} characters"
            ));
        }
    }
    Some(ResourcePackConfig {
        url,
        sha1: sha1.to_ascii_lowercase(),
        required,
        prompt,
    })
}

fn parse_env<T, F>(lookup: &F, key: &str, default: T, errors: &mut Vec<String>) -> T
where
    T: FromStr,
    T::Err: Display,
    F: Fn(&str) -> Option<String>,
{
    let Some(raw) = lookup(key) else {
        return default;
    };
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return default;
    }
    match trimmed.parse::<T>() {
        Ok(value) => value,
        Err(err) => {
            errors.push(format!("{key}: invalid value {raw:?} ({err})"));
            default
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    fn config_from(pairs: &[(&str, &str)]) -> Result<ServerConfig, ServerError> {
        let map: HashMap<String, String> = pairs
            .iter()
            .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
            .collect();
        ServerConfig::from_lookup(|key| map.get(key).cloned())
    }

    #[test]
    fn defaults_match_spec() {
        let cfg = config_from(&[]).unwrap();
        assert_eq!(cfg.bind_addr, SocketAddr::from(([0, 0, 0, 0], 25565)));
        assert_eq!(cfg.motd, "HybridMC-RS");
        assert_eq!(cfg.max_players, 60);
        assert_eq!(cfg.compression_threshold, 256);
        assert_eq!(cfg.keepalive_interval, Duration::from_secs(15));
        assert_eq!(cfg.keepalive_timeout, Duration::from_secs(30));
        assert!(!cfg.online_mode);
        assert!(cfg.analysis_enabled);
        assert_eq!(cfg.analysis_interval, Duration::from_secs(30));
        assert_eq!(cfg.data_dir, PathBuf::from("/data"));
    }

    #[test]
    fn parses_overrides() {
        let cfg = config_from(&[
            ("SERVER_PORT", "25566"),
            ("MOTD", "Hello Thailand"),
            ("COMPRESSION_THRESHOLD", "-1"),
            ("KEEPALIVE_INTERVAL_SECS", "1"),
            ("KEEPALIVE_TIMEOUT_SECS", "2"),
            ("ANALYSIS_ENABLED", "false"),
            ("ANALYSIS_INTERVAL_SECS", "5"),
        ])
        .unwrap();
        assert_eq!(cfg.bind_addr.port(), 25566);
        assert_eq!(cfg.motd, "Hello Thailand");
        assert_eq!(cfg.compression_threshold, -1);
        assert_eq!(cfg.keepalive_interval, Duration::from_secs(1));
        assert_eq!(cfg.keepalive_timeout, Duration::from_secs(2));
        assert!(!cfg.analysis_enabled);
        assert_eq!(cfg.analysis_interval, Duration::from_secs(5));
    }

    #[test]
    fn rejects_invalid_values() {
        let err = config_from(&[("SERVER_PORT", "99999")]).unwrap_err();
        assert!(err.to_string().contains("SERVER_PORT"));
        let err = config_from(&[("MAX_PLAYERS", "0")]).unwrap_err();
        assert!(err.to_string().contains("MAX_PLAYERS"));
        let err = config_from(&[
            ("KEEPALIVE_INTERVAL_SECS", "10"),
            ("KEEPALIVE_TIMEOUT_SECS", "5"),
        ])
        .unwrap_err();
        assert!(err.to_string().contains("KEEPALIVE_TIMEOUT_SECS"));
        let err = config_from(&[("MAX_PLAYERS", "200"), ("MAX_CONNECTIONS", "100")]).unwrap_err();
        assert!(err.to_string().contains("MAX_CONNECTIONS"));
        let err = config_from(&[("ANALYSIS_INTERVAL_SECS", "0")]).unwrap_err();
        assert!(err.to_string().contains("ANALYSIS_INTERVAL_SECS"));
        // A zero interval is tolerated when analysis is disabled.
        assert!(config_from(&[
            ("ANALYSIS_ENABLED", "false"),
            ("ANALYSIS_INTERVAL_SECS", "0"),
        ])
        .is_ok());
    }

    #[cfg(not(feature = "online-mode"))]
    #[test]
    fn online_mode_is_feature_gated() {
        let err = config_from(&[("ONLINE_MODE", "true")]).unwrap_err();
        assert!(matches!(err, ServerError::Config(_)));
        assert!(err.to_string().contains("online-mode"));
    }

    #[cfg(feature = "online-mode")]
    #[test]
    fn online_mode_and_session_server_are_accepted_with_feature() {
        let cfg = config_from(&[
            ("ONLINE_MODE", "true"),
            ("SESSION_SERVER_URL", "http://127.0.0.1:8080/session/"),
        ])
        .unwrap();
        assert!(cfg.online_mode);
        assert_eq!(cfg.session_server_url, "http://127.0.0.1:8080/session");
        let err = config_from(&[("SESSION_SERVER_URL", "ftp://example.com")]).unwrap_err();
        assert!(err.to_string().contains("SESSION_SERVER_URL"));
    }

    #[test]
    fn rejects_invalid_session_server_url() {
        let err = config_from(&[("SESSION_SERVER_URL", "not-a-url")]).unwrap_err();
        assert!(err.to_string().contains("SESSION_SERVER_URL"));
    }

    #[test]
    fn parses_scaling_and_resource_pack_settings() {
        let sha1 = "ABCDEF0123456789ABCDEF0123456789ABCDEF01";
        let cfg = config_from(&[
            ("STANDBY_IDLE_SECS", "60"),
            ("VIEW_DISTANCE", "12"),
            ("HARD_RSS_LIMIT_MB", "5500"),
            ("CHUNK_CACHE_MB", "1024"),
            ("RSS_SAMPLE_INTERVAL_SECS", "5"),
            ("RESOURCE_PACK_URL", "https://example.com/pack.zip"),
            ("RESOURCE_PACK_SHA1", sha1),
            ("RESOURCE_PACK_REQUIRED", "true"),
            ("RESOURCE_PACK_PROMPT", "Please accept"),
        ])
        .unwrap();
        assert_eq!(cfg.standby_idle, Duration::from_secs(60));
        assert_eq!(cfg.view_distance, 12);
        assert_eq!(cfg.hard_rss_limit_mb, 5500);
        assert_eq!(cfg.chunk_cache_mb, 1024);
        assert_eq!(cfg.rss_sample_interval, Duration::from_secs(5));
        let pack = cfg.resource_pack.unwrap();
        assert_eq!(pack.url, "https://example.com/pack.zip");
        assert_eq!(pack.sha1, sha1.to_ascii_lowercase());
        assert!(pack.required);
        assert_eq!(pack.prompt.as_deref(), Some("Please accept"));
    }

    #[test]
    fn rejects_invalid_scaling_and_resource_pack_settings() {
        for (key, value, needle) in [
            ("STANDBY_IDLE_SECS", "0", "STANDBY_IDLE_SECS"),
            ("VIEW_DISTANCE", "1", "VIEW_DISTANCE"),
            ("VIEW_DISTANCE", "33", "VIEW_DISTANCE"),
            ("HARD_RSS_LIMIT_MB", "0", "HARD_RSS_LIMIT_MB"),
            ("CHUNK_CACHE_MB", "0", "CHUNK_CACHE_MB"),
            ("RSS_SAMPLE_INTERVAL_SECS", "0", "RSS_SAMPLE_INTERVAL_SECS"),
            (
                "RESOURCE_PACK_URL",
                "ftp://example.com/pack.zip",
                "RESOURCE_PACK_URL",
            ),
            (
                "RESOURCE_PACK_URL",
                "https://example.com/pack.zip",
                "RESOURCE_PACK_SHA1",
            ),
            (
                "RESOURCE_PACK_SHA1",
                "0123456789abcdef0123456789abcdef01234567",
                "RESOURCE_PACK_URL",
            ),
        ] {
            let err = config_from(&[(key, value)]).unwrap_err();
            assert!(
                err.to_string().contains(needle),
                "expected {needle} in error for {key}={value}, got {err}"
            );
        }
        let err = config_from(&[
            ("RESOURCE_PACK_URL", "https://example.com/pack.zip"),
            ("RESOURCE_PACK_SHA1", "not-a-sha1"),
        ])
        .unwrap_err();
        assert!(err.to_string().contains("RESOURCE_PACK_SHA1"));
    }

    #[test]
    fn platform_port_fallback_and_server_port_precedence() {
        let cfg = config_from(&[("PORT", "8080")]).unwrap();
        assert_eq!(cfg.bind_addr.port(), 8080);
        let cfg = config_from(&[("PORT", "8080"), ("SERVER_PORT", "25570")]).unwrap();
        assert_eq!(cfg.bind_addr.port(), 25570);
        let cfg = config_from(&[("PORT", ""), ("SERVER_PORT", "")]).unwrap();
        assert_eq!(cfg.bind_addr.port(), 25565);
        let err = config_from(&[("PORT", "not-a-port")]).unwrap_err();
        assert!(err.to_string().contains("PORT"));
    }

    #[test]
    fn file_values_merge_below_process_environment() {
        let mut file = BTreeMap::new();
        file.insert("MOTD".to_owned(), "From File".to_owned());
        file.insert("ANALYSIS_ENABLED".to_owned(), "false".to_owned());
        file.insert("WORLD_NAME".to_owned(), "survival".to_owned());
        file.insert("SERVER_PORT".to_owned(), "25570".to_owned());
        let env: HashMap<&str, &str> = HashMap::from([
            ("MOTD", "From Env"),
            ("MAX_PLAYERS", "42"),
            ("SERVER_PORT", ""),
            ("SERVER_DATA_DIR", "/srv/hybridmc"),
        ]);
        let cfg = ServerConfig::from_file_and_lookup(&file, &|key| {
            env.get(key).map(|value| (*value).to_owned())
        })
        .unwrap();
        assert_eq!(cfg.motd, "From Env");
        assert_eq!(cfg.max_players, 42);
        assert!(!cfg.analysis_enabled);
        assert_eq!(cfg.bind_addr.port(), 25570);
        assert_eq!(cfg.world_name, "survival");
        assert_eq!(cfg.data_dir, PathBuf::from("/srv/hybridmc"));
        assert_eq!(
            cfg.world_dir(),
            PathBuf::from("/srv/hybridmc/worlds/survival")
        );
        assert!(!cfg.serves_local_resource_pack());

        // Default world keeps the historical `world/` directory.
        file.remove("WORLD_NAME");
        let cfg = ServerConfig::from_file_and_lookup(&file, &|key| {
            env.get(key).map(|value| (*value).to_owned())
        })
        .unwrap();
        assert_eq!(cfg.world_dir(), PathBuf::from("/srv/hybridmc/world"));
    }

    #[test]
    fn load_with_lookup_reads_server_env_and_config_override() {
        let dir =
            std::env::temp_dir().join(format!("hybridmc-config-load-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let dir_string = dir.to_string_lossy().into_owned();
        std::fs::write(
            dir.join("server.env"),
            "MOTD=File Motd\nWORLD_NAME=skyblock\n",
        )
        .unwrap();
        let cfg = ServerConfig::load_with_lookup(|key| match key {
            "SERVER_DATA_DIR" => Some(dir_string.clone()),
            _ => None,
        })
        .unwrap();
        assert_eq!(cfg.motd, "File Motd");
        assert_eq!(cfg.world_name, "skyblock");

        let custom = dir.join("custom.env");
        std::fs::write(&custom, "MOTD=Custom File\n").unwrap();
        let custom_string = custom.to_string_lossy().into_owned();
        let cfg = ServerConfig::load_with_lookup(|key| match key {
            "SERVER_DATA_DIR" => Some(dir_string.clone()),
            "HYBRIDMC_CONFIG_FILE" => Some(custom_string.clone()),
            "MOTD" => Some("Env Wins".to_owned()),
            _ => None,
        })
        .unwrap();
        assert_eq!(cfg.motd, "Env Wins");
        assert_eq!(cfg.world_name, "world");

        std::fs::write(dir.join("server.env"), "SERVER_DATA_DIR=/tmp/escape\n").unwrap();
        let err = ServerConfig::load_with_lookup(|key| match key {
            "SERVER_DATA_DIR" => Some(dir_string.clone()),
            _ => None,
        })
        .unwrap_err();
        assert!(err.to_string().contains("bootstrap-only"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn local_resource_pack_derives_url_and_validates_inputs() {
        let sha1 = "0123456789abcdef0123456789abcdef01234567";
        let cfg = config_from(&[
            ("RESOURCE_PACK_PATH", "resourcepacks/MyPack.zip"),
            ("RESOURCE_PACK_SHA1", sha1),
            ("RESOURCE_PACK_REQUIRED", "true"),
        ])
        .unwrap();
        let pack = cfg.resource_pack.as_ref().unwrap();
        assert_eq!(pack.url, "http://127.0.0.1:25566/resourcepacks/MyPack.zip");
        assert_eq!(pack.sha1, sha1);
        assert!(pack.required);
        assert_eq!(
            cfg.resource_pack_path.as_deref(),
            Some("resourcepacks/MyPack.zip")
        );
        assert!(cfg.serves_local_resource_pack());
        assert_eq!(cfg.resource_pack_http_bind.port(), 25566);

        let cfg = config_from(&[
            ("RESOURCE_PACK_PATH", "resourcepacks/MyPack.zip"),
            ("RESOURCE_PACK_SHA1", sha1),
            (
                "RESOURCE_PACK_PUBLIC_URL",
                "https://play.example.com:25566/",
            ),
            ("RESOURCE_PACK_HTTP_PORT", "0"),
        ])
        .unwrap();
        let pack = cfg.resource_pack.as_ref().unwrap();
        assert_eq!(
            pack.url,
            "https://play.example.com:25566/resourcepacks/MyPack.zip"
        );
        assert!(!cfg.serves_local_resource_pack());

        let err = config_from(&[
            ("RESOURCE_PACK_PATH", "resourcepacks/MyPack.zip"),
            ("RESOURCE_PACK_URL", "https://example.com/pack.zip"),
            ("RESOURCE_PACK_SHA1", sha1),
        ])
        .unwrap_err();
        assert!(err.to_string().contains("cannot be combined"));

        let err = config_from(&[
            ("RESOURCE_PACK_PATH", "../escape.zip"),
            ("RESOURCE_PACK_SHA1", sha1),
        ])
        .unwrap_err();
        assert!(err.to_string().contains("RESOURCE_PACK_PATH"));

        let err = config_from(&[
            ("RESOURCE_PACK_PATH", "resourcepacks/MyPack.zip"),
            ("RESOURCE_PACK_HTTP_PORT", "0"),
            ("RESOURCE_PACK_SHA1", sha1),
        ])
        .unwrap_err();
        assert!(err.to_string().contains("RESOURCE_PACK_PUBLIC_URL"));

        let err = config_from(&[
            ("RESOURCE_PACK_PATH", "resourcepacks/MyPack.zip"),
            ("RESOURCE_PACK_PUBLIC_URL", "ftp://bad.example"),
            ("RESOURCE_PACK_SHA1", sha1),
        ])
        .unwrap_err();
        assert!(err.to_string().contains("RESOURCE_PACK_PUBLIC_URL"));
    }

    #[test]
    fn world_name_validation_and_directory_mapping() {
        assert!(validate_world_name("world").is_ok());
        assert!(validate_world_name("survival-2026").is_ok());
        for bad in [
            "..",
            "../x",
            "a/b",
            "bad name",
            ".hidden",
            "trailing.",
            &"a".repeat(65),
        ] {
            assert!(
                validate_world_name(bad).is_err(),
                "{bad:?} should be rejected"
            );
            assert!(config_from(&[("WORLD_NAME", bad)]).is_err());
        }
        // An empty value behaves like an unset variable and falls back to `world`.
        assert_eq!(
            config_from(&[("WORLD_NAME", "")]).unwrap().world_name,
            "world"
        );
        assert_eq!(
            world_dir_for(&PathBuf::from("/data"), "world"),
            PathBuf::from("/data/world")
        );
        assert_eq!(
            world_dir_for(&PathBuf::from("/data"), "survival"),
            PathBuf::from("/data/worlds/survival")
        );
        let cfg =
            config_from(&[("SERVER_DATA_DIR", "/srv/mc"), ("WORLD_NAME", "hardcore")]).unwrap();
        assert_eq!(cfg.world_dir(), PathBuf::from("/srv/mc/worlds/hardcore"));
    }
}
