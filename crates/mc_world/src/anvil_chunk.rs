//! Anvil chunk NBT ↔ paletted section conversion for Minecraft 1.21.4.
//!
//! Region records store block states as `Name` + optional `Properties` palettes
//! with tightly packed indices, while the network protocol and runtime use
//! global block-state ids. This module converts between the two representations
//! with bounded parsing and without trusting on-disk lengths.

use std::fs::File;
use std::io::Read;
use std::path::Path;

use flate2::read::GzDecoder;
use mc_protocol::block_properties_1_21_4::{block_state_values, parse_block_state};
use mc_protocol::blocks_1_21_4::{block_for_state, block_name_for_state, default_state_for};

use crate::cache::ChunkPos;
use crate::error::ChunkFormatError;
use crate::nbt_value::{parse_named_root, NbtValue, NbtValueError, NbtWriter};
use crate::palette::{PalettedContainer, MIN_INDIRECT_BITS, SECTION_VOLUME};

/// Data version written for Minecraft 1.21.4 chunks.
pub const DATA_VERSION_1_21_4: i32 = 4189;
/// Minimum world section Y for the overworld.
pub const OVERWORLD_MIN_SECTION_Y: i32 = -4;
/// Number of sections in an overworld column.
pub const OVERWORLD_SECTIONS: usize = 24;
/// Largest `level.dat` accepted when reading the spawn point (16 MiB).
pub const MAX_LEVEL_DAT_BYTES: usize = 16 * 1024 * 1024;

/// One decoded chunk section with its global block-state container.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DecodedSection {
    pub section_y: i32,
    pub blocks: PalettedContainer,
}

impl From<NbtValueError> for ChunkFormatError {
    fn from(err: NbtValueError) -> Self {
        Self::Nbt(err.to_string())
    }
}

const fn bits_for_palette_len(len: usize) -> u32 {
    let mut bits = MIN_INDIRECT_BITS as u32;
    while (1usize << bits) < len {
        bits += 1;
    }
    bits
}

/// Read index `INDEX` from tightly packed (no per-long padding) `data`.
fn read_tight(data: &[i64], bits: u32, index: usize) -> u32 {
    let Some(bits) = std::num::NonZeroU32::new(bits) else {
        return 0;
    };
    let bits = bits.get() as usize;
    let bit_index = index.saturating_mul(bits);
    let word = bit_index / 64;
    let offset = bit_index % 64;
    let first = u128::from(data.get(word).copied().unwrap_or(0) as u64);
    let second = u128::from(data.get(word.saturating_add(1)).copied().unwrap_or(0) as u64);
    let window = first | (second << 64);
    let mask = (1u128 << bits) - 1;
    ((window >> offset) & mask) as u32
}

fn write_tight(out: &mut [i64], bits: u32, index: usize, value: u32) {
    if bits == 0 || bits > 32 {
        return;
    }
    let bits_usize = bits as usize;
    let bit_index = index.saturating_mul(bits_usize);
    let word = bit_index / 64;
    let offset = bit_index % 64;
    let mask = (1u128 << bits_usize) - 1;
    let value = u128::from(value) & mask;

    let first = u128::from(out.get(word).copied().unwrap_or(0) as u64);
    let second = u128::from(out.get(word.saturating_add(1)).copied().unwrap_or(0) as u64);
    let window = first | (second << 64);
    let updated = (window & !(mask << offset)) | (value << offset);
    if let Some(slot) = out.get_mut(word) {
        *slot = updated as u64 as i64;
    }
    if offset + bits_usize > 64 {
        if let Some(slot) = out.get_mut(word.saturating_add(1)) {
            *slot = (updated >> 64) as u64 as i64;
        }
    }
}

fn palette_state(entry: &NbtValue) -> u32 {
    let name = entry
        .get("Name")
        .and_then(NbtValue::as_str)
        .unwrap_or("minecraft:air");
    let Some(properties) = entry.get("Properties").and_then(NbtValue::as_compound) else {
        return default_state_for(name).unwrap_or(1);
    };
    if properties.is_empty() {
        return default_state_for(name).unwrap_or(1);
    }
    // Resolve property variants through the 1.21.4 mixed-radix state table
    // (same model as Valence's generated block states).
    let mut spec = String::with_capacity(name.len() + properties.len() * 24);
    spec.push_str(name);
    spec.push('[');
    let mut valid = true;
    for (index, (key, value)) in properties.iter().enumerate() {
        let Some(value) = value.as_str() else {
            valid = false;
            break;
        };
        if index > 0 {
            spec.push(',');
        }
        spec.push_str(key);
        spec.push('=');
        spec.push_str(value);
    }
    spec.push(']');
    if valid {
        if let Some(state) = parse_block_state(&spec) {
            return state;
        }
    }
    default_state_for(name).unwrap_or(1)
}

fn sections_from_modern(chunk: &NbtValue) -> Result<Vec<DecodedSection>, ChunkFormatError> {
    let Some(sections) = chunk.get("sections").and_then(NbtValue::as_list) else {
        return Err(ChunkFormatError::Invalid(
            "chunk is missing the sections list".into(),
        ));
    };
    let mut decoded = Vec::with_capacity(sections.len());
    for section in sections {
        let Some(section_y) = section.get("Y").and_then(NbtValue::as_i32) else {
            continue;
        };
        let Some(block_states) = section.get("block_states") else {
            // A section without block states is uniform air.
            decoded.push(DecodedSection {
                section_y,
                blocks: PalettedContainer::uniform(0),
            });
            continue;
        };
        let Some(palette_values) = block_states.get("palette").and_then(NbtValue::as_list) else {
            decoded.push(DecodedSection {
                section_y,
                blocks: PalettedContainer::uniform(0),
            });
            continue;
        };
        let palette: Vec<u32> = palette_values.iter().map(palette_state).collect();
        let Some(first) = palette.first().copied() else {
            decoded.push(DecodedSection {
                section_y,
                blocks: PalettedContainer::uniform(0),
            });
            continue;
        };
        if palette.len() == 1 {
            decoded.push(DecodedSection {
                section_y,
                blocks: PalettedContainer::uniform(first),
            });
            continue;
        }
        let data = block_states
            .get("data")
            .and_then(NbtValue::as_long_array)
            .unwrap_or(&[]);
        let bits = bits_for_palette_len(palette.len());
        let container = container_from_palette(&palette, data, bits);
        decoded.push(DecodedSection {
            section_y,
            blocks: container,
        });
    }
    decoded.sort_by_key(|section| section.section_y);
    Ok(decoded)
}

fn container_from_palette(palette: &[u32], data: &[i64], bits: u32) -> PalettedContainer {
    let first = palette.first().copied().unwrap_or(0);
    let mut container = PalettedContainer::uniform(first);
    for index in 0..SECTION_VOLUME {
        let raw = read_tight(data, bits, index);
        let value = palette.get(raw as usize).copied().unwrap_or(first);
        if value != first {
            let _ = container.set(index, value);
        }
    }
    container
}

fn sections_from_legacy(level: &NbtValue) -> Result<Vec<DecodedSection>, ChunkFormatError> {
    let Some(sections) = level.get("Sections").and_then(NbtValue::as_list) else {
        return Err(ChunkFormatError::Invalid(
            "legacy chunk is missing Level.Sections".into(),
        ));
    };
    let mut decoded = Vec::with_capacity(sections.len());
    for section in sections {
        let Some(section_y) = section.get("Y").and_then(NbtValue::as_i32) else {
            continue;
        };
        let palette: Vec<u32> = section
            .get("Palette")
            .and_then(NbtValue::as_list)
            .map(|entries| entries.iter().map(palette_state).collect())
            .unwrap_or_else(|| vec![0]);
        let Some(first) = palette.first().copied() else {
            continue;
        };
        if palette.len() == 1 {
            decoded.push(DecodedSection {
                section_y,
                blocks: PalettedContainer::uniform(first),
            });
            continue;
        }
        let data = section
            .get("BlockStates")
            .and_then(NbtValue::as_long_array)
            .unwrap_or(&[]);
        let bits = bits_for_palette_len(palette.len());
        let container = container_from_palette(&palette, data, bits);
        decoded.push(DecodedSection {
            section_y,
            blocks: container,
        });
    }
    decoded.sort_by_key(|section| section.section_y);
    Ok(decoded)
}

/// Decode the paletted sections of a decompressed Anvil chunk record.
///
/// Supports the 1.18+ layout (`sections[].block_states`) and the legacy
/// `<1.18` layout (`Level.Sections[].Palette`/`BlockStates`).
pub fn decode_chunk_sections(nbt: &[u8]) -> Result<Vec<DecodedSection>, ChunkFormatError> {
    let root = parse_named_root(nbt)?;
    if root.get("sections").is_some() {
        return sections_from_modern(&root);
    }
    if let Some(level) = root.get("Level") {
        if level.get("Sections").is_some() {
            return sections_from_legacy(level);
        }
    }
    if let Some(data) = root.get("Data") {
        if data.get("sections").is_some() {
            return sections_from_modern(data);
        }
        if let Some(level) = data.get("Level") {
            return sections_from_legacy(level);
        }
    }
    Err(ChunkFormatError::Invalid(
        "unrecognized chunk NBT layout (no sections/Level.Sections)".into(),
    ))
}

fn palette_from_container(container: &PalettedContainer) -> Vec<u32> {
    if let Some(value) = container.uniform_value() {
        return vec![value];
    }
    if let Some(palette) = container.palette() {
        return palette.to_vec();
    }
    let mut palette: Vec<u32> = Vec::new();
    for index in 0..SECTION_VOLUME {
        let value = container.get(index).unwrap_or(0);
        if !palette.contains(&value) {
            palette.push(value);
            if palette.len() >= 4096 {
                break;
            }
        }
    }
    palette
}

fn state_nbt_parts(state: u32) -> (String, Vec<(&'static str, &'static str)>) {
    match block_for_state(state) {
        Some(entry) => {
            let values = block_state_values(entry.name, state).unwrap_or_default();
            (format!("minecraft:{}", entry.name), values)
        }
        None => ("minecraft:air".to_owned(), Vec::new()),
    }
}

fn write_block_states(writer: &mut NbtWriter, container: &PalettedContainer) {
    let palette = palette_from_container(container);
    let bits = if palette.len() <= 1 {
        0
    } else {
        bits_for_palette_len(palette.len())
    };
    writer.begin_compound("block_states");
    writer.begin_compound_list("palette", palette.len());
    for &state in &palette {
        let (name, properties) = state_nbt_parts(state);
        writer.begin_compound_element();
        writer.string("Name", &name);
        if !properties.is_empty() {
            writer.begin_compound("Properties");
            for (key, value) in properties {
                writer.string(key, value);
            }
            writer.end_compound();
        }
        writer.end_compound();
    }
    if bits > 0 && palette.len() > 1 {
        let total_bits = SECTION_VOLUME.saturating_mul(bits as usize);
        let long_count = total_bits.div_ceil(64);
        let mut data = vec![0i64; long_count];
        let mut index_by_state = std::collections::HashMap::with_capacity(palette.len());
        for (index, &state) in palette.iter().enumerate() {
            index_by_state.insert(state, index as u32);
        }
        for index in 0..SECTION_VOLUME {
            let state = container.get(index).unwrap_or(0);
            let raw = index_by_state.get(&state).copied().unwrap_or(0);
            write_tight(&mut data, bits, index, raw);
        }
        writer.long_array("data", &data);
    }
    writer.end_compound();
}

/// Encode runtime sections as a modern (1.21.4) Anvil chunk record.
///
/// `sections` should contain the 24 overworld sections (`section_y` in
/// `-4..=19`); missing sections are written as uniform air. Biomes are written
/// as a uniform plains palette.
#[must_use]
pub fn encode_chunk_nbt(pos: ChunkPos, sections: &[(i32, PalettedContainer)]) -> Vec<u8> {
    let mut writer = NbtWriter::new();
    writer.begin_named_compound("");
    writer.int("DataVersion", DATA_VERSION_1_21_4);
    writer.int("xPos", pos.x);
    writer.int("zPos", pos.z);
    writer.int("yPos", OVERWORLD_MIN_SECTION_Y);
    writer.string("Status", "minecraft:full");

    let air = PalettedContainer::uniform(0);
    writer.begin_compound_list("sections", OVERWORLD_SECTIONS);
    for index in 0..OVERWORLD_SECTIONS {
        let section_y = OVERWORLD_MIN_SECTION_Y + index as i32;
        let container = sections
            .iter()
            .find(|(y, _)| *y == section_y)
            .map_or(&air, |(_, container)| container);
        writer.begin_compound_element();
        writer.byte("Y", i8::try_from(section_y).unwrap_or(0));
        write_block_states(&mut writer, container);
        writer.begin_compound("biomes");
        writer.begin_string_list("palette", 1);
        writer.string_element("minecraft:plains");
        writer.end_compound();
        writer.end_compound();
    }

    writer.empty_compound_list("block_entities");
    writer.empty_compound_list("block_ticks");
    writer.empty_compound_list("fluid_ticks");
    writer.end_compound();
    writer.into_bytes()
}

/// Decode a `level.dat` spawn point (`Data.SpawnX/SpawnY/SpawnZ`).
pub fn decode_level_spawn(nbt: &[u8]) -> Result<(i32, i32, i32), ChunkFormatError> {
    let root = parse_named_root(nbt)?;
    let data = root.get("Data").unwrap_or(&root);
    let x = data.get("SpawnX").and_then(NbtValue::as_i32).unwrap_or(0);
    let y = data.get("SpawnY").and_then(NbtValue::as_i32).unwrap_or(64);
    let z = data.get("SpawnZ").and_then(NbtValue::as_i32).unwrap_or(0);
    Ok((x, y, z))
}

/// Read the overworld spawn point from `world/level.dat` (gzip-compressed NBT).
/// Returns `None` when the file is missing or malformed.
#[must_use]
pub fn read_level_spawn(world_dir: &Path) -> Option<(i32, i32, i32)> {
    let path = world_dir.join("level.dat");
    let file = File::open(path).ok()?;
    let mut decoder = GzDecoder::new(file);
    let mut bytes = Vec::new();
    let mut limited = (&mut decoder).take((MAX_LEVEL_DAT_BYTES + 1) as u64);
    limited.read_to_end(&mut bytes).ok()?;
    if bytes.len() > MAX_LEVEL_DAT_BYTES {
        return None;
    }
    decode_level_spawn(&bytes).ok()
}

/// `true` when a global block-state id can be written back to a block name.
#[must_use]
pub fn state_is_known(state: u32) -> bool {
    block_name_for_state(state).is_some()
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]
mod tests {
    use super::*;

    #[test]
    fn encoded_chunk_round_trips_sections_and_palette() {
        let mut bottom = PalettedContainer::uniform(1);
        for z in 0..16u8 {
            for x in 0..16u8 {
                let _ = bottom.set(crate::local_index(x, 0, z).unwrap(), 85);
            }
        }
        let top = PalettedContainer::uniform(9);
        let nbt = encode_chunk_nbt(
            ChunkPos { x: -2, z: 7 },
            &[(-4, bottom.clone()), (3, top.clone())],
        );
        let decoded = decode_chunk_sections(&nbt).unwrap();
        assert_eq!(decoded.len(), OVERWORLD_SECTIONS);
        let bottom_decoded = decoded.iter().find(|s| s.section_y == -4).unwrap();
        assert_eq!(bottom_decoded.blocks, bottom);
        let top_decoded = decoded.iter().find(|s| s.section_y == 3).unwrap();
        assert_eq!(top_decoded.blocks, top);
        let air_decoded = decoded.iter().find(|s| s.section_y == 10).unwrap();
        assert_eq!(air_decoded.blocks, PalettedContainer::uniform(0));
    }

    #[test]
    fn non_default_block_state_properties_round_trip_anvil() {
        // oak_stairs[facing=east,half=top,shape=outer_right,waterlogged=true]
        let stairs = 2997u32;
        let container = PalettedContainer::uniform(stairs);
        let nbt = encode_chunk_nbt(ChunkPos { x: 0, z: 0 }, &[(0, container.clone())]);
        let decoded = decode_chunk_sections(&nbt).unwrap();
        let section = decoded.iter().find(|s| s.section_y == 0).unwrap();
        assert_eq!(section.blocks, container);
        assert_eq!(section.blocks.uniform_value(), Some(stairs));

        // On-disk palette must carry Name plus Properties, not just the name.
        let root = parse_named_root(&nbt).unwrap();
        let sections = root.get("sections").and_then(NbtValue::as_list).unwrap();
        let section = sections
            .iter()
            .find(|s| s.get("Y").and_then(NbtValue::as_i32) == Some(0))
            .unwrap();
        let palette = section
            .get("block_states")
            .and_then(|s| s.get("palette"))
            .and_then(NbtValue::as_list)
            .unwrap();
        let entry = palette.first().unwrap();
        assert_eq!(
            entry.get("Name").and_then(NbtValue::as_str),
            Some("minecraft:oak_stairs")
        );
        let properties = entry
            .get("Properties")
            .and_then(NbtValue::as_compound)
            .unwrap();
        assert!(properties
            .iter()
            .any(|(k, v)| k == "facing" && v.as_str() == Some("east")));
        assert!(properties
            .iter()
            .any(|(k, v)| k == "waterlogged" && v.as_str() == Some("true")));
    }

    #[test]
    fn legacy_level_sections_are_decoded() {
        let mut w = NbtWriter::new();
        w.begin_named_compound("");
        w.begin_compound("Level");
        w.begin_compound_list("Sections", 1);
        w.begin_compound_element();
        w.byte("Y", 0);
        w.begin_compound_list("Palette", 2);
        w.begin_compound_element();
        w.string("Name", "minecraft:stone");
        w.end_compound();
        w.begin_compound_element();
        w.string("Name", "minecraft:bedrock");
        w.end_compound();
        // 4 bits per entry: value 1 only at index 0.
        w.long_array("BlockStates", &[1]);
        w.end_compound();
        w.end_compound();
        w.end_compound();
        let decoded = decode_chunk_sections(&w.into_bytes()).unwrap();
        assert_eq!(decoded.len(), 1);
        assert_eq!(decoded[0].section_y, 0);
        assert_eq!(decoded[0].blocks.get(0), Some(85));
        assert_eq!(decoded[0].blocks.get(1), Some(1));
    }

    #[test]
    fn level_spawn_is_read_from_compressed_level_dat() {
        let mut w = NbtWriter::new();
        w.begin_named_compound("");
        w.begin_compound("Data");
        w.int("SpawnX", 120);
        w.int("SpawnY", 70);
        w.int("SpawnZ", -42);
        w.end_compound();
        w.end_compound();
        let nbt = w.into_bytes();
        assert_eq!(decode_level_spawn(&nbt).unwrap(), (120, 70, -42));
        let mut encoder = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
        std::io::Write::write_all(&mut encoder, &nbt).unwrap();
        let gz = encoder.finish().unwrap();
        let unique = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let dir =
            std::env::temp_dir().join(format!("hybridmc-level-{}-{unique}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("level.dat"), &gz).unwrap();
        assert_eq!(read_level_spawn(&dir), Some((120, 70, -42)));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn malformed_chunks_return_errors_instead_of_panicking() {
        assert!(decode_chunk_sections(&[]).is_err());
        assert!(decode_chunk_sections(b"\x0a\x00\x00").is_err());
    }
}
