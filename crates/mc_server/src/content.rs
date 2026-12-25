//! Server data layout and safe content installation.
//!
//! All paths are resolved lexically against the configured data directory and
//! archive extraction rejects absolute paths, `..` segments, symlinks and
//! oversized archives. These functions perform blocking filesystem work and
//! are called from CLI commands or startup bootstrap, never from the tick loop.

use std::collections::HashSet;
use std::fmt::Write as _;
use std::fs::{self, File};
use std::io::{self, Read};
use std::path::{Path, PathBuf};

use sha1::{Digest, Sha1};
use thiserror::Error;
use uuid::Uuid;
use zip::read::ZipFile;
use zip::ZipArchive;

use crate::config::{
    is_safe_name, normalize_relative_zip_path, validate_world_name, world_dir_for,
};

pub const WORLDS_DIR: &str = "worlds";
pub const PLUGINS_DIR: &str = "plugins";
pub const RESOURCE_PACKS_DIR: &str = "resourcepacks";
pub const DATAPACKS_DIR: &str = "datapacks";
pub const STAGING_DIR: &str = ".staging";
pub const PLUGIN_DESCRIPTOR_FILES: &[&str] = &["plugin.yml", "paper-plugin.yml"];

const MAX_DIRECTORY_ENTRIES: usize = 10_000;
const MAX_ARCHIVE_ENTRIES: usize = 100_000;
const MAX_PACK_META_BYTES: u64 = 1024 * 1024;
const MAX_PLUGIN_DESCRIPTOR_BYTES: u64 = 256 * 1024;
const MAX_LEVEL_DAT_BYTES: u64 = 4 * 1024 * 1024;
const MAX_PLUGIN_ARCHIVE_BYTES: u64 = 512 * 1024 * 1024;
const MAX_PLUGIN_UNCOMPRESSED_BYTES: u64 = 1024 * 1024 * 1024;
const MAX_RESOURCE_PACK_ARCHIVE_BYTES: u64 = 512 * 1024 * 1024;
const MAX_RESOURCE_PACK_UNCOMPRESSED_BYTES: u64 = 2 * 1024 * 1024 * 1024;
const MAX_DATAPACK_ARCHIVE_BYTES: u64 = 2 * 1024 * 1024 * 1024;
const MAX_DATAPACK_UNCOMPRESSED_BYTES: u64 = 4 * 1024 * 1024 * 1024;
const MAX_WORLD_ARCHIVE_BYTES: u64 = 16 * 1024 * 1024 * 1024;
const MAX_WORLD_UNCOMPRESSED_BYTES: u64 = 32 * 1024 * 1024 * 1024;
const MAX_FOLDER_FILES: usize = 100_000;
const MAX_FOLDER_DEPTH: usize = 64;

/// Errors surfaced by layout and content management operations.
#[derive(Debug, Error)]
pub enum ContentError {
    #[error("i/o error: {0}")]
    Io(#[from] io::Error),
    #[error("zip error: {0}")]
    Zip(#[from] zip::result::ZipError),
    #[error("invalid content: {0}")]
    Invalid(String),
    #[error("already exists: {0} (use --force to replace)")]
    AlreadyExists(String),
    #[error("not found: {0}")]
    NotFound(String),
}

/// Paths rooted at `SERVER_DATA_DIR`.
#[derive(Debug, Clone)]
pub struct ServerLayout {
    data_dir: PathBuf,
}

impl ServerLayout {
    #[must_use]
    pub fn new(data_dir: impl Into<PathBuf>) -> Self {
        Self {
            data_dir: data_dir.into(),
        }
    }

    #[must_use]
    pub fn data_dir(&self) -> &Path {
        &self.data_dir
    }

    #[must_use]
    pub fn plugins_dir(&self) -> PathBuf {
        self.data_dir.join(PLUGINS_DIR)
    }

    #[must_use]
    pub fn resourcepacks_dir(&self) -> PathBuf {
        self.data_dir.join(RESOURCE_PACKS_DIR)
    }

    #[must_use]
    pub fn worlds_dir(&self) -> PathBuf {
        self.data_dir.join(WORLDS_DIR)
    }

    #[must_use]
    pub fn staging_dir(&self) -> PathBuf {
        self.data_dir.join(STAGING_DIR)
    }

    #[must_use]
    pub fn world_dir(&self, world_name: &str) -> PathBuf {
        world_dir_for(&self.data_dir, world_name)
    }

    #[must_use]
    pub fn datapacks_dir(&self, world_name: &str) -> PathBuf {
        self.world_dir(world_name).join(DATAPACKS_DIR)
    }

    /// Create the base directory layout and the default `world/` directory.
    pub fn ensure(&self) -> Result<(), ContentError> {
        fs::create_dir_all(&self.data_dir)?;
        fs::create_dir_all(self.plugins_dir())?;
        fs::create_dir_all(self.resourcepacks_dir())?;
        fs::create_dir_all(self.worlds_dir())?;
        fs::create_dir_all(self.world_dir("world"))?;
        Ok(())
    }

    /// Ensure a specific active world directory exists.
    pub fn ensure_world(&self, world_name: &str) -> Result<(), ContentError> {
        validate_world_name(world_name).map_err(ContentError::Invalid)?;
        fs::create_dir_all(self.world_dir(world_name))?;
        Ok(())
    }
}

/// Summary of staged content discovered at startup.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContentSummary {
    pub plugins: Vec<String>,
    pub resource_packs: Vec<String>,
    pub worlds: Vec<String>,
    pub active_world: String,
    pub active_world_dir: PathBuf,
    pub active_world_has_level: bool,
    pub datapacks: Vec<String>,
}

/// Scan the data layout without reading archive contents (fast startup path).
pub fn scan_content(
    layout: &ServerLayout,
    active_world: &str,
) -> Result<ContentSummary, ContentError> {
    validate_world_name(active_world).map_err(ContentError::Invalid)?;
    let plugins = list_files_with_extension(&layout.plugins_dir(), "jar")?;
    let resource_packs = list_files_with_extension(&layout.resourcepacks_dir(), "zip")?;
    let mut worlds = Vec::new();
    if layout.world_dir("world").is_dir() {
        worlds.push("world".to_owned());
    }
    for name in list_directory_names(&layout.worlds_dir())? {
        if is_safe_name(&name) && layout.world_dir(&name).is_dir() {
            worlds.push(name);
        }
    }
    worlds.sort();
    worlds.dedup();
    let active_world_dir = layout.world_dir(active_world);
    let active_world_has_level = active_world_dir.join("level.dat").is_file();
    let datapacks = list_datapack_names(&layout.datapacks_dir(active_world))?;
    Ok(ContentSummary {
        plugins,
        resource_packs,
        worlds,
        active_world: active_world.to_owned(),
        active_world_dir,
        active_world_has_level,
        datapacks,
    })
}

fn list_directory_names(dir: &Path) -> Result<Vec<String>, ContentError> {
    let entries = match fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(err) if err.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(err) => return Err(ContentError::Io(err)),
    };
    let mut names = Vec::new();
    for entry in entries {
        if names.len() >= MAX_DIRECTORY_ENTRIES {
            return Err(ContentError::Invalid(format!(
                "{} has more than {MAX_DIRECTORY_ENTRIES} entries",
                dir.display()
            )));
        }
        let entry = entry?;
        if let Some(name) = entry.file_name().to_str() {
            names.push(name.to_owned());
        }
    }
    names.sort();
    Ok(names)
}

fn list_files_with_extension(dir: &Path, extension: &str) -> Result<Vec<String>, ContentError> {
    let mut names = Vec::new();
    for name in list_directory_names(dir)? {
        let path = dir.join(&name);
        if path.is_file()
            && path
                .extension()
                .and_then(|ext| ext.to_str())
                .is_some_and(|ext| ext.eq_ignore_ascii_case(extension))
        {
            names.push(name);
        }
    }
    Ok(names)
}

fn list_datapack_names(dir: &Path) -> Result<Vec<String>, ContentError> {
    let mut names = Vec::new();
    for name in list_directory_names(dir)? {
        let path = dir.join(&name);
        if path.is_dir() {
            names.push(name);
        } else if path.is_file()
            && path
                .extension()
                .and_then(|ext| ext.to_str())
                .is_some_and(|ext| ext.eq_ignore_ascii_case("zip"))
        {
            if let Some(stem) = path.file_stem().and_then(|stem| stem.to_str()) {
                names.push(stem.to_owned());
            }
        }
    }
    names.sort();
    names.dedup();
    Ok(names)
}

fn validate_name(kind: &str, name: &str) -> Result<(), ContentError> {
    if is_safe_name(name) {
        Ok(())
    } else {
        Err(ContentError::Invalid(format!(
            "{kind} name {name:?} must be 1-64 characters of ASCII letters, digits, '_', '-' or '.', starting with a letter or digit"
        )))
    }
}

fn strip_extension_case_insensitive<'a>(name: &'a str, extension: &str) -> &'a str {
    let Some(start) = name.len().checked_sub(extension.len()) else {
        return name;
    };
    if !name.is_char_boundary(start) {
        return name;
    }
    match name.get(start..) {
        Some(suffix) if suffix.eq_ignore_ascii_case(extension) => name.get(..start).unwrap_or(name),
        _ => name,
    }
}

fn normalize_install_name(kind: &str, raw: &str, extension: &str) -> Result<String, ContentError> {
    let trimmed = raw.trim();
    let base = strip_extension_case_insensitive(trimmed, extension);
    validate_name(kind, base)?;
    Ok(base.to_owned())
}

fn source_stem(kind: &str, source: &Path, extension: &str) -> Result<String, ContentError> {
    let raw = source
        .file_stem()
        .and_then(|stem| stem.to_str())
        .ok_or_else(|| ContentError::Invalid(format!("{kind} source has no usable file name")))?;
    normalize_install_name(kind, raw, extension)
}

fn source_dir_name(kind: &str, source: &Path) -> Result<String, ContentError> {
    let raw = source
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or_else(|| {
            ContentError::Invalid(format!("{kind} source has no usable directory name"))
        })?;
    validate_name(kind, raw)?;
    Ok(raw.to_owned())
}

// ---------------------------------------------------------------------------
// Archive inspection and extraction
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy)]
struct ZipLimits {
    max_archive_bytes: u64,
    max_uncompressed_bytes: u64,
    max_required_bytes: u64,
}

#[derive(Debug)]
struct ZipInspection {
    prefix: Option<String>,
    required_bytes: Vec<u8>,
}

fn validate_zip_entry_name(raw: &str) -> Result<(String, bool), ContentError> {
    if raw.is_empty()
        || raw.contains('\0')
        || raw.contains('\\')
        || raw.contains("//")
        || raw.starts_with('/')
    {
        return Err(ContentError::Invalid(format!(
            "unsafe archive entry path {raw:?}"
        )));
    }
    let is_dir = raw.ends_with('/');
    let trimmed = raw.trim_end_matches('/');
    if trimmed.is_empty() {
        return Err(ContentError::Invalid(format!(
            "unsafe archive entry path {raw:?}"
        )));
    }
    let mut parts = Vec::new();
    for part in trimmed.split('/') {
        if part.is_empty()
            || part == "."
            || part == ".."
            || part.contains(':')
            || part.chars().any(char::is_control)
        {
            return Err(ContentError::Invalid(format!(
                "unsafe archive entry path {raw:?}"
            )));
        }
        parts.push(part);
    }
    Ok((parts.join("/"), is_dir))
}

fn inspect_zip(
    path: &Path,
    required_files: &[&str],
    limits: ZipLimits,
    allow_wrapper: bool,
) -> Result<ZipInspection, ContentError> {
    let metadata = fs::metadata(path)?;
    if !metadata.is_file() {
        return Err(ContentError::Invalid(format!(
            "{} is not a regular file",
            path.display()
        )));
    }
    if metadata.len() > limits.max_archive_bytes {
        return Err(ContentError::Invalid(format!(
            "{} is larger than {} bytes",
            path.display(),
            limits.max_archive_bytes
        )));
    }
    let file = File::open(path)?;
    let mut archive = ZipArchive::new(file)?;
    if archive.len() > MAX_ARCHIVE_ENTRIES {
        return Err(ContentError::Invalid(format!(
            "archive has more than {MAX_ARCHIVE_ENTRIES} entries"
        )));
    }

    let mut entries: Vec<(String, bool)> = Vec::with_capacity(archive.len());
    let mut seen = HashSet::with_capacity(archive.len());
    let mut total_uncompressed: u64 = 0;
    for index in 0..archive.len() {
        let entry = archive.by_index(index)?;
        let raw_name = entry.name()?.into_owned();
        let (normalized, raw_is_dir) = validate_zip_entry_name(&raw_name)?;
        if raw_is_dir != entry.is_dir() {
            return Err(ContentError::Invalid(format!(
                "archive entry {raw_name:?} has an inconsistent directory flag"
            )));
        }
        if entry.encrypted() {
            return Err(ContentError::Invalid(format!(
                "encrypted archive entry {raw_name:?} is not supported"
            )));
        }
        if entry.is_symlink() {
            return Err(ContentError::Invalid(format!(
                "symlink archive entry {raw_name:?} is not allowed"
            )));
        }
        if !entry.is_dir() && !entry.is_file() {
            return Err(ContentError::Invalid(format!(
                "unsupported archive entry type for {raw_name:?}"
            )));
        }
        if !seen.insert(normalized.clone()) {
            return Err(ContentError::Invalid(format!(
                "duplicate archive entry {normalized:?}"
            )));
        }
        total_uncompressed = total_uncompressed
            .checked_add(entry.size())
            .ok_or_else(|| ContentError::Invalid("archive size overflow".into()))?;
        if total_uncompressed > limits.max_uncompressed_bytes {
            return Err(ContentError::Invalid(format!(
                "archive expands beyond {} bytes",
                limits.max_uncompressed_bytes
            )));
        }
        entries.push((normalized, entry.is_dir()));
    }

    let root_candidate = required_files
        .iter()
        .find(|candidate| {
            entries
                .iter()
                .any(|(name, is_dir)| !is_dir && name == **candidate)
        })
        .copied();
    let (prefix, required_name) = if let Some(candidate) = root_candidate {
        (None, candidate.to_owned())
    } else if allow_wrapper {
        let top = entries
            .first()
            .and_then(|(name, _)| name.split('/').next())
            .map(str::to_owned);
        let Some(top) = top else {
            return Err(ContentError::Invalid(
                "archive is empty or missing the required file".into(),
            ));
        };
        let all_under_top = entries.iter().all(|(name, _)| {
            name == &top
                || name
                    .strip_prefix(&top)
                    .is_some_and(|rest| rest.starts_with('/'))
        });
        if !all_under_top {
            return Err(ContentError::Invalid(format!(
                "archive is missing required file(s): {}",
                required_files.join(" or ")
            )));
        }
        let wrapped_candidate = required_files
            .iter()
            .find(|candidate| {
                let full = format!("{top}/{candidate}");
                entries
                    .iter()
                    .any(|(name, is_dir)| !is_dir && name == &full)
            })
            .copied();
        let Some(candidate) = wrapped_candidate else {
            return Err(ContentError::Invalid(format!(
                "archive is missing required file(s): {}",
                required_files.join(" or ")
            )));
        };
        (Some(top), candidate.to_owned())
    } else {
        return Err(ContentError::Invalid(format!(
            "archive is missing required file(s) at its root: {}",
            required_files.join(" or ")
        )));
    };

    let full_required = match &prefix {
        Some(prefix) => format!("{prefix}/{required_name}"),
        None => required_name.clone(),
    };
    let required_index = entries
        .iter()
        .position(|(name, is_dir)| !is_dir && name == &full_required)
        .ok_or_else(|| ContentError::Invalid("required archive entry disappeared".into()))?;
    let required_bytes = {
        let mut entry = archive.by_index(required_index)?;
        read_zip_entry_bounded(&mut entry, limits.max_required_bytes)?
    };
    Ok(ZipInspection {
        prefix,
        required_bytes,
    })
}

fn read_zip_entry_bounded(
    entry: &mut ZipFile<'_, File>,
    max_bytes: u64,
) -> Result<Vec<u8>, ContentError> {
    let declared = entry.size();
    if declared > max_bytes {
        return Err(ContentError::Invalid(format!(
            "archive entry {} is larger than {max_bytes} bytes",
            entry
                .name()
                .map(|name| name.into_owned())
                .unwrap_or_default()
        )));
    }
    let capacity = usize::try_from(declared)
        .map_err(|_| ContentError::Invalid("archive entry is too large".into()))?;
    let mut bytes = vec![0u8; capacity];
    entry.read_exact(&mut bytes)?;
    Ok(bytes)
}

fn extract_zip(
    path: &Path,
    destination: &Path,
    inspection: &ZipInspection,
    limits: ZipLimits,
) -> Result<(), ContentError> {
    let file = File::open(path)?;
    let mut archive = ZipArchive::new(file)?;
    fs::create_dir_all(destination)?;
    let mut total_written: u64 = 0;
    for index in 0..archive.len() {
        let mut entry = archive.by_index(index)?;
        let raw_name = entry.name()?.into_owned();
        let (normalized, _) = validate_zip_entry_name(&raw_name)?;
        if entry.encrypted() || entry.is_symlink() {
            return Err(ContentError::Invalid(format!(
                "unsafe archive entry {raw_name:?}"
            )));
        }
        let relative = if let Some(prefix) = &inspection.prefix {
            if normalized == *prefix {
                continue;
            }
            let prefix_with_slash = format!("{prefix}/");
            match normalized.strip_prefix(&prefix_with_slash) {
                Some(rest) if !rest.is_empty() => rest,
                _ => {
                    return Err(ContentError::Invalid(format!(
                        "archive entry {raw_name:?} escapes the wrapper directory"
                    )));
                }
            }
        } else {
            normalized.as_str()
        };
        let target = destination.join(relative);
        if entry.is_dir() {
            fs::create_dir_all(&target)?;
            continue;
        }
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent)?;
        }
        let declared = entry.size();
        let mut output = File::create(&target)?;
        let mut limited = (&mut entry).take(declared.saturating_add(1));
        let copied = io::copy(&mut limited, &mut output)?;
        if copied != declared {
            return Err(ContentError::Invalid(format!(
                "archive entry {raw_name:?} was truncated or exceeded its declared size"
            )));
        }
        total_written = total_written
            .checked_add(copied)
            .ok_or_else(|| ContentError::Invalid("archive size overflow".into()))?;
        if total_written > limits.max_uncompressed_bytes {
            return Err(ContentError::Invalid(format!(
                "archive expands beyond {} bytes",
                limits.max_uncompressed_bytes
            )));
        }
    }
    Ok(())
}

fn validate_pack_meta(bytes: &[u8]) -> Result<(), ContentError> {
    let value: serde_json::Value = serde_json::from_slice(bytes)
        .map_err(|err| ContentError::Invalid(format!("pack.mcmeta is not valid JSON: {err}")))?;
    let Some(object) = value.as_object() else {
        return Err(ContentError::Invalid(
            "pack.mcmeta must contain a JSON object".into(),
        ));
    };
    if !object.get("pack").is_some_and(serde_json::Value::is_object) {
        return Err(ContentError::Invalid(
            "pack.mcmeta must contain a `pack` object".into(),
        ));
    }
    Ok(())
}

fn validate_plugin_descriptor(bytes: &[u8]) -> Result<(), ContentError> {
    let text = std::str::from_utf8(bytes)
        .map_err(|_| ContentError::Invalid("plugin descriptor is not valid UTF-8".into()))?;
    let has_name = text.lines().any(|line| {
        let line = line.trim();
        line.starts_with("name:") && !line.trim_start_matches("name:").trim().is_empty()
    });
    let has_main = text.lines().any(|line| {
        let line = line.trim();
        line.starts_with("main:") && !line.trim_start_matches("main:").trim().is_empty()
    });
    if !has_name || !has_main {
        return Err(ContentError::Invalid(
            "plugin descriptor must define non-empty `name:` and `main:` entries".into(),
        ));
    }
    Ok(())
}

fn validate_level_dat(bytes: &[u8]) -> Result<(), ContentError> {
    if bytes.is_empty() {
        return Err(ContentError::Invalid("level.dat is empty".into()));
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Staging and atomic file helpers
// ---------------------------------------------------------------------------

struct StagingDir {
    path: PathBuf,
    keep: bool,
}

impl StagingDir {
    fn create(layout: &ServerLayout, label: &str) -> Result<Self, ContentError> {
        let root = layout.staging_dir();
        fs::create_dir_all(&root)?;
        let path = root.join(format!("{label}-{}", Uuid::new_v4()));
        fs::create_dir(&path)?;
        Ok(Self { path, keep: false })
    }

    fn path(&self) -> &Path {
        &self.path
    }

    fn keep(mut self) {
        self.keep = true;
    }
}

impl Drop for StagingDir {
    fn drop(&mut self) {
        if !self.keep {
            let _ = fs::remove_dir_all(&self.path);
        }
    }
}

fn copy_file_atomic(source: &Path, target: &Path, force: bool) -> Result<(), ContentError> {
    let metadata = fs::metadata(source)?;
    if !metadata.is_file() {
        return Err(ContentError::Invalid(format!(
            "{} is not a regular file",
            source.display()
        )));
    }
    if target.exists() && !force {
        return Err(ContentError::AlreadyExists(target.display().to_string()));
    }
    let parent = target
        .parent()
        .ok_or_else(|| ContentError::Invalid("target has no parent directory".into()))?;
    fs::create_dir_all(parent)?;
    let file_name = target
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("content");
    let temp = parent.join(format!(
        ".{file_name}.tmp-{}-{}",
        std::process::id(),
        Uuid::new_v4()
    ));
    let result = (|| -> Result<(), ContentError> {
        fs::copy(source, &temp)?;
        if target.exists() {
            if target.is_dir() {
                return Err(ContentError::Invalid(format!(
                    "{} is a directory",
                    target.display()
                )));
            }
            fs::remove_file(target)?;
        }
        fs::rename(&temp, target)?;
        Ok(())
    })();
    if result.is_err() {
        let _ = fs::remove_file(&temp);
    }
    result
}

fn validate_source_directory(
    root: &Path,
    required_file: &str,
    max_files: usize,
    max_bytes: u64,
) -> Result<(), ContentError> {
    let metadata = fs::symlink_metadata(root)?;
    if metadata.file_type().is_symlink() || !metadata.is_dir() {
        return Err(ContentError::Invalid(format!(
            "{} is not a regular directory",
            root.display()
        )));
    }
    let required = root.join(required_file);
    let required_meta = fs::symlink_metadata(&required).map_err(|_| {
        ContentError::Invalid(format!(
            "{} is missing required file {required_file}",
            root.display()
        ))
    })?;
    if required_meta.file_type().is_symlink() || !required_meta.is_file() {
        return Err(ContentError::Invalid(format!(
            "{} must be a regular file",
            required.display()
        )));
    }
    let mut stack = vec![(PathBuf::new(), 0usize)];
    let mut files = 0usize;
    let mut bytes = 0u64;
    while let Some((relative, depth)) = stack.pop() {
        if depth > MAX_FOLDER_DEPTH {
            return Err(ContentError::Invalid(
                "source directory is nested too deeply".into(),
            ));
        }
        let dir = root.join(&relative);
        for entry in fs::read_dir(&dir)? {
            let entry = entry?;
            let child_relative = relative.join(entry.file_name());
            let meta = fs::symlink_metadata(entry.path())?;
            if meta.file_type().is_symlink() {
                return Err(ContentError::Invalid(format!(
                    "symlink {} is not allowed in content directories",
                    child_relative.display()
                )));
            }
            if meta.is_dir() {
                stack.push((child_relative, depth.saturating_add(1)));
            } else if meta.is_file() {
                files = files.saturating_add(1);
                if files > max_files {
                    return Err(ContentError::Invalid(format!(
                        "source directory has more than {max_files} files"
                    )));
                }
                bytes = bytes.saturating_add(meta.len());
                if bytes > max_bytes {
                    return Err(ContentError::Invalid(format!(
                        "source directory is larger than {max_bytes} bytes"
                    )));
                }
            } else {
                return Err(ContentError::Invalid(format!(
                    "unsupported file type at {}",
                    child_relative.display()
                )));
            }
        }
    }
    Ok(())
}

fn copy_directory_contents(source: &Path, destination: &Path) -> Result<(), ContentError> {
    fs::create_dir_all(destination)?;
    let mut stack = vec![PathBuf::new()];
    while let Some(relative) = stack.pop() {
        let source_dir = source.join(&relative);
        let destination_dir = destination.join(&relative);
        fs::create_dir_all(&destination_dir)?;
        for entry in fs::read_dir(&source_dir)? {
            let entry = entry?;
            let child_relative = relative.join(entry.file_name());
            let meta = fs::symlink_metadata(entry.path())?;
            if meta.file_type().is_symlink() {
                return Err(ContentError::Invalid(format!(
                    "symlink {} is not allowed in content directories",
                    child_relative.display()
                )));
            }
            if meta.is_dir() {
                stack.push(child_relative);
            } else if meta.is_file() {
                fs::copy(entry.path(), destination.join(&child_relative))?;
            } else {
                return Err(ContentError::Invalid(format!(
                    "unsupported file type at {}",
                    child_relative.display()
                )));
            }
        }
    }
    Ok(())
}

fn replace_directory(
    staging: StagingDir,
    target: &Path,
    force: bool,
) -> Result<bool, ContentError> {
    let existed = target.exists();
    if target.exists() {
        if target.is_dir() && fs::read_dir(target)?.next().is_none() {
            fs::remove_dir(target)?;
        } else if force {
            let backup = staging
                .path()
                .parent()
                .ok_or_else(|| ContentError::Invalid("staging path has no parent".into()))?
                .join(format!("backup-{}", Uuid::new_v4()));
            fs::rename(target, &backup)?;
            if let Err(err) = fs::rename(staging.path(), target) {
                let _ = fs::rename(&backup, target);
                return Err(ContentError::Io(err));
            }
            staging.keep();
            let _ = fs::remove_dir_all(&backup);
            return Ok(true);
        } else {
            return Err(ContentError::AlreadyExists(target.display().to_string()));
        }
    }
    if let Some(parent) = target.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::rename(staging.path(), target)?;
    staging.keep();
    Ok(existed)
}

// ---------------------------------------------------------------------------
// Plugins
// ---------------------------------------------------------------------------

/// Installed plugin metadata.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PluginEntry {
    pub name: String,
    pub file_name: String,
    pub bytes: u64,
}

/// Install a Bukkit/Paper plugin JAR into `${SERVER_DATA_DIR}/plugins/`.
pub fn install_plugin(
    layout: &ServerLayout,
    source: &Path,
    name: Option<&str>,
    force: bool,
) -> Result<PluginEntry, ContentError> {
    let normalized_name = match name {
        Some(raw) => normalize_install_name("plugin", raw, ".jar")?,
        None => source_stem("plugin", source, ".jar")?,
    };
    let inspection = inspect_zip(
        source,
        PLUGIN_DESCRIPTOR_FILES,
        ZipLimits {
            max_archive_bytes: MAX_PLUGIN_ARCHIVE_BYTES,
            max_uncompressed_bytes: MAX_PLUGIN_UNCOMPRESSED_BYTES,
            max_required_bytes: MAX_PLUGIN_DESCRIPTOR_BYTES,
        },
        false,
    )?;
    validate_plugin_descriptor(&inspection.required_bytes)?;
    let plugins_dir = layout.plugins_dir();
    fs::create_dir_all(&plugins_dir)?;
    let file_name = format!("{normalized_name}.jar");
    let target = plugins_dir.join(&file_name);
    copy_file_atomic(source, &target, force)?;
    let bytes = fs::metadata(&target)?.len();
    Ok(PluginEntry {
        name: normalized_name,
        file_name,
        bytes,
    })
}

/// List installed plugin JARs.
pub fn list_plugins(layout: &ServerLayout) -> Result<Vec<PluginEntry>, ContentError> {
    let dir = layout.plugins_dir();
    let mut entries = Vec::new();
    for file_name in list_files_with_extension(&dir, "jar")? {
        let path = dir.join(&file_name);
        let name = path
            .file_stem()
            .and_then(|stem| stem.to_str())
            .unwrap_or(&file_name)
            .to_owned();
        entries.push(PluginEntry {
            name,
            file_name,
            bytes: fs::metadata(&path)?.len(),
        });
    }
    Ok(entries)
}

/// Remove an installed plugin JAR.
pub fn remove_plugin(layout: &ServerLayout, name: &str) -> Result<PathBuf, ContentError> {
    let normalized = normalize_install_name("plugin", name, ".jar")?;
    let path = layout.plugins_dir().join(format!("{normalized}.jar"));
    if !path.is_file() {
        return Err(ContentError::NotFound(format!("plugin {normalized}")));
    }
    fs::remove_file(&path)?;
    Ok(path)
}

// ---------------------------------------------------------------------------
// Resource packs
// ---------------------------------------------------------------------------

/// Installed resource pack metadata.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResourcePackEntry {
    pub name: String,
    pub file_name: String,
    pub bytes: u64,
}

/// Installed and hashed local resource pack.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InstalledResourcePack {
    pub name: String,
    pub file_name: String,
    pub relative_path: String,
    pub path: PathBuf,
    pub sha1: String,
    pub bytes: u64,
}

/// Install a resource pack zip into `${SERVER_DATA_DIR}/resourcepacks/`.
pub fn install_resource_pack(
    layout: &ServerLayout,
    source: &Path,
    name: Option<&str>,
    force: bool,
) -> Result<InstalledResourcePack, ContentError> {
    let normalized_name = match name {
        Some(raw) => normalize_install_name("resource pack", raw, ".zip")?,
        None => source_stem("resource pack", source, ".zip")?,
    };
    let inspection = inspect_zip(
        source,
        &["pack.mcmeta"],
        ZipLimits {
            max_archive_bytes: MAX_RESOURCE_PACK_ARCHIVE_BYTES,
            max_uncompressed_bytes: MAX_RESOURCE_PACK_UNCOMPRESSED_BYTES,
            max_required_bytes: MAX_PACK_META_BYTES,
        },
        false,
    )?;
    validate_pack_meta(&inspection.required_bytes)?;
    let dir = layout.resourcepacks_dir();
    fs::create_dir_all(&dir)?;
    let file_name = format!("{normalized_name}.zip");
    let target = dir.join(&file_name);
    copy_file_atomic(source, &target, force)?;
    let sha1 = sha1_file(&target)?;
    let bytes = fs::metadata(&target)?.len();
    Ok(InstalledResourcePack {
        name: normalized_name,
        file_name: file_name.clone(),
        relative_path: format!("{RESOURCE_PACKS_DIR}/{file_name}"),
        path: target,
        sha1,
        bytes,
    })
}

/// Validate and hash an already-installed resource pack for activation.
pub fn activate_resource_pack(
    layout: &ServerLayout,
    name: &str,
) -> Result<InstalledResourcePack, ContentError> {
    let normalized_name = normalize_install_name("resource pack", name, ".zip")?;
    let file_name = format!("{normalized_name}.zip");
    let target = layout.resourcepacks_dir().join(&file_name);
    if !target.is_file() {
        return Err(ContentError::NotFound(format!(
            "resource pack {normalized_name}"
        )));
    }
    let inspection = inspect_zip(
        &target,
        &["pack.mcmeta"],
        ZipLimits {
            max_archive_bytes: MAX_RESOURCE_PACK_ARCHIVE_BYTES,
            max_uncompressed_bytes: MAX_RESOURCE_PACK_UNCOMPRESSED_BYTES,
            max_required_bytes: MAX_PACK_META_BYTES,
        },
        false,
    )?;
    validate_pack_meta(&inspection.required_bytes)?;
    let sha1 = sha1_file(&target)?;
    let bytes = fs::metadata(&target)?.len();
    Ok(InstalledResourcePack {
        name: normalized_name,
        file_name: file_name.clone(),
        relative_path: format!("{RESOURCE_PACKS_DIR}/{file_name}"),
        path: target,
        sha1,
        bytes,
    })
}

/// List installed resource pack zips.
pub fn list_resource_packs(layout: &ServerLayout) -> Result<Vec<ResourcePackEntry>, ContentError> {
    let dir = layout.resourcepacks_dir();
    let mut entries = Vec::new();
    for file_name in list_files_with_extension(&dir, "zip")? {
        let path = dir.join(&file_name);
        let name = path
            .file_stem()
            .and_then(|stem| stem.to_str())
            .unwrap_or(&file_name)
            .to_owned();
        entries.push(ResourcePackEntry {
            name,
            file_name,
            bytes: fs::metadata(&path)?.len(),
        });
    }
    Ok(entries)
}

/// Remove an installed resource pack zip.
pub fn remove_resource_pack(layout: &ServerLayout, name: &str) -> Result<PathBuf, ContentError> {
    let normalized = normalize_install_name("resource pack", name, ".zip")?;
    let path = layout.resourcepacks_dir().join(format!("{normalized}.zip"));
    if !path.is_file() {
        return Err(ContentError::NotFound(format!(
            "resource pack {normalized}"
        )));
    }
    fs::remove_file(&path)?;
    Ok(path)
}

/// Compute the lowercase SHA-1 hex digest of a file using a fixed 64 KiB buffer.
pub fn sha1_file(path: &Path) -> Result<String, ContentError> {
    let mut file = File::open(path)?;
    let mut hasher = Sha1::new();
    let mut buffer = [0u8; 64 * 1024];
    loop {
        let read = file.read(&mut buffer)?;
        if read == 0 {
            break;
        }
        let Some(chunk) = buffer.get(..read) else {
            return Err(ContentError::Invalid("sha1 read buffer overflow".into()));
        };
        hasher.update(chunk);
    }
    let digest = hasher.finalize();
    let mut out = String::with_capacity(40);
    for byte in digest {
        let _ = write!(&mut out, "{byte:02x}");
    }
    Ok(out)
}

/// Verified local resource pack path used by the built-in HTTP server.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvedResourcePack {
    pub canonical_path: PathBuf,
    pub file_name: String,
    pub sha1: String,
    pub bytes: u64,
}

/// Resolve `RESOURCE_PACK_PATH` under the canonical data directory and verify
/// its SHA-1 before the server starts serving it.
pub fn resolve_local_resource_pack(
    data_dir: &Path,
    relative_path: &str,
    expected_sha1: &str,
) -> Result<ResolvedResourcePack, ContentError> {
    let normalized = normalize_relative_zip_path(relative_path).map_err(ContentError::Invalid)?;
    let canonical_root = fs::canonicalize(data_dir).map_err(|err| {
        ContentError::Invalid(format!(
            "cannot canonicalize data directory {}: {err}",
            data_dir.display()
        ))
    })?;
    let candidate = canonical_root.join(&normalized);
    let canonical_path = fs::canonicalize(&candidate).map_err(|err| {
        ContentError::Invalid(format!(
            "resource pack {} is not readable: {err}",
            candidate.display()
        ))
    })?;
    if !canonical_path.starts_with(&canonical_root) {
        return Err(ContentError::Invalid(format!(
            "resource pack path {} escapes the data directory",
            candidate.display()
        )));
    }
    let metadata = fs::metadata(&canonical_path)?;
    if !metadata.is_file() {
        return Err(ContentError::Invalid(format!(
            "resource pack {} is not a regular file",
            canonical_path.display()
        )));
    }
    let sha1 = sha1_file(&canonical_path)?;
    if !sha1.eq_ignore_ascii_case(expected_sha1) {
        return Err(ContentError::Invalid(format!(
            "resource pack SHA-1 mismatch for {}: configured {expected_sha1}, actual {sha1}",
            canonical_path.display()
        )));
    }
    let file_name = normalized
        .rsplit('/')
        .next()
        .ok_or_else(|| ContentError::Invalid("resource pack path has no file name".into()))?
        .to_owned();
    Ok(ResolvedResourcePack {
        canonical_path,
        file_name,
        sha1,
        bytes: metadata.len(),
    })
}

// ---------------------------------------------------------------------------
// Datapacks
// ---------------------------------------------------------------------------

/// Installed datapack metadata.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DatapackEntry {
    pub name: String,
    pub is_zip: bool,
    pub path: PathBuf,
    pub bytes: Option<u64>,
}

/// Install a datapack zip or folder into the selected world's `datapacks/`.
pub fn install_datapack(
    layout: &ServerLayout,
    world_name: &str,
    source: &Path,
    name: Option<&str>,
    force: bool,
) -> Result<DatapackEntry, ContentError> {
    validate_world_name(world_name).map_err(ContentError::Invalid)?;
    let world_dir = layout.world_dir(world_name);
    if !world_dir.is_dir() {
        return Err(ContentError::NotFound(format!(
            "world {world_name} (import it first or use the default world)"
        )));
    }
    let datapacks_dir = layout.datapacks_dir(world_name);
    fs::create_dir_all(&datapacks_dir)?;
    let source_meta = fs::symlink_metadata(source)?;
    if source_meta.is_dir() {
        let normalized_name = match name {
            Some(raw) => normalize_install_name("datapack", raw, ".zip")?,
            None => source_dir_name("datapack", source)?,
        };
        validate_source_directory(
            source,
            "pack.mcmeta",
            MAX_FOLDER_FILES,
            MAX_DATAPACK_UNCOMPRESSED_BYTES,
        )?;
        let meta_bytes = fs::read(source.join("pack.mcmeta"))?;
        validate_pack_meta(&meta_bytes)?;
        let target = datapacks_dir.join(&normalized_name);
        let conflicting_zip = datapacks_dir.join(format!("{normalized_name}.zip"));
        if (target.exists() || conflicting_zip.exists()) && !force {
            return Err(ContentError::AlreadyExists(format!(
                "datapack {normalized_name}"
            )));
        }
        let staging = StagingDir::create(layout, "datapack")?;
        copy_directory_contents(source, staging.path())?;
        if conflicting_zip.exists() {
            fs::remove_file(&conflicting_zip)?;
        }
        replace_directory(staging, &target, force)?;
        Ok(DatapackEntry {
            name: normalized_name,
            is_zip: false,
            path: target,
            bytes: None,
        })
    } else if source_meta.is_file() {
        let normalized_name = match name {
            Some(raw) => normalize_install_name("datapack", raw, ".zip")?,
            None => source_stem("datapack", source, ".zip")?,
        };
        let inspection = inspect_zip(
            source,
            &["pack.mcmeta"],
            ZipLimits {
                max_archive_bytes: MAX_DATAPACK_ARCHIVE_BYTES,
                max_uncompressed_bytes: MAX_DATAPACK_UNCOMPRESSED_BYTES,
                max_required_bytes: MAX_PACK_META_BYTES,
            },
            false,
        )?;
        validate_pack_meta(&inspection.required_bytes)?;
        let target = datapacks_dir.join(format!("{normalized_name}.zip"));
        let conflicting_dir = datapacks_dir.join(&normalized_name);
        if (target.exists() || conflicting_dir.exists()) && !force {
            return Err(ContentError::AlreadyExists(format!(
                "datapack {normalized_name}"
            )));
        }
        if conflicting_dir.exists() {
            fs::remove_dir_all(&conflicting_dir)?;
        }
        copy_file_atomic(source, &target, force)?;
        let bytes = fs::metadata(&target)?.len();
        Ok(DatapackEntry {
            name: normalized_name,
            is_zip: true,
            path: target,
            bytes: Some(bytes),
        })
    } else {
        Err(ContentError::Invalid(format!(
            "{} is not a regular file or directory",
            source.display()
        )))
    }
}

/// List datapacks installed for a world.
pub fn list_datapacks(
    layout: &ServerLayout,
    world_name: &str,
) -> Result<Vec<DatapackEntry>, ContentError> {
    validate_world_name(world_name).map_err(ContentError::Invalid)?;
    let dir = layout.datapacks_dir(world_name);
    let mut entries = Vec::new();
    for name in list_directory_names(&dir)? {
        let path = dir.join(&name);
        if path.is_dir() {
            entries.push(DatapackEntry {
                name,
                is_zip: false,
                path,
                bytes: None,
            });
        } else if path.is_file()
            && path
                .extension()
                .and_then(|ext| ext.to_str())
                .is_some_and(|ext| ext.eq_ignore_ascii_case("zip"))
        {
            let Some(stem) = path.file_stem().and_then(|stem| stem.to_str()) else {
                continue;
            };
            entries.push(DatapackEntry {
                name: stem.to_owned(),
                is_zip: true,
                path: path.clone(),
                bytes: Some(fs::metadata(&path)?.len()),
            });
        }
    }
    entries.sort_by(|left, right| left.name.cmp(&right.name));
    Ok(entries)
}

/// Remove a datapack zip or folder from a world.
pub fn remove_datapack(
    layout: &ServerLayout,
    world_name: &str,
    name: &str,
) -> Result<PathBuf, ContentError> {
    validate_world_name(world_name).map_err(ContentError::Invalid)?;
    let normalized = normalize_install_name("datapack", name, ".zip")?;
    let dir = layout.datapacks_dir(world_name);
    let zip_path = dir.join(format!("{normalized}.zip"));
    let folder_path = dir.join(&normalized);
    let mut removed = None;
    if zip_path.is_file() {
        fs::remove_file(&zip_path)?;
        removed = Some(zip_path);
    }
    if folder_path.is_dir() {
        fs::remove_dir_all(&folder_path)?;
        if removed.is_none() {
            removed = Some(folder_path);
        }
    }
    removed.ok_or_else(|| ContentError::NotFound(format!("datapack {normalized}")))
}

// ---------------------------------------------------------------------------
// Worlds
// ---------------------------------------------------------------------------

/// Installed world metadata.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorldEntry {
    pub name: String,
    pub path: PathBuf,
    pub active: bool,
    pub has_level: bool,
}

/// Result of importing a world.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImportedWorld {
    pub name: String,
    pub path: PathBuf,
    pub replaced: bool,
}

/// List the default world and named worlds under `worlds/`.
pub fn list_worlds(
    layout: &ServerLayout,
    active_world: &str,
) -> Result<Vec<WorldEntry>, ContentError> {
    validate_world_name(active_world).map_err(ContentError::Invalid)?;
    let mut names = Vec::new();
    if layout.world_dir("world").is_dir() {
        names.push("world".to_owned());
    }
    for name in list_directory_names(&layout.worlds_dir())? {
        if is_safe_name(&name) && layout.world_dir(&name).is_dir() {
            names.push(name);
        }
    }
    names.sort();
    names.dedup();
    Ok(names
        .into_iter()
        .map(|name| {
            let path = layout.world_dir(&name);
            let has_level = path.join("level.dat").is_file();
            WorldEntry {
                active: name == active_world,
                name,
                path,
                has_level,
            }
        })
        .collect())
}

/// Import a world directory or zip archive into `world/` or `worlds/<name>/`.
pub fn import_world(
    layout: &ServerLayout,
    source: &Path,
    name: Option<&str>,
    force: bool,
) -> Result<ImportedWorld, ContentError> {
    let source_meta = fs::symlink_metadata(source)?;
    let normalized_name = match name {
        Some(raw) => normalize_install_name("world", raw, ".zip")?,
        None if source_meta.is_dir() => source_dir_name("world", source)?,
        None => source_stem("world", source, ".zip")?,
    };
    validate_world_name(&normalized_name).map_err(ContentError::Invalid)?;
    let staging = StagingDir::create(layout, "world")?;
    if source_meta.is_dir() {
        validate_source_directory(
            source,
            "level.dat",
            MAX_FOLDER_FILES,
            MAX_WORLD_UNCOMPRESSED_BYTES,
        )?;
        let level_bytes = fs::read(source.join("level.dat"))?;
        validate_level_dat(&level_bytes)?;
        copy_directory_contents(source, staging.path())?;
    } else if source_meta.is_file() {
        let inspection = inspect_zip(
            source,
            &["level.dat"],
            ZipLimits {
                max_archive_bytes: MAX_WORLD_ARCHIVE_BYTES,
                max_uncompressed_bytes: MAX_WORLD_UNCOMPRESSED_BYTES,
                max_required_bytes: MAX_LEVEL_DAT_BYTES,
            },
            true,
        )?;
        validate_level_dat(&inspection.required_bytes)?;
        extract_zip(
            source,
            staging.path(),
            &inspection,
            ZipLimits {
                max_archive_bytes: MAX_WORLD_ARCHIVE_BYTES,
                max_uncompressed_bytes: MAX_WORLD_UNCOMPRESSED_BYTES,
                max_required_bytes: MAX_LEVEL_DAT_BYTES,
            },
        )?;
    } else {
        return Err(ContentError::Invalid(format!(
            "{} is not a regular file or directory",
            source.display()
        )));
    }
    if !staging.path().join("level.dat").is_file() {
        return Err(ContentError::Invalid(
            "imported world is missing level.dat".into(),
        ));
    }
    let target = layout.world_dir(&normalized_name);
    if let Some(parent) = target.parent() {
        fs::create_dir_all(parent)?;
    }
    let replaced = replace_directory(staging, &target, force)?;
    Ok(ImportedWorld {
        name: normalized_name,
        path: target,
        replaced,
    })
}

/// Remove a non-active world directory.
pub fn remove_world(
    layout: &ServerLayout,
    name: &str,
    active_world: &str,
) -> Result<PathBuf, ContentError> {
    validate_world_name(name).map_err(ContentError::Invalid)?;
    if name == active_world {
        return Err(ContentError::Invalid(format!(
            "world {name} is active; switch with `world use <other>` before removing it"
        )));
    }
    let target = layout.world_dir(name);
    if !target.is_dir() {
        return Err(ContentError::NotFound(format!("world {name}")));
    }
    fs::remove_dir_all(&target)?;
    Ok(target)
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]
mod tests {
    use super::*;
    use std::io::Write;
    use zip::write::SimpleFileOptions;
    use zip::ZipWriter;

    fn temp_dir(label: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("hybridmc-content-{label}-{}", Uuid::new_v4()));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn write_zip(path: &Path, entries: &[(&str, &[u8])]) {
        let file = File::create(path).unwrap();
        let mut writer = ZipWriter::new(file);
        let options = SimpleFileOptions::default();
        for (name, bytes) in entries {
            if name.ends_with('/') {
                writer.add_directory(*name, options).unwrap();
            } else {
                writer.start_file(*name, options).unwrap();
                writer.write_all(bytes).unwrap();
            }
        }
        writer.finish().unwrap();
    }

    fn pack_meta() -> &'static [u8] {
        br#"{"pack":{"pack_format":15,"description":"test"}}"#
    }

    fn plugin_yml() -> &'static [u8] {
        b"name: TestPlugin\nversion: 1.0\nmain: com.example.TestPlugin\n"
    }

    #[test]
    fn layout_ensure_creates_expected_directories() {
        let dir = temp_dir("layout");
        let layout = ServerLayout::new(&dir);
        layout.ensure().unwrap();
        layout.ensure_world("survival").unwrap();
        assert!(dir.join("world").is_dir());
        assert!(dir.join("worlds/survival").is_dir());
        assert!(dir.join("plugins").is_dir());
        assert!(dir.join("resourcepacks").is_dir());
        let summary = scan_content(&layout, "survival").unwrap();
        assert_eq!(summary.worlds, vec!["survival", "world"]);
        assert_eq!(summary.active_world, "survival");
        assert!(!summary.active_world_has_level);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn installs_lists_and_removes_plugin() {
        let dir = temp_dir("plugin");
        let layout = ServerLayout::new(&dir);
        layout.ensure().unwrap();
        let source = dir.join("MyPlugin.jar");
        write_zip(
            &source,
            &[("plugin.yml", plugin_yml()), ("a/B.class", b"x")],
        );
        let installed = install_plugin(&layout, &source, None, false).unwrap();
        assert_eq!(installed.name, "MyPlugin");
        assert_eq!(installed.file_name, "MyPlugin.jar");
        assert!(dir.join("plugins/MyPlugin.jar").is_file());
        assert!(matches!(
            install_plugin(&layout, &source, None, false),
            Err(ContentError::AlreadyExists(_))
        ));
        assert!(install_plugin(&layout, &source, Some("Other"), true).is_ok());
        let listed = list_plugins(&layout).unwrap();
        assert_eq!(listed.len(), 2);
        assert!(listed.iter().any(|entry| entry.name == "Other"));
        remove_plugin(&layout, "Other.jar").unwrap();
        assert_eq!(list_plugins(&layout).unwrap().len(), 1);
        assert!(matches!(
            remove_plugin(&layout, "missing"),
            Err(ContentError::NotFound(_))
        ));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn rejects_plugin_without_descriptor_or_with_traversal() {
        let dir = temp_dir("plugin-bad");
        let layout = ServerLayout::new(&dir);
        layout.ensure().unwrap();
        let no_descriptor = dir.join("bad.jar");
        write_zip(&no_descriptor, &[("a.txt", b"hello")]);
        assert!(install_plugin(&layout, &no_descriptor, None, false).is_err());

        let traversal = dir.join("evil.jar");
        write_zip(
            &traversal,
            &[("plugin.yml", plugin_yml()), ("../escape.txt", b"bad")],
        );
        assert!(install_plugin(&layout, &traversal, None, false).is_err());
        assert!(!dir.join("escape.txt").exists());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn installs_resource_pack_and_computes_sha1() {
        let dir = temp_dir("pack");
        let layout = ServerLayout::new(&dir);
        layout.ensure().unwrap();
        let source = dir.join("MyPack.zip");
        write_zip(
            &source,
            &[("pack.mcmeta", pack_meta()), ("assets/a.txt", b"x")],
        );
        let installed = install_resource_pack(&layout, &source, None, false).unwrap();
        assert_eq!(installed.name, "MyPack");
        assert_eq!(installed.relative_path, "resourcepacks/MyPack.zip");
        assert_eq!(installed.sha1.len(), 40);
        assert_eq!(installed.sha1, sha1_file(&installed.path).unwrap());
        assert_eq!(list_resource_packs(&layout).unwrap().len(), 1);
        let activated = activate_resource_pack(&layout, "MyPack").unwrap();
        assert_eq!(activated.sha1, installed.sha1);
        let resolved =
            resolve_local_resource_pack(&dir, &installed.relative_path, &installed.sha1).unwrap();
        assert_eq!(resolved.file_name, "MyPack.zip");
        assert!(
            resolve_local_resource_pack(&dir, &installed.relative_path, &"0".repeat(40)).is_err()
        );
        remove_resource_pack(&layout, "MyPack").unwrap();
        assert!(list_resource_packs(&layout).unwrap().is_empty());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn rejects_resource_pack_without_pack_mcmeta() {
        let dir = temp_dir("pack-bad");
        let layout = ServerLayout::new(&dir);
        layout.ensure().unwrap();
        let source = dir.join("bad.zip");
        write_zip(&source, &[("assets/a.txt", b"x")]);
        assert!(install_resource_pack(&layout, &source, None, false).is_err());
        let bad_json = dir.join("bad-json.zip");
        write_zip(&bad_json, &[("pack.mcmeta", b"not json")]);
        assert!(install_resource_pack(&layout, &bad_json, None, false).is_err());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn installs_datapack_zip_and_folder() {
        let dir = temp_dir("datapack");
        let layout = ServerLayout::new(&dir);
        layout.ensure().unwrap();
        let zip_source = dir.join("ZipPack.zip");
        write_zip(
            &zip_source,
            &[
                ("pack.mcmeta", pack_meta()),
                ("data/test/functions/a.mcfunction", b"say hi"),
            ],
        );
        let installed = install_datapack(&layout, "world", &zip_source, None, false).unwrap();
        assert_eq!(installed.name, "ZipPack");
        assert!(installed.is_zip);
        assert!(dir.join("world/datapacks/ZipPack.zip").is_file());

        let folder_source = dir.join("FolderPack");
        fs::create_dir_all(folder_source.join("data/test/functions")).unwrap();
        fs::write(folder_source.join("pack.mcmeta"), pack_meta()).unwrap();
        fs::write(
            folder_source.join("data/test/functions/a.mcfunction"),
            b"say hi",
        )
        .unwrap();
        let installed = install_datapack(&layout, "world", &folder_source, None, false).unwrap();
        assert_eq!(installed.name, "FolderPack");
        assert!(!installed.is_zip);
        assert!(dir.join("world/datapacks/FolderPack/pack.mcmeta").is_file());
        assert_eq!(list_datapacks(&layout, "world").unwrap().len(), 2);
        assert!(matches!(
            install_datapack(&layout, "world", &zip_source, None, false),
            Err(ContentError::AlreadyExists(_))
        ));
        remove_datapack(&layout, "world", "ZipPack").unwrap();
        remove_datapack(&layout, "world", "FolderPack").unwrap();
        assert!(list_datapacks(&layout, "world").unwrap().is_empty());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn imports_world_zip_with_wrapper_and_replaces_empty_default_world() {
        let dir = temp_dir("world");
        let layout = ServerLayout::new(&dir);
        layout.ensure().unwrap();
        let source = dir.join("MyWorld.zip");
        write_zip(
            &source,
            &[
                ("MyWorld/", b""),
                ("MyWorld/level.dat", b"level"),
                ("MyWorld/region/r.0.0.mca", b"region"),
            ],
        );
        let imported = import_world(&layout, &source, Some("survival"), false).unwrap();
        assert_eq!(imported.name, "survival");
        assert!(!imported.replaced);
        assert!(dir.join("worlds/survival/level.dat").is_file());
        assert!(dir.join("worlds/survival/region/r.0.0.mca").is_file());
        let worlds = list_worlds(&layout, "survival").unwrap();
        assert!(worlds
            .iter()
            .any(|world| world.name == "survival" && world.active && world.has_level));

        // The default `world/` directory is empty after ensure(), so importing
        // into it is allowed without --force.
        let default_import = import_world(&layout, &source, Some("world"), false).unwrap();
        assert_eq!(default_import.name, "world");
        assert!(dir.join("world/level.dat").is_file());

        assert!(matches!(
            import_world(&layout, &source, Some("survival"), false),
            Err(ContentError::AlreadyExists(_))
        ));
        let replaced = import_world(&layout, &source, Some("survival"), true).unwrap();
        assert!(replaced.replaced);
        assert!(matches!(
            remove_world(&layout, "survival", "survival"),
            Err(ContentError::Invalid(_))
        ));
        remove_world(&layout, "survival", "world").unwrap();
        assert!(!dir.join("worlds/survival").exists());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn rejects_world_zip_traversal_and_missing_level() {
        let dir = temp_dir("world-bad");
        let layout = ServerLayout::new(&dir);
        layout.ensure().unwrap();
        let traversal = dir.join("evil.zip");
        write_zip(
            &traversal,
            &[("level.dat", b"level"), ("../../escape.txt", b"bad")],
        );
        assert!(import_world(&layout, &traversal, Some("evil"), false).is_err());
        assert!(!dir.join("escape.txt").exists());
        let missing = dir.join("missing.zip");
        write_zip(&missing, &[("readme.txt", b"no level")]);
        assert!(import_world(&layout, &missing, Some("missing"), false).is_err());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn imports_world_directory_and_rejects_symlinks() {
        let dir = temp_dir("world-dir");
        let layout = ServerLayout::new(&dir);
        layout.ensure().unwrap();
        let source = dir.join("Adventure");
        fs::create_dir_all(source.join("region")).unwrap();
        fs::write(source.join("level.dat"), b"level").unwrap();
        fs::write(source.join("region/r.0.0.mca"), b"region").unwrap();
        let imported = import_world(&layout, &source, None, false).unwrap();
        assert_eq!(imported.name, "Adventure");
        assert!(dir.join("worlds/Adventure/level.dat").is_file());

        #[cfg(unix)]
        {
            use std::os::unix::fs::symlink;
            let bad = dir.join("BadWorld");
            fs::create_dir_all(&bad).unwrap();
            fs::write(bad.join("level.dat"), b"level").unwrap();
            symlink("/etc/passwd", bad.join("link")).unwrap();
            assert!(import_world(&layout, &bad, None, false).is_err());
        }
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn content_names_reject_traversal_and_unsafe_characters() {
        assert!(normalize_install_name("plugin", "../evil", ".jar").is_err());
        assert!(normalize_install_name("plugin", "bad name", ".jar").is_err());
        assert_eq!(
            normalize_install_name("plugin", "Good-Plugin_1.jar", ".jar").unwrap(),
            "Good-Plugin_1"
        );
        assert!(normalize_relative_zip_path("../escape.zip").is_err());
        assert!(normalize_relative_zip_path("resourcepacks/ok.zip").is_ok());
        assert!(normalize_relative_zip_path("resourcepacks/not-a-zip.txt").is_err());
    }
}
