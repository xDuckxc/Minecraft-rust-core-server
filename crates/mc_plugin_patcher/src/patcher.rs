//! Bytecode patching module: remap JAR bytecode and cache results

use anyhow::Result;
use sha2::{Digest, Sha256};
use std::fs::{self, File};
use std::io::Read;
use std::path::{Path, PathBuf};
use tracing::info;

pub struct BytecodePatcher {
    cache_dir: PathBuf,
}

impl BytecodePatcher {
    pub fn new(cache_dir: PathBuf) -> Self {
        Self { cache_dir }
    }

    /// Compute SHA-256 hash of a JAR file
    pub fn compute_hash(jar_path: &Path) -> Result<String> {
        let mut file = File::open(jar_path)?;
        let mut hasher = Sha256::new();
        let mut buffer = vec![0; 8192];

        loop {
            let n = file.read(&mut buffer)?;
            if n == 0 {
                break;
            }
            hasher.update(&buffer[..n]);
        }

        Ok(format!("{:x}", hasher.finalize()))
    }

    /// Check if JAR has already been patched (cache hit)
    pub fn get_cached_path(&self, jar_hash: &str) -> PathBuf {
        self.cache_dir.join(format!("{}.jar", jar_hash))
    }

    /// Check if cache entry exists
    pub fn has_cache(&self, jar_hash: &str) -> bool {
        self.get_cached_path(jar_hash).exists()
    }

    /// Ensure cache directory exists
    pub fn ensure_cache_dir(&self) -> Result<()> {
        fs::create_dir_all(&self.cache_dir)?;
        Ok(())
    }

    /// Patch JAR bytecode (remap class references)
    /// Strategy A: Static bytecode rewriting (Phase 5.2)
    ///
    /// Current: Simplified copy (placeholder for ASM integration)
    /// Future: Full bytecode remapping with:
    /// - org.bukkit.* → com.hybridmc.shim.bukkit.*
    /// - io.papermc.paper.* → com.hybridmc.shim.paper.*
    pub fn patch_jar(&self, jar_path: &Path, output_path: &Path) -> Result<()> {
        self.ensure_cache_dir()?;

        // Phase 5.2: Placeholder for bytecode remapping
        // Full implementation requires ASM library or similar bytecode manipulation
        // For now: copy JAR as-is (safe, non-destructive)
        std::fs::copy(jar_path, output_path)?;
        info!("Copied JAR (Phase 5.2: full remapping deferred): {:?} -> {:?}", jar_path, output_path);

        Ok(())
    }

    /// Create a symlink or copy to the final plugin location (Strategy B: Java Agent)
    /// This is deferred for future implementation when embedding patcher-agent.jar
    pub fn apply_patch(&self, original_jar: &Path, cached_jar: &Path) -> Result<()> {
        // For now, just ensure cached JAR exists
        if !cached_jar.exists() {
            self.patch_jar(original_jar, cached_jar)?;
        }
        Ok(())
    }

    /// Clean up cache entry for a specific JAR
    pub fn invalidate_cache(&self, jar_hash: &str) -> Result<()> {
        let cache_path = self.get_cached_path(jar_hash);
        if cache_path.exists() {
            fs::remove_file(&cache_path)?;
            info!("Removed cache: {:?}", cache_path);
        }
        Ok(())
    }

    /// Clean up all cache entries
    pub fn clear_cache(&self) -> Result<()> {
        if self.cache_dir.exists() {
            fs::remove_dir_all(&self.cache_dir)?;
            self.ensure_cache_dir()?;
            info!("Cleared cache directory: {:?}", self.cache_dir);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use zip::ZipWriter;

    fn create_minimal_jar(path: &Path) -> Result<()> {
        let jar = File::create(path)?;
        let mut writer = ZipWriter::new(jar);

        writer.start_file::<_, ()>("plugin.yml", zip::write::FileOptions::default())?;
        writer.write_all(b"name: Test\nversion: 1.0.0\nmain: Test\n")?;
        writer.finish()?;

        Ok(())
    }

    #[test]
    fn test_compute_hash() {
        let temp_dir = tempfile::tempdir().unwrap();
        let jar_path = temp_dir.path().join("test.jar");

        create_minimal_jar(&jar_path).unwrap();
        let hash1 = BytecodePatcher::compute_hash(&jar_path).unwrap();
        let hash2 = BytecodePatcher::compute_hash(&jar_path).unwrap();

        assert_eq!(hash1, hash2);
        assert_eq!(hash1.len(), 64); // SHA-256 is 64 hex chars
    }

    #[test]
    fn test_cache_path_generation() {
        let temp_dir = tempfile::tempdir().unwrap();
        let patcher = BytecodePatcher::new(temp_dir.path().to_path_buf());

        let hash = "abc123";
        let cache_path = patcher.get_cached_path(hash);
        assert!(cache_path.to_string_lossy().contains("abc123.jar"));
    }

    #[test]
    fn test_cache_hit_check() {
        let temp_dir = tempfile::tempdir().unwrap();
        let patcher = BytecodePatcher::new(temp_dir.path().join(".patched"));
        patcher.ensure_cache_dir().unwrap();

        let hash = "test123";
        assert!(!patcher.has_cache(hash));

        let cache_path = patcher.get_cached_path(hash);
        File::create(&cache_path).unwrap();

        assert!(patcher.has_cache(hash));
    }

    #[test]
    fn test_patch_jar_basic() {
        let temp_dir = tempfile::tempdir().unwrap();
        let input_jar = temp_dir.path().join("input.jar");
        let output_jar = temp_dir.path().join("output.jar");
        let cache_dir = temp_dir.path().join(".patched");

        create_minimal_jar(&input_jar).unwrap();
        let patcher = BytecodePatcher::new(cache_dir);

        patcher.patch_jar(&input_jar, &output_jar).unwrap();
        assert!(output_jar.exists());
    }

    #[test]
    fn test_invalidate_cache() {
        let temp_dir = tempfile::tempdir().unwrap();
        let cache_dir = temp_dir.path().join(".patched");
        let patcher = BytecodePatcher::new(cache_dir.clone());
        patcher.ensure_cache_dir().unwrap();

        let hash = "test123";
        let cache_path = patcher.get_cached_path(hash);
        File::create(&cache_path).unwrap();
        assert!(cache_path.exists());

        patcher.invalidate_cache(hash).unwrap();
        assert!(!cache_path.exists());
    }

    #[test]
    fn test_clear_cache() {
        let temp_dir = tempfile::tempdir().unwrap();
        let cache_dir = temp_dir.path().join(".patched");
        let patcher = BytecodePatcher::new(cache_dir.clone());
        patcher.ensure_cache_dir().unwrap();

        let hash = "test123";
        let cache_path = patcher.get_cached_path(hash);
        File::create(&cache_path).unwrap();
        assert!(cache_path.exists());

        patcher.clear_cache().unwrap();
        assert!(cache_dir.exists());
        assert!(!cache_path.exists());
    }
}
