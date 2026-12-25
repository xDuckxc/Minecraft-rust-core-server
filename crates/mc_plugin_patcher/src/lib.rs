//! # Phase 5: Plugin Auto-Patcher for HybridMC-RS
//!
//! Automated plugin detection and bytecode patching system for Paper/Bukkit plugins.
//! When a `.jar` file is added to the `plugins/` directory, the system:
//!
//! 1. Watches for file changes in real-time (with debounce)
//! 2. Computes SHA-256 hash and checks cache
//! 3. Inspects bytecode to detect Bukkit/Paper/NMS usage
//! 4. Patches bytecode via static remapping or Java Agent
//! 5. Loads the patched plugin at runtime

pub mod watcher;
pub mod inspector;
pub mod patcher;
pub mod loader;

pub use inspector::{CompatibilityLevel, PluginMetadata, BytecodeInspector};
pub use watcher::PluginWatcher;
pub use patcher::BytecodePatcher;
pub use loader::PluginLoader;

#[derive(Debug, Clone)]
pub struct PluginConfig {
    pub plugins_dir: std::path::PathBuf,
    pub cache_dir: std::path::PathBuf,
    pub reports_dir: std::path::PathBuf,
}

impl PluginConfig {
    pub fn new(base_dir: std::path::PathBuf) -> Self {
        let plugins_dir = base_dir.clone();
        let cache_dir = plugins_dir.join(".patched");
        let reports_dir = plugins_dir.clone();

        Self {
            plugins_dir,
            cache_dir,
            reports_dir,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_plugin_config_creation() {
        let config = PluginConfig::new("/tmp/plugins".into());
        assert_eq!(config.plugins_dir.to_string_lossy(), "/tmp/plugins");
        assert_eq!(config.cache_dir.to_string_lossy(), "/tmp/plugins/.patched");
    }
}
