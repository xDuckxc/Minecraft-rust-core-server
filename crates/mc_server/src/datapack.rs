//! Datapack loader for `world/datapacks` (folders and `.zip` archives).
//!
//! Loads `pack.mcmeta`, `.mcfunction` files and tag JSON files into an
//! in-memory [`DatapackState`] that is shared with the tick loop through
//! [`std::sync::RwLock`]. All filesystem and archive work is blocking and must
//! run inside `spawn_blocking` (startup and `/reload`), never on the 20 TPS
//! tick loop.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};

use mc_protocol::blocks_1_21_4::block_id_for;
use mc_protocol::packets::configuration::{Tag, TagRegistry, UpdateTags};
use mc_protocol::registries_1_21_4::SYNCED_REGISTRIES;
use tracing::{debug, warn};
use zip::ZipArchive;

/// Maximum number of datapacks loaded from one world.
pub const MAX_DATAPACKS: usize = 64;
/// Maximum relevant files read from one datapack.
pub const MAX_DATAPACK_FILES: usize = 4096;
/// Maximum size of one datapack file (1 MiB).
pub const MAX_DATAPACK_FILE_BYTES: usize = 1024 * 1024;
/// Maximum total bytes read from one datapack (16 MiB).
pub const MAX_DATAPACK_TOTAL_BYTES: usize = 16 * 1024 * 1024;
/// Maximum number of functions loaded across all datapacks.
pub const MAX_FUNCTIONS: usize = 4096;
/// Maximum number of function commands loaded across all datapacks.
pub const MAX_FUNCTION_COMMANDS: usize = 65_536;
/// Maximum directory recursion depth inside a datapack folder.
const MAX_DIR_DEPTH: usize = 16;

/// Metadata parsed from `pack.mcmeta`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DatapackInfo {
    pub name: String,
    pub pack_format: Option<i32>,
    pub description: Option<String>,
}

/// In-memory view of all active datapacks.
#[derive(Debug, Clone, Default)]
pub struct DatapackState {
    pub packs: Vec<DatapackInfo>,
    /// Function id (`namespace:path`) → command lines (without leading `/`).
    pub functions: BTreeMap<String, Vec<String>>,
    /// Pre-resolved tags ready for `update_tags`.
    pub tags: UpdateTags,
}

impl DatapackState {
    /// Create a minimal state with required vanilla tags for 1.21.4.
    /// Prevents "Unbound tags" errors when no datapacks are loaded.
    #[must_use]
    pub fn vanilla_minimal() -> Self {
        let mut tags = UpdateTags::default();
        
        // Add minimal required tags to prevent client errors
        // These are the tags that cause "Unbound tags" errors if missing
        
        // minecraft:enchantment tags
        let enchantment_tags = vec![
            ("minecraft:exclusive_set/armor", vec![]),
            ("minecraft:exclusive_set/boots", vec![]),
            ("minecraft:exclusive_set/bow", vec![]),
            ("minecraft:exclusive_set/crossbow", vec![]),
            ("minecraft:exclusive_set/damage", vec![]),
            ("minecraft:exclusive_set/mining", vec![]),
            ("minecraft:exclusive_set/riptide", vec![]),
        ];
        
        // minecraft:worldgen/biome tags
        let biome_tags = vec![
            ("minecraft:is_badlands", vec![]),
            ("minecraft:is_jungle", vec![]),
            ("minecraft:is_savanna", vec![]),
        ];
        
        // Build TagRegistry for enchantment
        let mut enchant_registry_tags = Vec::new();
        for (tag_name, entries) in enchantment_tags {
            enchant_registry_tags.push(Tag {
                name: tag_name.to_owned(),
                entries,
            });
        }
        
        // Build TagRegistry for worldgen/biome
        let mut biome_registry_tags = Vec::new();
        for (tag_name, entries) in biome_tags {
            biome_registry_tags.push(Tag {
                name: tag_name.to_owned(),
                entries,
            });
        }
        
        tags.registries.push(TagRegistry {
            registry: "minecraft:enchantment".to_owned(),
            tags: enchant_registry_tags,
        });
        
        tags.registries.push(TagRegistry {
            registry: "minecraft:worldgen/biome".to_owned(),
            tags: biome_registry_tags,
        });
        
        Self {
            packs: Vec::new(),
            functions: BTreeMap::new(),
            tags,
        }
    }
    
    /// Load every datapack in `<world_dir>/datapacks`.
    ///
    /// Missing directories yield an empty state. Malformed packs are skipped
    /// with a warning instead of failing server startup.
    #[must_use]
    pub fn load(world_dir: &Path) -> Self {
        let dir = world_dir.join("datapacks");
        let entries = match fs::read_dir(&dir) {
            Ok(entries) => entries,
            Err(_) => return Self::vanilla_minimal(),  // Use vanilla minimal instead of default
        };
        let mut paths: Vec<PathBuf> = entries
            .filter_map(Result::ok)
            .map(|entry| entry.path())
            .filter(|path| {
                path.file_name()
                    .and_then(|name| name.to_str())
                    .is_some_and(|name| !name.starts_with('.'))
            })
            .collect();
        paths.sort();

        let mut state = Self::vanilla_minimal();  // Start with minimal vanilla tags
        let mut raw_tags: BTreeMap<String, BTreeMap<String, Vec<TagRef>>> = BTreeMap::new();
        for path in paths.into_iter().take(MAX_DATAPACKS) {
            let name = path
                .file_name()
                .and_then(|name| name.to_str())
                .unwrap_or("datapack")
                .to_owned();
            let files = if path.is_dir() {
                read_folder(&path)
            } else if path
                .extension()
                .and_then(|ext| ext.to_str())
                .is_some_and(|ext| ext.eq_ignore_ascii_case("zip"))
            {
                read_zip(&path)
            } else {
                continue;
            };
            let files = match files {
                Ok(files) => files,
                Err(reason) => {
                    warn!(pack = %name, %reason, "skipping unreadable datapack");
                    continue;
                }
            };
            let Some(meta) = files
                .iter()
                .find(|(rel, _)| rel == "pack.mcmeta")
                .and_then(|(_, bytes)| parse_mcmeta(bytes))
            else {
                warn!(pack = %name, "skipping datapack without a valid pack.mcmeta");
                continue;
            };
            let mut info = meta;
            info.name = name.clone();
            let mut loaded_any = false;
            for (rel, bytes) in &files {
                if rel == "pack.mcmeta" {
                    continue;
                }
                if let Some((namespace, function_name)) = parse_function_path(rel) {
                    if state.functions.len() >= MAX_FUNCTIONS {
                        warn!("datapack function limit reached; ignoring remaining functions");
                        break;
                    }
                    let id = format!("{namespace}:{function_name}");
                    let commands = parse_function(bytes);
                    let total: usize = state.functions.values().map(Vec::len).sum();
                    if total.saturating_add(commands.len()) > MAX_FUNCTION_COMMANDS {
                        warn!(function = %id, "datapack command limit reached; skipping function");
                        continue;
                    }
                    state.functions.insert(id, commands);
                    loaded_any = true;
                } else if let Some((registry, tag_name)) = parse_tag_path(rel) {
                    if let Some(refs) = parse_tag_json(bytes) {
                        raw_tags
                            .entry(registry)
                            .or_default()
                            .entry(tag_name)
                            .or_default()
                            .extend(refs);
                        loaded_any = true;
                    }
                }
            }
            if loaded_any || info.pack_format.is_some() {
                state.packs.push(info);
            }
        }
        state.tags = resolve_tags(&raw_tags);
        state
    }

    /// Look up a function by id (`namespace:name`; defaults to `minecraft:`).
    #[must_use]
    pub fn function(&self, id: &str) -> Option<&[String]> {
        let normalized = if id.contains(':') {
            id.to_owned()
        } else {
            format!("minecraft:{id}")
        };
        self.functions.get(&normalized).map(Vec::as_slice)
    }

    /// Number of loaded functions.
    #[must_use]
    pub fn function_count(&self) -> usize {
        self.functions.len()
    }
}

#[derive(Debug, Clone)]
struct TagRef {
    id: String,
    required: bool,
}

fn read_bounded(mut reader: impl Read, limit: usize) -> Result<Vec<u8>, String> {
    let mut bytes = Vec::new();
    let mut limited = (&mut reader).take((limit + 1) as u64);
    limited
        .read_to_end(&mut bytes)
        .map_err(|err| format!("read failed: {err}"))?;
    if bytes.len() > limit {
        return Err(format!("file exceeds {limit} bytes"));
    }
    Ok(bytes)
}

fn is_relevant_path(rel: &str) -> bool {
    rel == "pack.mcmeta" || rel.ends_with(".mcfunction") || rel.ends_with(".json")
}

fn validate_relative_path(rel: &str) -> bool {
    if rel.is_empty() || rel.starts_with('/') || rel.contains('\\') || rel.contains('\0') {
        return false;
    }
    rel.split('/').all(|segment| {
        !segment.is_empty()
            && segment != "."
            && segment != ".."
            && segment.len() <= 128
            && segment
                .bytes()
                .all(|byte| byte.is_ascii_graphic() && byte != b'\\')
    })
}

fn read_folder(root: &Path) -> Result<Vec<(String, Vec<u8>)>, String> {
    let mut files = Vec::new();
    let mut total_bytes = 0usize;
    let mut stack = vec![(root.to_path_buf(), String::new(), 0usize)];
    while let Some((dir, prefix, depth)) = stack.pop() {
        if depth > MAX_DIR_DEPTH {
            continue;
        }
        let entries = fs::read_dir(&dir).map_err(|err| format!("read_dir failed: {err}"))?;
        let mut children: Vec<PathBuf> = entries.filter_map(Result::ok).map(|e| e.path()).collect();
        children.sort();
        for path in children {
            let Some(name) = path.file_name().and_then(|name| name.to_str()) else {
                continue;
            };
            if name.starts_with('.') {
                continue;
            }
            let rel = if prefix.is_empty() {
                name.to_owned()
            } else {
                format!("{prefix}/{name}")
            };
            if !validate_relative_path(&rel) {
                continue;
            }
            if path.is_dir() {
                stack.push((path, rel, depth + 1));
                continue;
            }
            if !is_relevant_path(&rel) {
                continue;
            }
            if files.len() >= MAX_DATAPACK_FILES {
                return Err("too many files in datapack".into());
            }
            let file = fs::File::open(&path).map_err(|err| format!("open failed: {err}"))?;
            let bytes = read_bounded(file, MAX_DATAPACK_FILE_BYTES)?;
            total_bytes = total_bytes.saturating_add(bytes.len());
            if total_bytes > MAX_DATAPACK_TOTAL_BYTES {
                return Err("datapack exceeds total size limit".into());
            }
            files.push((rel, bytes));
        }
    }
    Ok(files)
}

fn read_zip(path: &Path) -> Result<Vec<(String, Vec<u8>)>, String> {
    let file = fs::File::open(path).map_err(|err| format!("open failed: {err}"))?;
    let mut archive = ZipArchive::new(file).map_err(|err| format!("invalid zip: {err}"))?;
    let mut files = Vec::new();
    let mut total_bytes = 0usize;
    for index in 0..archive.len() {
        if files.len() >= MAX_DATAPACK_FILES {
            return Err("too many files in datapack archive".into());
        }
        let mut entry = archive
            .by_index(index)
            .map_err(|err| format!("zip entry failed: {err}"))?;
        if entry.is_dir() {
            continue;
        }
        let rel = entry
            .name()
            .map_err(|err| format!("zip entry name failed: {err}"))?
            .into_owned();
        if !validate_relative_path(&rel) || !is_relevant_path(&rel) {
            continue;
        }
        let bytes = read_bounded(&mut entry, MAX_DATAPACK_FILE_BYTES)?;
        total_bytes = total_bytes.saturating_add(bytes.len());
        if total_bytes > MAX_DATAPACK_TOTAL_BYTES {
            return Err("datapack archive exceeds total size limit".into());
        }
        files.push((rel, bytes));
    }
    Ok(files)
}

fn parse_mcmeta(bytes: &[u8]) -> Option<DatapackInfo> {
    let value: serde_json::Value = serde_json::from_slice(bytes).ok()?;
    let pack = value.get("pack")?;
    if !pack.is_object() {
        return None;
    }
    let pack_format = pack
        .get("pack_format")
        .and_then(serde_json::Value::as_i64)
        .and_then(|value| i32::try_from(value).ok());
    let description = pack
        .get("description")
        .and_then(serde_json::Value::as_str)
        .map(str::to_owned);
    Some(DatapackInfo {
        name: String::new(),
        pack_format,
        description,
    })
}

fn valid_identifier_segment(segment: &str) -> bool {
    !segment.is_empty()
        && segment.len() <= 64
        && segment.bytes().all(|byte| {
            byte.is_ascii_lowercase() || byte.is_ascii_digit() || matches!(byte, b'_' | b'-' | b'.')
        })
}

fn parse_function_path(rel: &str) -> Option<(String, String)> {
    let rest = rel.strip_prefix("data/")?;
    let mut parts = rest.split('/');
    let namespace = parts.next()?;
    let folder = parts.next()?;
    if folder != "function" && folder != "functions" {
        return None;
    }
    let tail: Vec<&str> = parts.collect();
    let file = tail.last()?;
    let name = file.strip_suffix(".mcfunction")?;
    if !valid_identifier_segment(namespace) || !valid_identifier_segment(name) {
        return None;
    }
    let mut segments = Vec::with_capacity(tail.len());
    for (index, segment) in tail.iter().enumerate() {
        let value = if index + 1 == tail.len() {
            name
        } else {
            *segment
        };
        if !valid_identifier_segment(value) {
            return None;
        }
        segments.push(value);
    }
    Some((namespace.to_owned(), segments.join("/")))
}

fn parse_function(bytes: &[u8]) -> Vec<String> {
    let text = String::from_utf8_lossy(bytes);
    text.lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .map(|line| line.strip_prefix('/').unwrap_or(line).to_owned())
        .collect()
}

/// Resolve a tag registry path prefix (e.g. `block`, `worldgen/biome`) to its
/// full registry key and numeric-id resolver.
fn tag_registry_for(prefix: &str) -> Option<(&'static str, TagResolver)> {
    if prefix == "block" {
        return Some(("minecraft:block", TagResolver::Block));
    }
    for (registry_id, ids) in SYNCED_REGISTRIES {
        let path = registry_id
            .strip_prefix("minecraft:")
            .unwrap_or(registry_id);
        if path == prefix {
            return Some((registry_id, TagResolver::Synced(ids)));
        }
    }
    None
}

#[derive(Debug, Clone, Copy)]
enum TagResolver {
    Block,
    Synced(&'static [&'static str]),
}

impl TagResolver {
    fn resolve(self, id: &str) -> Option<i32> {
        match self {
            Self::Block => block_id_for(id).and_then(|id| i32::try_from(id).ok()),
            Self::Synced(ids) => {
                let normalized = if id.contains(':') {
                    id.to_owned()
                } else {
                    format!("minecraft:{id}")
                };
                ids.iter()
                    .position(|candidate| *candidate == normalized)
                    .and_then(|index| i32::try_from(index).ok())
            }
        }
    }
}

fn parse_tag_path(rel: &str) -> Option<(String, String)> {
    let rest = rel.strip_prefix("data/")?;
    let mut parts = rest.split('/');
    let namespace = parts.next()?;
    if parts.next()? != "tags" {
        return None;
    }
    let tail: Vec<&str> = parts.collect();
    let file = tail.last()?;
    let name = file.strip_suffix(".json")?;
    if !valid_identifier_segment(namespace) || !valid_identifier_segment(name) {
        return None;
    }
    // Find the longest registry prefix that we know how to resolve.
    let registry_parts = tail.get(..tail.len().saturating_sub(1))?;
    let mut best: Option<(usize, &'static str, TagResolver)> = None;
    for split in 1..=registry_parts.len() {
        let prefix = registry_parts.get(..split)?.join("/");
        if let Some((registry, resolver)) = tag_registry_for(&prefix) {
            best = Some((split, registry, resolver));
        }
    }
    let (split, registry, _resolver) = best?;
    let name_parts = registry_parts.get(split..)?;
    let mut segments = Vec::with_capacity(name_parts.len() + 1);
    for segment in name_parts {
        if !valid_identifier_segment(segment) {
            return None;
        }
        segments.push(*segment);
    }
    segments.push(name);
    Some((
        registry.to_owned(),
        format!("{namespace}:{}", segments.join("/")),
    ))
}

fn parse_tag_json(bytes: &[u8]) -> Option<Vec<TagRef>> {
    let value: serde_json::Value = serde_json::from_slice(bytes).ok()?;
    let values = value.get("values")?.as_array()?;
    let mut refs = Vec::with_capacity(values.len());
    for entry in values {
        match entry {
            serde_json::Value::String(id) => refs.push(TagRef {
                id: id.clone(),
                required: true,
            }),
            serde_json::Value::Object(map) => {
                let id = map.get("id").and_then(serde_json::Value::as_str)?;
                let required = map
                    .get("required")
                    .and_then(serde_json::Value::as_bool)
                    .unwrap_or(true);
                refs.push(TagRef {
                    id: id.to_owned(),
                    required,
                });
            }
            _ => return None,
        }
    }
    Some(refs)
}

fn normalize_tag_id(id: &str) -> String {
    if id.contains(':') {
        id.to_owned()
    } else {
        format!("minecraft:{id}")
    }
}

fn resolve_tags(raw: &BTreeMap<String, BTreeMap<String, Vec<TagRef>>>) -> UpdateTags {
    let mut registries = Vec::new();
    for (registry, tags) in raw {
        let Some((_, resolver)) =
            tag_registry_for(registry.strip_prefix("minecraft:").unwrap_or(registry))
        else {
            debug!(%registry, "skipping tags for unsupported registry");
            continue;
        };
        let mut resolved: BTreeMap<String, Vec<i32>> = BTreeMap::new();
        let mut visiting = BTreeSet::new();
        for tag_id in tags.keys() {
            let entries = resolve_tag(tag_id, tags, resolver, &mut resolved, &mut visiting);
            resolved.insert(tag_id.clone(), entries);
        }
        let tag_list: Vec<Tag> = resolved
            .into_iter()
            .map(|(name, entries)| Tag { name, entries })
            .collect();
        if !tag_list.is_empty() {
            registries.push(TagRegistry {
                registry: registry.clone(),
                tags: tag_list,
            });
        }
    }
    UpdateTags { registries }
}

fn resolve_tag(
    tag_id: &str,
    tags: &BTreeMap<String, Vec<TagRef>>,
    resolver: TagResolver,
    cache: &mut BTreeMap<String, Vec<i32>>,
    visiting: &mut BTreeSet<String>,
) -> Vec<i32> {
    if let Some(entries) = cache.get(tag_id) {
        return entries.clone();
    }
    if !visiting.insert(tag_id.to_owned()) {
        return Vec::new();
    }
    let mut entries = BTreeSet::new();
    if let Some(refs) = tags.get(tag_id) {
        for tag_ref in refs {
            if let Some(nested) = tag_ref.id.strip_prefix('#') {
                let target = normalize_tag_id(nested);
                let nested_entries = resolve_tag(&target, tags, resolver, cache, visiting);
                entries.extend(nested_entries);
            } else if let Some(id) = resolver.resolve(&tag_ref.id) {
                entries.insert(id);
            } else if tag_ref.required {
                debug!(tag = %tag_id, entry = %tag_ref.id, "unresolved datapack tag entry");
            }
        }
    }
    visiting.remove(tag_id);
    let entries: Vec<i32> = entries.into_iter().collect();
    cache.insert(tag_id.to_owned(), entries.clone());
    entries
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]
mod tests {
    use super::*;
    use std::io::Write;

    fn temp_world(label: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "hybridmc-datapack-{label}-{}",
            uuid::Uuid::new_v4()
        ));
        std::fs::create_dir_all(dir.join("datapacks")).unwrap();
        dir
    }

    fn write_pack(root: &Path, name: &str) {
        let pack = root.join("datapacks").join(name);
        std::fs::create_dir_all(pack.join("data/demo/function")).unwrap();
        std::fs::create_dir_all(pack.join("data/demo/tags/block")).unwrap();
        std::fs::write(
            pack.join("pack.mcmeta"),
            r#"{"pack":{"pack_format":61,"description":"Demo pack"}}"#,
        )
        .unwrap();
        std::fs::write(
            pack.join("data/demo/function/hello.mcfunction"),
            "# comment\nsay hello from function\nsetblock 1 64 2 minecraft:stone\n",
        )
        .unwrap();
        std::fs::write(
            pack.join("data/demo/tags/block/stone_like.json"),
            r#"{"values":["minecraft:stone","minecraft:dirt",{"id":"minecraft:missing","required":false}]}"#,
        )
        .unwrap();
    }

    #[test]
    fn loads_folder_pack_functions_and_resolved_block_tags() {
        let world = temp_world("folder");
        write_pack(&world, "demo");
        let state = DatapackState::load(&world);
        assert_eq!(state.packs.len(), 1);
        assert_eq!(state.packs[0].name, "demo");
        assert_eq!(state.packs[0].pack_format, Some(61));
        let function = state.function("demo:hello").unwrap();
        assert_eq!(function.len(), 2);
        assert_eq!(function[0], "say hello from function");
        assert_eq!(state.function("demo:missing"), None);

        assert_eq!(state.tags.registries.len(), 1);
        let registry = &state.tags.registries[0];
        assert_eq!(registry.registry, "minecraft:block");
        assert_eq!(registry.tags.len(), 1);
        assert_eq!(registry.tags[0].name, "demo:stone_like");
        let mut entries = registry.tags[0].entries.clone();
        entries.sort_unstable();
        let mut expected = vec![
            block_id_for("minecraft:stone").unwrap() as i32,
            block_id_for("minecraft:dirt").unwrap() as i32,
        ];
        expected.sort_unstable();
        assert_eq!(entries, expected);
        let _ = std::fs::remove_dir_all(&world);
    }

    #[test]
    fn resolves_nested_tag_references_and_synced_registries() {
        let world = temp_world("nested");
        let pack = world.join("datapacks/nested");
        std::fs::create_dir_all(pack.join("data/demo/tags/block")).unwrap();
        std::fs::create_dir_all(pack.join("data/demo/tags/worldgen/biome")).unwrap();
        std::fs::write(pack.join("pack.mcmeta"), r#"{"pack":{"pack_format":61}}"#).unwrap();
        std::fs::write(
            pack.join("data/demo/tags/block/base.json"),
            r#"{"values":["minecraft:stone"]}"#,
        )
        .unwrap();
        std::fs::write(
            pack.join("data/demo/tags/block/derived.json"),
            r##"{"values":["#demo:base","minecraft:dirt"]}"##,
        )
        .unwrap();
        std::fs::write(
            pack.join("data/demo/tags/worldgen/biome/plains_only.json"),
            r#"{"values":["minecraft:plains"]}"#,
        )
        .unwrap();
        let state = DatapackState::load(&world);
        let block = state
            .tags
            .registries
            .iter()
            .find(|registry| registry.registry == "minecraft:block")
            .unwrap();
        let derived = block
            .tags
            .iter()
            .find(|tag| tag.name == "demo:derived")
            .unwrap();
        assert_eq!(derived.entries.len(), 2);
        let biome = state
            .tags
            .registries
            .iter()
            .find(|registry| registry.registry == "minecraft:worldgen/biome")
            .unwrap();
        assert_eq!(biome.tags[0].entries, vec![40]);
        let _ = std::fs::remove_dir_all(&world);
    }

    #[test]
    fn loads_zip_pack_and_rejects_traversal_entries() {
        let world = temp_world("zip");
        let zip_path = world.join("datapacks/demo.zip");
        let file = std::fs::File::create(&zip_path).unwrap();
        let mut writer = zip::ZipWriter::new(file);
        let options = zip::write::SimpleFileOptions::default();
        writer.start_file("pack.mcmeta", options).unwrap();
        writer.write_all(br#"{"pack":{"pack_format":61}}"#).unwrap();
        writer
            .start_file("data/demo/function/zipfn.mcfunction", options)
            .unwrap();
        writer.write_all(b"say zipped\n").unwrap();
        writer.start_file("../escape.mcfunction", options).unwrap();
        writer.write_all(b"say escape\n").unwrap();
        writer.finish().unwrap();

        let state = DatapackState::load(&world);
        assert_eq!(state.packs.len(), 1);
        assert_eq!(
            state.function("demo:zipfn").unwrap(),
            &["say zipped".to_owned()]
        );
        assert!(state.functions.keys().all(|key| !key.contains("escape")));
        let _ = std::fs::remove_dir_all(&world);
    }

    #[test]
    fn missing_or_malformed_packs_are_ignored() {
        let world = temp_world("bad");
        let pack = world.join("datapacks/broken");
        std::fs::create_dir_all(&pack).unwrap();
        std::fs::write(pack.join("pack.mcmeta"), "not json").unwrap();
        let state = DatapackState::load(&world);
        assert!(state.packs.is_empty());
        assert!(state.functions.is_empty());
        assert!(state.tags.registries.is_empty());
        let _ = std::fs::remove_dir_all(&world);
    }
}
