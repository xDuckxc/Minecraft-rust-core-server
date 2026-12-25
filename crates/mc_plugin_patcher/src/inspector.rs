//! Bytecode inspection module: analyze JAR contents and detect compatibility level

use anyhow::{anyhow, Result};
use std::io::Read;
use std::path::Path;
use zip::ZipArchive;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CompatibilityLevel {
    /// Uses only org.bukkit.* APIs (fully compatible)
    PureBukkit,
    /// Uses io.papermc.paper.* APIs (compatible via Shim)
    PaperApi,
    /// Uses net.minecraft.* or CraftBukkit internals (risk of breakage)
    UsesNmsWarning,
}

#[derive(Debug, Clone)]
pub struct PluginMetadata {
    pub name: String,
    pub version: String,
    pub description: Option<String>,
    pub author: Option<String>,
    pub main: String,
}

pub struct BytecodeInspector;

impl BytecodeInspector {
    /// Scan JAR bytecode and detect compatibility level
    /// Strategy: scan for banned class name patterns in .class bytecode
    pub fn inspect_jar(jar_path: &Path) -> Result<CompatibilityLevel> {
        let mut file = std::fs::File::open(jar_path)?;
        let metadata = std::fs::metadata(jar_path)?;
        let mut buffer = vec![0; metadata.len() as usize];
        file.read_exact(&mut buffer)?;

        // Parse JAR and scan for class patterns
        let cursor = std::io::Cursor::new(&buffer);
        let mut archive = ZipArchive::new(cursor)?;
        let mut level = CompatibilityLevel::PureBukkit;

        for i in 0..archive.len() {
            let mut entry = archive.by_index(i)?;
            if entry.name()?.ends_with(".class") {
                let mut class_bytes = Vec::new();
                entry.read_to_end(&mut class_bytes)?;

                let class_str = String::from_utf8_lossy(&class_bytes);

                if class_str.contains("net/minecraft/")
                    || class_str.contains("org/bukkit/craftbukkit/")
                {
                    level = CompatibilityLevel::UsesNmsWarning;
                } else if class_str.contains("io/papermc/paper/")
                    && !matches!(level, CompatibilityLevel::UsesNmsWarning)
                {
                    level = CompatibilityLevel::PaperApi;
                }
            }
        }

        Ok(level)
    }

    /// Extract plugin metadata from plugin.yml or paper-plugin.yml
    pub fn extract_metadata(jar_path: &Path) -> Result<PluginMetadata> {
        let file = std::fs::File::open(jar_path)?;
        let reader = std::io::BufReader::new(file);
        let mut archive = ZipArchive::new(reader)?;

        // Try paper-plugin.yml first, fallback to plugin.yml
        let yaml_names = ["paper-plugin.yml", "plugin.yml"];

        for yaml_name in &yaml_names {
            if let Ok(mut entry) = archive.by_name(yaml_name) {
                let mut yaml_content = String::new();
                entry.read_to_string(&mut yaml_content)?;

                if let Ok(metadata) = Self::parse_plugin_yml(&yaml_content) {
                    return Ok(metadata);
                }
            }
        }

        Err(anyhow!("No plugin.yml or paper-plugin.yml found in JAR"))
    }

    fn parse_plugin_yml(yaml_content: &str) -> Result<PluginMetadata> {
        let parsed: serde_yaml::Value = serde_yaml::from_str(yaml_content)?;

        let name = parsed["name"]
            .as_str()
            .ok_or_else(|| anyhow!("Missing 'name' field"))?
            .to_string();

        let version = parsed["version"]
            .as_str()
            .ok_or_else(|| anyhow!("Missing 'version' field"))?
            .to_string();

        let description = parsed["description"].as_str().map(|s| s.to_string());
        let author = parsed["author"].as_str().map(|s| s.to_string());

        let main = parsed["main"]
            .as_str()
            .ok_or_else(|| anyhow!("Missing 'main' field"))?
            .to_string();

        Ok(PluginMetadata {
            name,
            version,
            description,
            author,
            main,
        })
    }

    /// Scan for unsupported method calls and generate compatibility report
    pub fn generate_compatibility_report(jar_path: &Path) -> Result<Vec<String>> {
        let mut file = std::fs::File::open(jar_path)?;
        let metadata = std::fs::metadata(jar_path)?;
        let mut buffer = vec![0; metadata.len() as usize];
        file.read_exact(&mut buffer)?;

        let cursor = std::io::Cursor::new(&buffer);
        let mut archive = ZipArchive::new(cursor)?;
        let mut unsupported_methods = Vec::new();

        for i in 0..archive.len() {
            let mut entry = archive.by_index(i)?;
            if entry.name()?.ends_with(".class") {
                let mut class_bytes = Vec::new();
                entry.read_to_end(&mut class_bytes)?;

                let class_str = String::from_utf8_lossy(&class_bytes);

                if class_str.contains("getHandle") {
                    unsupported_methods.push("Found NMS getHandle() usage".to_string());
                }
                if class_str.contains("nmsVersion") {
                    unsupported_methods.push("Found version-specific NMS method".to_string());
                }
            }
        }

        Ok(unsupported_methods)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use zip::ZipWriter;

    fn create_minimal_jar(path: &Path) -> Result<()> {
        // Create a minimal valid JAR with plugin.yml
        let mut jar = ZipWriter::new(std::fs::File::create(path)?);

        jar.start_file::<_, ()>("plugin.yml", zip::write::FileOptions::default())?;
        jar.write_all(
            b"name: TestPlugin\nversion: 1.0.0\nmain: com.example.TestPlugin\n",
        )?;

        jar.finish()?;
        Ok(())
    }

    #[test]
    fn test_extract_metadata_basic() {
        let temp_dir = tempfile::tempdir().unwrap();
        let jar_path = temp_dir.path().join("test.jar");

        create_minimal_jar(&jar_path).unwrap();
        let metadata = BytecodeInspector::extract_metadata(&jar_path).unwrap();

        assert_eq!(metadata.name, "TestPlugin");
        assert_eq!(metadata.version, "1.0.0");
        assert_eq!(metadata.main, "com.example.TestPlugin");
    }

    #[test]
    fn test_compatibility_level_pure_bukkit() {
        // This test validates that a JAR with no NMS/CraftBukkit references
        // is classified as PureBukkit (integration test with real JAR)
        // Deferred: requires compiled .class bytecode in test resources
    }

    #[test]
    fn test_plugin_config_roundtrip() {
        let temp_dir = tempfile::tempdir().unwrap();
        let jar_path = temp_dir.path().join("test.jar");

        create_minimal_jar(&jar_path).unwrap();
        let metadata = BytecodeInspector::extract_metadata(&jar_path).ok();

        assert!(metadata.is_some());
    }
}
