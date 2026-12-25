//! Runtime world ownership for standby cleanup and emergency eviction.
//!
//! The tick loop owns a [`WorldRuntime`] with a byte-bounded [`ChunkCache`].
//! All operations here touch only in-memory metadata under short mutexes;
//! Anvil writes run in background Tokio tasks through [`flush_dirty_chunks`],
//! so the 20 TPS tick loop never performs file I/O or compression.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use mc_protocol::buf::Writer;
use mc_protocol::nbt;
use mc_protocol::packets::play;
use mc_protocol::registries_1_21_4::BIOME_PLAINS;
use mc_world::error::RegionError;
use mc_world::{
    decode_chunk_sections, encode_chunk_nbt, local_index, read_level_spawn, CacheError, ChunkCache,
    ChunkCacheStats, ChunkData, ChunkPos, PalettedContainer, RegionFile, MAX_BLOCK_STATE_ID,
    SECTION_VOLUME,
};
use tracing::{debug, warn};

/// Spawn chunk kept resident during standby hibernation.
pub const SPAWN_CHUNK: ChunkPos = ChunkPos { x: 0, z: 0 };
/// Emergency LRU eviction target: shrink to 75% of cache capacity.
pub const EMERGENCY_EVICT_KEEP_NUMERATOR: usize = 3;
pub const EMERGENCY_EVICT_KEEP_DENOMINATOR: usize = 4;
/// Default block state id (stone) when a client places a block before
/// inventory tracking is implemented.
pub const DEFAULT_PLACED_BLOCK_STATE: u32 = 1;
/// Overworld build height bounds in Minecraft 1.21.4.
pub const MIN_WORLD_Y: i32 = -64;
pub const MAX_WORLD_Y: i32 = 319;
/// Overworld section bounds: 24 sections covering `-64..=319`.
pub const MIN_SECTION_Y: i32 = -4;
pub const WORLD_SECTION_COUNT: usize = 24;
/// Default flat terrain block state ids (vanilla 1.21.4 registry ids).
pub const BLOCK_AIR: u32 = 0;
pub const BLOCK_STONE: u32 = 1;
pub const BLOCK_GRASS_BLOCK: u32 = 9;
pub const BLOCK_DIRT: u32 = 10;
pub const BLOCK_BEDROCK: u32 = 85;
/// Flat-world grass surface height (feet spawn at `y = 64`).
pub const FLAT_SURFACE_Y: i32 = 63;
/// Chunk batch radius sent right after joining: 3x3 chunks around spawn.
pub const INITIAL_CHUNK_RADIUS: i32 = 1;
/// Network palette bits for direct block-state storage (`15`).
const DIRECT_BITS: u8 = 15;
/// Heightmap bits for a 384-block world (`ceil(log2(385))`).
const HEIGHTMAP_BITS: usize = nbt::HEIGHTMAP_BITS;
/// Network `long`s hold `floor(64 / bits)` entries with per-long padding.
const HEIGHTMAP_ENTRIES_PER_LONG: usize = nbt::HEIGHTMAP_ENTRIES_PER_LONG;
/// Heightmap value stored in bits (not present for an empty column).
const EMPTY_COLUMN_HEIGHT: u32 = 0;
const REGION_CHUNKS_SIDE: i32 = 32;

/// Unique key for a 16×16×16 chunk section.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct SectionPos {
    pub chunk_x: i32,
    pub section_y: i32,
    pub chunk_z: i32,
}

impl SectionPos {
    #[must_use]
    pub const fn from_block(x: i32, y: i32, z: i32) -> Self {
        Self {
            chunk_x: x.div_euclid(16),
            section_y: y.div_euclid(16),
            chunk_z: z.div_euclid(16),
        }
    }

    #[must_use]
    pub const fn chunk_pos(self) -> ChunkPos {
        ChunkPos {
            x: self.chunk_x,
            z: self.chunk_z,
        }
    }
}

/// Default block state for flat overworld terrain at world height `y`.
#[must_use]
pub const fn flat_default_block(y: i32) -> u32 {
    if y < MIN_WORLD_Y || y > MAX_WORLD_Y {
        return BLOCK_AIR;
    }
    if y == MIN_WORLD_Y {
        BLOCK_BEDROCK
    } else if y < 61 {
        BLOCK_STONE
    } else if y < FLAT_SURFACE_Y {
        BLOCK_DIRT
    } else if y == FLAT_SURFACE_Y {
        BLOCK_GRASS_BLOCK
    } else {
        BLOCK_AIR
    }
}

const fn section_index_raw(x: u8, y: u8, z: u8) -> usize {
    ((y as usize) << 8) | ((z as usize) << 4) | (x as usize)
}

/// Materialize the default flat terrain for one 16×16×16 section.
fn flat_section(section_y: i32) -> PalettedContainer {
    let mut container = if section_y < 4 {
        PalettedContainer::uniform(BLOCK_STONE)
    } else {
        PalettedContainer::uniform(BLOCK_AIR)
    };
    if section_y == MIN_SECTION_Y {
        // Bottom layer of the world is bedrock instead of stone.
        for z in 0..16u8 {
            for x in 0..16u8 {
                let _ = container.set(section_index_raw(x, 0, z), BLOCK_BEDROCK);
            }
        }
    } else if section_y == 3 {
        // Section y=48..63 holds dirt at 61/62 and grass at 63 above stone.
        for z in 0..16u8 {
            for x in 0..16u8 {
                let _ = container.set(section_index_raw(x, 13, z), BLOCK_DIRT);
                let _ = container.set(section_index_raw(x, 14, z), BLOCK_DIRT);
                let _ = container.set(section_index_raw(x, 15, z), BLOCK_GRASS_BLOCK);
            }
        }
    }
    container
}

#[cfg(test)]
fn build_flat_sections() -> Vec<PalettedContainer> {
    (0..WORLD_SECTION_COUNT)
        .map(|index| flat_section(MIN_SECTION_Y + index as i32))
        .collect()
}

fn write_varint_u32(out: &mut Writer, value: u32) {
    out.varint(i32::try_from(value).unwrap_or(i32::MAX));
}

fn non_air_count(container: &PalettedContainer) -> usize {
    if let Some(value) = container.uniform_value() {
        return if value == BLOCK_AIR {
            0
        } else {
            SECTION_VOLUME
        };
    }
    (0..SECTION_VOLUME)
        .filter(|&index| container.get(index).unwrap_or(BLOCK_AIR) != BLOCK_AIR)
        .count()
}

/// Encode a paletted block-state container in the 1.21.4 network format.
///
/// Unlike Anvil storage (`mc_world` tightly packs longs), the network format
/// pads each long to `floor(64 / bits)` entries. Indirect palettes store
/// palette indices in the data array; direct mode stores resolved state ids.
fn encode_block_palette(container: &PalettedContainer, out: &mut Writer) {
    if let Some(value) = container.uniform_value() {
        out.u8(0);
        write_varint_u32(out, value);
        out.varint(0);
        return;
    }

    let bits = container.bits_per_entry();
    out.u8(bits);
    if bits != DIRECT_BITS {
        let Some(palette) = container.palette() else {
            // Defensive: a non-uniform container should always carry a palette
            // when not in direct mode. Encode an empty one instead of panicking.
            out.varint(0);
            out.varint(0);
            return;
        };
        out.varint(i32::try_from(palette.len()).unwrap_or(i32::MAX));
        for &entry in palette {
            write_varint_u32(out, entry);
        }
    }

    let bits_usize = usize::from(bits.max(1));
    let entries_per_long = 64 / bits_usize;
    let long_count = SECTION_VOLUME.div_ceil(entries_per_long);
    out.varint(i32::try_from(long_count).unwrap_or(i32::MAX));
    let mut words = vec![0u64; long_count];
    let mask = (1u32 << bits) - 1;
    for index in 0..SECTION_VOLUME {
        let resolved = container.get(index).unwrap_or(BLOCK_AIR);
        let raw = if bits == DIRECT_BITS {
            resolved
        } else {
            container
                .palette()
                .and_then(|palette| palette.iter().position(|&value| value == resolved))
                .map_or(0, |position| position as u32)
        };
        let slot = index / entries_per_long;
        let offset = (index % entries_per_long) * bits_usize;
        if let Some(word) = words.get_mut(slot) {
            *word |= u64::from(raw & mask) << offset;
        }
    }
    for word in words {
        out.i64(word as i64);
    }
}

/// Encode a uniform paletted container (used for the plains biome section).
fn encode_uniform_palette(value: u32, out: &mut Writer) {
    out.u8(0);
    write_varint_u32(out, value);
    out.varint(0);
}

/// Encode the 24 chunk sections (block states + biomes) for `map_chunk`.
#[must_use]
pub fn encode_chunk_sections(sections: &[PalettedContainer]) -> Vec<u8> {
    let mut out = Writer::with_capacity(sections.len() * 96);
    for container in sections {
        let count = i16::try_from(non_air_count(container)).unwrap_or(i16::MAX);
        out.i16(count);
        encode_block_palette(container, &mut out);
        encode_uniform_palette(BIOME_PLAINS, &mut out);
    }
    out.into_bytes()
}

/// Compute packed `MOTION_BLOCKING`/`WORLD_SURFACE` heightmap longs from the
/// section containers of one chunk. Columns are ordered x-fastest.
#[must_use]
pub fn compute_heightmap_longs(sections: &[PalettedContainer]) -> Vec<i64> {
    let mut words = vec![0i64; nbt::HEIGHTMAP_LONGS];
    let mask = (1i64 << HEIGHTMAP_BITS) - 1;
    for z in 0..16u8 {
        for x in 0..16u8 {
            let column = usize::from(x) + usize::from(z) * 16;
            let mut height = EMPTY_COLUMN_HEIGHT;
            'search: for section_index in (0..WORLD_SECTION_COUNT).rev() {
                let Some(container) = sections.get(section_index) else {
                    continue;
                };
                let section_y = MIN_SECTION_Y + section_index as i32;
                let base_y = section_y * 16;
                for local_y in (0..16u8).rev() {
                    let state = container
                        .get(section_index_raw(x, local_y, z))
                        .unwrap_or(BLOCK_AIR);
                    if state != BLOCK_AIR {
                        let world_y = base_y + i32::from(local_y);
                        height = (world_y - MIN_WORLD_Y + 1).max(0) as u32;
                        break 'search;
                    }
                }
            }
            let slot = column / HEIGHTMAP_ENTRIES_PER_LONG;
            let offset = (column % HEIGHTMAP_ENTRIES_PER_LONG) * HEIGHTMAP_BITS;
            if let Some(word) = words.get_mut(slot) {
                *word |= (i64::from(height) & mask) << offset;
            }
        }
    }
    words
}

/// Heightmaps anonymous compound for a chunk's section containers.
#[must_use]
pub fn encode_chunk_heightmaps(sections: &[PalettedContainer]) -> Vec<u8> {
    let motion_blocking = compute_heightmap_longs(sections);
    // No non-solid blocks are generated, so both heightmaps match.
    let world_surface = motion_blocking.clone();
    nbt::encode_heightmaps(&motion_blocking, &world_surface)
}

/// Build a `map_chunk` packet from 24 section containers.
#[must_use]
pub fn build_map_chunk(pos: ChunkPos, sections: &[PalettedContainer]) -> play::MapChunk {
    play::MapChunk {
        x: pos.x,
        z: pos.z,
        heightmaps: encode_chunk_heightmaps(sections),
        chunk_data: encode_chunk_sections(sections),
        block_entities: Vec::new(),
        light: play::LightData::full_sky_overworld(),
    }
}

/// Deterministic initial chunk batch order: spawn chunk first, then its
/// eight neighbors in a clockwise ring starting east.
#[must_use]
pub fn initial_chunk_positions() -> Vec<ChunkPos> {
    initial_chunk_positions_around(SPAWN_CHUNK)
}

/// Deterministic 3×3 chunk order centered on `center`.
#[must_use]
pub fn initial_chunk_positions_around(center: ChunkPos) -> Vec<ChunkPos> {
    let mut positions = Vec::with_capacity(9);
    positions.push(center);
    for (dx, dz) in [
        (1, 0),
        (1, 1),
        (0, 1),
        (-1, 1),
        (-1, 0),
        (-1, -1),
        (0, -1),
        (1, -1),
    ] {
        positions.push(ChunkPos {
            x: center.x + dx,
            z: center.z + dz,
        });
    }
    positions
}

/// Square chunk positions around `center` within `radius`, center first.
#[must_use]
pub fn chunk_positions_in_radius(center: ChunkPos, radius: i32) -> Vec<ChunkPos> {
    if radius <= 0 {
        return vec![center];
    }
    if radius == 1 {
        return initial_chunk_positions_around(center);
    }
    let mut positions = Vec::new();
    positions.push(center);
    for ring in 1..=radius {
        for dz in -ring..=ring {
            for dx in -ring..=ring {
                if dx.abs().max(dz.abs()) != ring {
                    continue;
                }
                positions.push(ChunkPos {
                    x: center.x + dx,
                    z: center.z + dz,
                });
            }
        }
    }
    positions
}

/// In-memory world state shared by scaling actions and block synchronization.
#[derive(Debug)]
pub struct WorldRuntime {
    cache: ChunkCache,
    dirty: Mutex<HashSet<ChunkPos>>,
    /// Block states stored exclusively in `PalettedContainer` (Rule 1.2).
    sections: Mutex<HashMap<SectionPos, PalettedContainer>>,
    world_dir: PathBuf,
    /// Overworld spawn point read from `level.dat` (defaults to `(0, 64, 0)`).
    spawn: (i32, i32, i32),
    /// Chunks whose sections were loaded from Anvil region files.
    loaded_anvil: Mutex<HashSet<ChunkPos>>,
    /// Chunks already checked on disk (present or missing) to avoid re-reads.
    disk_checked: Mutex<HashSet<ChunkPos>>,
}

/// Result of entering standby: chunks evicted and dirty payloads to flush.
#[derive(Debug)]
pub struct StandbyOutcome {
    pub evicted_chunks: usize,
    pub dirty_chunks: Vec<(ChunkPos, ChunkData)>,
    pub world_dir: PathBuf,
}

impl WorldRuntime {
    /// Create a runtime rooted at `${SERVER_DATA_DIR}/world`.
    pub fn new(data_dir: &Path, capacity_bytes: usize) -> Result<Self, CacheError> {
        Self::with_world_dir(data_dir.join("world"), capacity_bytes)
    }

    /// Create a runtime rooted at an explicit world directory
    /// (`world/` or `worlds/<WORLD_NAME>/`).
    pub fn with_world_dir(
        world_dir: impl Into<PathBuf>,
        capacity_bytes: usize,
    ) -> Result<Self, CacheError> {
        let world_dir = world_dir.into();
        let spawn = read_level_spawn(&world_dir).unwrap_or((0, 64, 0));
        Ok(Self {
            cache: ChunkCache::new(capacity_bytes)?,
            dirty: Mutex::new(HashSet::new()),
            sections: Mutex::new(HashMap::new()),
            world_dir,
            spawn,
            loaded_anvil: Mutex::new(HashSet::new()),
            disk_checked: Mutex::new(HashSet::new()),
        })
    }

    /// Overworld spawn point `(x, y, z)` from `level.dat`.
    #[must_use]
    pub const fn spawn_block(&self) -> (i32, i32, i32) {
        self.spawn
    }

    /// Chunk containing the overworld spawn point.
    #[must_use]
    pub const fn spawn_chunk(&self) -> ChunkPos {
        ChunkPos {
            x: self.spawn.0.div_euclid(16),
            z: self.spawn.2.div_euclid(16),
        }
    }

    /// `true` when `pos` has sections loaded from an Anvil region file.
    #[must_use]
    pub fn is_anvil_loaded(&self, pos: ChunkPos) -> bool {
        self.loaded_anvil
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .contains(&pos)
    }

    /// Load one chunk from Anvil region storage into the runtime section map.
    ///
    /// Blocking: callers must run this inside `spawn_blocking`, never on the
    /// tick loop. Runtime edits already present in `sections` are preserved.
    /// Returns `true` when the chunk existed on disk and was decoded.
    pub fn load_chunk_from_disk(&self, pos: ChunkPos) -> bool {
        {
            let checked = self
                .disk_checked
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            if checked.contains(&pos) {
                drop(checked);
                return self.is_anvil_loaded(pos);
            }
        }
        let region = RegionFile::for_region(
            &self.world_dir,
            pos.x.div_euclid(REGION_CHUNKS_SIDE),
            pos.z.div_euclid(REGION_CHUNKS_SIDE),
        );
        let decoded = match region.read_chunk_blocking(pos.x, pos.z) {
            Ok(Some(data)) => match decode_chunk_sections(&data.nbt) {
                Ok(sections) => Some(sections),
                Err(err) => {
                    warn!(chunk_x = pos.x, chunk_z = pos.z, error = %err, "failed to decode Anvil chunk");
                    None
                }
            },
            Ok(None) => None,
            Err(err) => {
                debug!(chunk_x = pos.x, chunk_z = pos.z, error = %err, "no readable Anvil chunk");
                None
            }
        };
        self.disk_checked
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .insert(pos);
        let Some(sections) = decoded else {
            return false;
        };
        {
            let mut guard = self
                .sections
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            for section in sections {
                let sec_pos = SectionPos {
                    chunk_x: pos.x,
                    section_y: section.section_y,
                    chunk_z: pos.z,
                };
                guard.entry(sec_pos).or_insert(section.blocks);
            }
        }
        self.loaded_anvil
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .insert(pos);
        true
    }

    fn section_for(
        sections: &HashMap<SectionPos, PalettedContainer>,
        loaded_anvil: &HashSet<ChunkPos>,
        pos: ChunkPos,
        section_y: i32,
    ) -> PalettedContainer {
        let sec_pos = SectionPos {
            chunk_x: pos.x,
            section_y,
            chunk_z: pos.z,
        };
        if let Some(container) = sections.get(&sec_pos) {
            container.clone()
        } else if loaded_anvil.contains(&pos) {
            PalettedContainer::uniform(BLOCK_AIR)
        } else {
            flat_section(section_y)
        }
    }

    fn chunk_sections_for(
        sections: &HashMap<SectionPos, PalettedContainer>,
        loaded_anvil: &HashSet<ChunkPos>,
        pos: ChunkPos,
    ) -> Vec<(i32, PalettedContainer)> {
        (0..WORLD_SECTION_COUNT)
            .map(|index| {
                let section_y = MIN_SECTION_Y + index as i32;
                (
                    section_y,
                    Self::section_for(sections, loaded_anvil, pos, section_y),
                )
            })
            .collect()
    }

    /// Update a single block state in its `PalettedContainer` section and mark
    /// the enclosing chunk dirty. Returns `None` if `y` is out of world bounds
    /// or the block state exceeds the 15-bit direct palette limit.
    pub fn set_block(&self, x: i32, y: i32, z: i32, block_state: u32) -> Option<()> {
        if !(MIN_WORLD_Y..=MAX_WORLD_Y).contains(&y) {
            return None;
        }
        let sec_pos = SectionPos::from_block(x, y, z);
        let idx = local_index(
            x.rem_euclid(16) as u8,
            y.rem_euclid(16) as u8,
            z.rem_euclid(16) as u8,
        )?;
        if block_state > MAX_BLOCK_STATE_ID {
            return None;
        }
        let chunk_pos = sec_pos.chunk_pos();
        let anvil_loaded = self
            .loaded_anvil
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .contains(&chunk_pos);
        {
            let mut sections = self
                .sections
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            let container = sections.entry(sec_pos).or_insert_with(|| {
                if anvil_loaded {
                    PalettedContainer::uniform(BLOCK_AIR)
                } else {
                    flat_section(sec_pos.section_y)
                }
            });
            container.set(idx, block_state).ok()?;
        }
        self.dirty
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .insert(chunk_pos);
        Some(())
    }

    /// Read a block state from its `PalettedContainer` section, falling back to
    /// the generated flat terrain when no runtime edit exists for that section.
    #[must_use]
    pub fn get_block(&self, x: i32, y: i32, z: i32) -> u32 {
        if !(MIN_WORLD_Y..=MAX_WORLD_Y).contains(&y) {
            return BLOCK_AIR;
        }
        let sec_pos = SectionPos::from_block(x, y, z);
        let Some(idx) = local_index(
            x.rem_euclid(16) as u8,
            y.rem_euclid(16) as u8,
            z.rem_euclid(16) as u8,
        ) else {
            return BLOCK_AIR;
        };
        {
            let sections = self
                .sections
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            if let Some(container) = sections.get(&sec_pos) {
                return container.get(idx).unwrap_or(BLOCK_AIR);
            }
        }
        let anvil_loaded = self
            .loaded_anvil
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .contains(&sec_pos.chunk_pos());
        if anvil_loaded {
            BLOCK_AIR
        } else {
            flat_default_block(y)
        }
    }

    /// Update the LRU access tick of a genuinely cached chunk, if present.
    /// Returns `false` when the chunk is not in the cache; never fabricates
    /// placeholder chunk payloads.
    pub fn touch_chunk(&self, pos: ChunkPos, tick: u64) -> bool {
        self.cache.get(pos, tick).is_some()
    }

    /// Build the ordered packet bodies for the initial 3×3 chunk batch:
    /// `ChunkBatchStart`, nine `MapChunk` packets (spawn chunk first), and
    /// `ChunkBatchFinished { batch_size: 9 }`.
    ///
    /// Snapshots runtime sections under a short mutex, then performs all
    /// paletted-container repacking and packet encoding in the caller's task
    /// (the server calls this from `spawn_blocking`, off the tick loop).
    #[must_use]
    pub fn build_initial_chunk_batch_packets(&self) -> Vec<Vec<u8>> {
        self.build_chunk_batch_packets(self.spawn_chunk(), INITIAL_CHUNK_RADIUS)
    }

    /// Build a chunk batch (`ChunkBatchStart`, `MapChunk`s, `ChunkBatchFinished`)
    /// for every chunk within `radius` of `center`, center first.
    ///
    /// Blocking work (Anvil decode + packet encoding) must be invoked from
    /// `spawn_blocking`; only short mutex snapshots happen here.
    #[must_use]
    pub fn build_chunk_batch_packets(&self, center: ChunkPos, radius: i32) -> Vec<Vec<u8>> {
        let positions = chunk_positions_in_radius(center, radius);
        let (runtime_sections, loaded_anvil) = {
            let sections = self
                .sections
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            let loaded = self
                .loaded_anvil
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            (sections.clone(), loaded.clone())
        };

        let mut packets = Vec::with_capacity(positions.len() + 2);
        packets.push(play::ChunkBatchStart.encode());
        for &pos in &positions {
            let chunk_sections = Self::chunk_sections_for(&runtime_sections, &loaded_anvil, pos);
            let containers: Vec<PalettedContainer> = chunk_sections
                .into_iter()
                .map(|(_, container)| container)
                .collect();
            packets.push(build_map_chunk(pos, &containers).encode());
        }
        let batch_size = i32::try_from(positions.len()).unwrap_or(i32::MAX);
        packets.push(play::ChunkBatchFinished { batch_size }.encode());
        packets
    }

    /// Build a single `map_chunk` packet for `pos`, merging runtime edits and
    /// Anvil-loaded sections with generated flat terrain.
    #[must_use]
    pub fn build_chunk_packet(&self, pos: ChunkPos) -> Vec<u8> {
        let (runtime_sections, loaded_anvil) = {
            let sections = self
                .sections
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            let loaded = self
                .loaded_anvil
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            (sections.clone(), loaded.clone())
        };
        let chunk_sections = Self::chunk_sections_for(&runtime_sections, &loaded_anvil, pos);
        let containers: Vec<PalettedContainer> = chunk_sections
            .into_iter()
            .map(|(_, container)| container)
            .collect();
        build_map_chunk(pos, &containers).encode()
    }

    /// Number of allocated paletted sections currently tracking block edits.
    #[must_use]
    pub fn section_count(&self) -> usize {
        self.sections
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .len()
    }

    /// Borrow the bounded chunk cache.
    #[must_use]
    pub fn cache(&self) -> &ChunkCache {
        &self.cache
    }

    /// Cache statistics for diagnostics and tests.
    #[must_use]
    pub fn stats(&self) -> ChunkCacheStats {
        self.cache.stats()
    }

    /// World directory containing `region/r.X.Z.mca`.
    #[must_use]
    pub fn world_dir(&self) -> &Path {
        &self.world_dir
    }

    /// Insert a decoded chunk, optionally marking it dirty for the next flush.
    pub fn insert_chunk(
        &self,
        pos: ChunkPos,
        data: Arc<ChunkData>,
        tick: u64,
        dirty: bool,
    ) -> Result<Vec<ChunkPos>, CacheError> {
        let evicted = self.cache.insert(pos, data, tick)?;
        let mut dirty_set = self
            .dirty
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        for evicted_pos in &evicted {
            dirty_set.remove(evicted_pos);
        }
        if dirty {
            dirty_set.insert(pos);
        }
        Ok(evicted)
    }

    /// Mark an already-cached chunk as dirty.
    pub fn mark_dirty(&self, pos: ChunkPos) -> bool {
        if self.cache.peek(pos).is_none() {
            return false;
        }
        self.dirty
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .insert(pos);
        true
    }

    /// Number of chunks waiting to be flushed.
    #[must_use]
    pub fn dirty_count(&self) -> usize {
        self.dirty
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .len()
    }

    /// Snapshot dirty chunks as compressed Anvil payloads and clear the dirty
    /// set. Cached payloads (if any) are flushed verbatim; otherwise the
    /// runtime `PalettedContainer` sections are encoded as modern chunk NBT.
    ///
    /// Blocking (zlib compression + NBT encoding): call from `spawn_blocking`
    /// or from the shutdown path, never from the 20 TPS tick loop.
    pub fn snapshot_dirty_for_flush(&self) -> Vec<(ChunkPos, ChunkData)> {
        let dirty_positions: Vec<ChunkPos> = {
            let mut dirty_set = self
                .dirty
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            let drained = dirty_set.drain().collect();
            dirty_set.shrink_to_fit();
            drained
        };
        let mut dirty_chunks = Vec::with_capacity(dirty_positions.len());
        for pos in dirty_positions {
            if let Some(data) = self.cache.peek(pos) {
                dirty_chunks.push((pos, (*data).clone()));
                continue;
            }
            let (runtime_sections, loaded_anvil) = {
                let sections = self
                    .sections
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner());
                let loaded = self
                    .loaded_anvil
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner());
                (sections.clone(), loaded.clone())
            };
            let chunk_sections = Self::chunk_sections_for(&runtime_sections, &loaded_anvil, pos);
            let nbt = encode_chunk_nbt(pos, &chunk_sections);
            dirty_chunks.push((pos, ChunkData::zlib(nbt)));
        }
        dirty_chunks
    }

    /// Standby transition: snapshot dirty chunks for background persistence,
    /// then evict every non-spawn chunk from the cache (including ticketed
    /// entries, because standby only runs with zero players).
    pub fn enter_standby(&self) -> StandbyOutcome {
        let dirty_chunks = self.snapshot_dirty_for_flush();
        let spawn_chunk = self.spawn_chunk();
        let evicted = self.cache.evict_except(&[spawn_chunk]);
        // Release non-spawn section maps during idle maintenance (Rule 1.3).
        {
            let mut sections = self
                .sections
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            sections.retain(|pos, _| pos.chunk_pos() == spawn_chunk);
            sections.shrink_to_fit();
        }
        StandbyOutcome {
            evicted_chunks: evicted.len(),
            dirty_chunks,
            world_dir: self.world_dir.clone(),
        }
    }

    /// Emergency memory pressure: evict un-ticketed LRU chunks until the cache
    /// uses at most 75% of its byte budget. Returns the number of evicted chunks.
    pub fn emergency_evict(&self) -> usize {
        let stats = self.cache.stats();
        let target = stats
            .capacity_bytes
            .saturating_mul(EMERGENCY_EVICT_KEEP_NUMERATOR)
            / EMERGENCY_EVICT_KEEP_DENOMINATOR;
        let evicted = self.cache.evict_unticketed_to(target);
        if !evicted.is_empty() {
            let mut dirty_set = self
                .dirty
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            for pos in &evicted {
                dirty_set.remove(pos);
            }
        }
        evicted.len()
    }
}

/// Persist dirty chunks to Anvil region files in the background.
///
/// Writes are grouped per region so the region handle serializes updates to
/// its location table. Each [`RegionFile`] call offloads compression and file
/// I/O to Tokio's blocking pool.
pub async fn flush_dirty_chunks(
    world_dir: PathBuf,
    chunks: Vec<(ChunkPos, ChunkData)>,
) -> Result<usize, RegionError> {
    let mut by_region: HashMap<(i32, i32), Vec<(ChunkPos, ChunkData)>> = HashMap::new();
    for (pos, data) in chunks {
        let region_x = pos.x.div_euclid(REGION_CHUNKS_SIDE);
        let region_z = pos.z.div_euclid(REGION_CHUNKS_SIDE);
        by_region
            .entry((region_x, region_z))
            .or_default()
            .push((pos, data));
    }
    let mut written = 0usize;
    for ((region_x, region_z), mut entries) in by_region {
        entries.sort_by_key(|(pos, _)| (pos.x, pos.z));
        let region = RegionFile::for_region(&world_dir, region_x, region_z);
        for (pos, data) in entries {
            region.write_chunk(pos.x, pos.z, data).await?;
            written += 1;
        }
    }
    Ok(written)
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]
mod tests {
    use super::*;
    use mc_world::ChunkCompression;
    use uuid::Uuid;

    fn temp_dir(label: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("hybridmc-{label}-{}", Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn chunk(bytes: usize) -> Arc<ChunkData> {
        Arc::new(ChunkData {
            compression: ChunkCompression::Zlib,
            nbt: vec![0xab; bytes],
        })
    }

    #[test]
    fn standby_keeps_spawn_evicts_rest_and_reports_dirty_chunks() {
        let dir = temp_dir("standby");
        let runtime = WorldRuntime::new(&dir, 1024).unwrap();
        let spawn = SPAWN_CHUNK;
        let far = ChunkPos { x: 12, z: -4 };
        runtime.insert_chunk(spawn, chunk(100), 1, true).unwrap();
        runtime.insert_chunk(far, chunk(100), 2, true).unwrap();
        runtime
            .insert_chunk(ChunkPos { x: 1, z: 0 }, chunk(100), 3, false)
            .unwrap();
        assert_eq!(runtime.dirty_count(), 2);

        let outcome = runtime.enter_standby();
        assert_eq!(outcome.evicted_chunks, 2);
        assert_eq!(outcome.dirty_chunks.len(), 2);
        assert_eq!(runtime.dirty_count(), 0);
        assert_eq!(runtime.stats().entries, 1);
        assert!(runtime.cache().peek(spawn).is_some());
        assert!(runtime.cache().peek(far).is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn flush_dirty_chunks_writes_readable_anvil_records() {
        let dir = temp_dir("flush");
        let runtime = WorldRuntime::new(&dir, 4096).unwrap();
        let pos = ChunkPos { x: -3, z: 40 };
        runtime.insert_chunk(pos, chunk(64), 1, true).unwrap();
        let outcome = runtime.enter_standby();
        let written = flush_dirty_chunks(outcome.world_dir, outcome.dirty_chunks)
            .await
            .unwrap();
        assert_eq!(written, 1);

        let region_x = pos.x.div_euclid(32);
        let region_z = pos.z.div_euclid(32);
        let region = RegionFile::for_region(runtime.world_dir(), region_x, region_z);
        let loaded = region.read_chunk(pos.x, pos.z).await.unwrap().unwrap();
        assert_eq!(loaded.nbt, vec![0xab; 64]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn emergency_evict_shrinks_to_three_quarters() {
        let dir = temp_dir("emergency");
        let runtime = WorldRuntime::new(&dir, 400).unwrap();
        for x in 0..4 {
            runtime
                .insert_chunk(ChunkPos { x, z: 0 }, chunk(100), x as u64, true)
                .unwrap();
        }
        // Capacity 400, target 300 -> evicts the oldest single chunk.
        assert_eq!(runtime.emergency_evict(), 1);
        assert_eq!(runtime.stats().used_bytes, 300);
        assert_eq!(runtime.dirty_count(), 3);
        assert!(runtime.emergency_evict() == 0);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn block_edits_use_paletted_sections_and_mark_chunks_dirty() {
        let dir = temp_dir("blocks");
        let runtime = WorldRuntime::new(&dir, 4096).unwrap();
        assert_eq!(runtime.get_block(-1, 64, 17), 0);
        assert_eq!(runtime.set_block(-1, 64, 17, 1), Some(()));
        assert_eq!(runtime.get_block(-1, 64, 17), 1);
        assert_eq!(runtime.section_count(), 1);
        assert_eq!(runtime.dirty_count(), 1);
        // Out-of-bounds y is rejected cleanly.
        assert_eq!(runtime.set_block(0, 400, 0, 1), None);
        assert_eq!(runtime.set_block(0, -65, 0, 1), None);
        // Standby drops non-spawn sections.
        let _ = runtime.enter_standby();
        assert_eq!(runtime.section_count(), 0);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn flat_default_terrain_layers_and_edit_fallback() {
        assert_eq!(flat_default_block(-65), BLOCK_AIR);
        assert_eq!(flat_default_block(320), BLOCK_AIR);
        assert_eq!(flat_default_block(-64), BLOCK_BEDROCK);
        assert_eq!(flat_default_block(-63), BLOCK_STONE);
        assert_eq!(flat_default_block(0), BLOCK_STONE);
        assert_eq!(flat_default_block(60), BLOCK_STONE);
        assert_eq!(flat_default_block(61), BLOCK_DIRT);
        assert_eq!(flat_default_block(62), BLOCK_DIRT);
        assert_eq!(flat_default_block(63), BLOCK_GRASS_BLOCK);
        assert_eq!(flat_default_block(64), BLOCK_AIR);

        let dir = temp_dir("flat");
        let runtime = WorldRuntime::new(&dir, 4096).unwrap();
        assert_eq!(runtime.get_block(5, -64, -7), BLOCK_BEDROCK);
        assert_eq!(runtime.get_block(5, 20, -7), BLOCK_STONE);
        assert_eq!(runtime.get_block(5, 62, -7), BLOCK_DIRT);
        assert_eq!(runtime.get_block(5, 63, -7), BLOCK_GRASS_BLOCK);
        assert_eq!(runtime.get_block(5, 64, -7), BLOCK_AIR);

        // Editing one block materializes the section from flat terrain rather
        // than losing the surrounding stone layers.
        assert_eq!(runtime.set_block(5, 70, -7, BLOCK_STONE), Some(()));
        assert_eq!(runtime.get_block(5, 70, -7), BLOCK_STONE);
        assert_eq!(runtime.get_block(5, 69, -7), BLOCK_AIR);
        assert_eq!(runtime.get_block(5, 40, -7), BLOCK_STONE);
        assert_eq!(runtime.section_count(), 1);

        assert_eq!(runtime.set_block(5, 50, -7, BLOCK_AIR), Some(()));
        assert_eq!(runtime.get_block(5, 50, -7), BLOCK_AIR);
        assert_eq!(runtime.get_block(5, 49, -7), BLOCK_STONE);
        assert_eq!(runtime.get_block(5, 63, -7), BLOCK_GRASS_BLOCK);
        // Invalid state ids and heights are rejected.
        assert_eq!(runtime.set_block(0, 400, 0, 1), None);
        assert_eq!(
            runtime.set_block(0, 0, 0, mc_world::MAX_BLOCK_STATE_ID + 1),
            None
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn flat_sections_encode_vanilla_network_palettes_and_biomes() {
        let sections = build_flat_sections();
        assert_eq!(sections.len(), WORLD_SECTION_COUNT);
        let data = encode_chunk_sections(&sections);
        let mut reader = mc_protocol::Reader::new(&data);

        // Section 0: bedrock bottom layer over stone (two-entry palette).
        assert_eq!(reader.i16().unwrap(), 4096);
        assert_eq!(reader.u8().unwrap(), 4);
        let palette_len = reader.varint().unwrap();
        assert_eq!(palette_len, 2);
        let palette: Vec<u32> = (0..palette_len)
            .map(|_| reader.varint().unwrap() as u32)
            .collect();
        assert!(palette.contains(&BLOCK_BEDROCK));
        assert!(palette.contains(&BLOCK_STONE));
        // 4096 entries / 16 per long with padded 4-bit packing = 256 longs.
        assert_eq!(reader.varint().unwrap(), 256);
        reader.read_bytes(256 * 8).unwrap();
        // Biome: uniform plains id 40 with no data longs.
        assert_eq!(reader.u8().unwrap(), 0);
        assert_eq!(reader.varint().unwrap(), BIOME_PLAINS as i32);
        assert_eq!(reader.varint().unwrap(), 0);

        // Sections 1..=6 are uniform stone: 0 bits, palette value 1, 0 longs.
        for _ in 0..6 {
            assert_eq!(reader.i16().unwrap(), 4096);
            assert_eq!(reader.u8().unwrap(), 0);
            assert_eq!(reader.varint().unwrap(), BLOCK_STONE as i32);
            assert_eq!(reader.varint().unwrap(), 0);
            assert_eq!(reader.u8().unwrap(), 0);
            assert_eq!(reader.varint().unwrap(), BIOME_PLAINS as i32);
            assert_eq!(reader.varint().unwrap(), 0);
        }

        // Section 7 (y=48..63): stone/dirt/grass three-entry palette.
        assert_eq!(reader.i16().unwrap(), 4096);
        assert_eq!(reader.u8().unwrap(), 4);
        assert_eq!(reader.varint().unwrap(), 3);
        for _ in 0..3 {
            let _ = reader.varint().unwrap();
        }
        assert_eq!(reader.varint().unwrap(), 256);
        reader.read_bytes(256 * 8).unwrap();
        assert_eq!(reader.u8().unwrap(), 0);
        assert_eq!(reader.varint().unwrap(), BIOME_PLAINS as i32);
        assert_eq!(reader.varint().unwrap(), 0);

        // Remaining 16 sections are uniform air with empty block count.
        for _ in 8..WORLD_SECTION_COUNT {
            assert_eq!(reader.i16().unwrap(), 0);
            assert_eq!(reader.u8().unwrap(), 0);
            assert_eq!(reader.varint().unwrap(), BLOCK_AIR as i32);
            assert_eq!(reader.varint().unwrap(), 0);
            assert_eq!(reader.u8().unwrap(), 0);
            assert_eq!(reader.varint().unwrap(), BIOME_PLAINS as i32);
            assert_eq!(reader.varint().unwrap(), 0);
        }
        assert!(reader.is_empty());
    }

    #[test]
    fn heightmaps_use_nine_bit_padded_longs_and_37_words() {
        let sections = build_flat_sections();
        let longs = compute_heightmap_longs(&sections);
        assert_eq!(longs.len(), 37);
        assert_eq!(nbt::HEIGHTMAP_LONGS, 37);
        // 7 entries per long * 9 bits = 63 bits; one padding bit stays zero.
        let expected_128 = (0..7).fold(0i64, |acc, slot| acc | (128i64 << (slot * 9)));
        for &word in longs.iter().take(36) {
            assert_eq!(word, expected_128);
        }
        // Last long holds 256 - 36*7 = 4 columns (x/z 15,15 area).
        let expected_last = (0..4).fold(0i64, |acc, slot| acc | (128i64 << (slot * 9)));
        assert_eq!(longs[36], expected_last);

        let heightmaps = encode_chunk_heightmaps(&sections);
        mc_protocol::nbt::validate_anonymous_compound(&heightmaps).unwrap();
        let long_count = heightmaps.len();
        assert!(long_count > 37 * 8 * 2);

        // Raising one column changes only that column's stored value.
        let mut edited = sections;
        let mut surface = flat_section(4);
        let _ = surface.set(section_index_raw(2, 5, 4), BLOCK_STONE);
        edited[8] = surface;
        let changed = compute_heightmap_longs(&edited);
        // Column index = z*16 + x = 4*16 + 2 = 66; slot 66/7 = 9, offset 3*9.
        let mask = (1i64 << 9) - 1;
        assert_eq!((changed[9] >> 27) & mask, (64 + 5 + 64 + 1) as i64);
        let mut expected = longs.clone();
        expected[9] = (expected[9] & !(mask << 27)) | (134i64 << 27);
        assert_eq!(changed, expected);
    }

    #[test]
    fn map_chunk_packet_round_trips_with_full_sky_light() {
        let sections = build_flat_sections();
        let packet = build_map_chunk(ChunkPos { x: -2, z: 3 }, &sections);
        let body = packet.encode();
        let (id, payload) = mc_protocol::packets::split_packet(&body).unwrap();
        assert_eq!(id, play::clientbound::MAP_CHUNK);
        let decoded = play::MapChunk::decode(payload).unwrap();
        assert_eq!(decoded.x, -2);
        assert_eq!(decoded.z, 3);
        assert!(decoded.block_entities.is_empty());
        assert_eq!(decoded.light.sky_light.len(), 26);
        assert_eq!(decoded.light.sky_light_mask, vec![0x03ff_ffff]);
        assert_eq!(decoded.light.empty_block_light_mask, vec![0x03ff_ffff]);
        assert_eq!(decoded, packet);
        mc_protocol::nbt::validate_anonymous_compound(&decoded.heightmaps).unwrap();
    }

    #[test]
    fn initial_chunk_batch_is_ordered_and_uses_offline_generation() {
        assert_eq!(INITIAL_CHUNK_RADIUS, 1);
        let positions = initial_chunk_positions();
        assert_eq!(positions.len(), 9);
        assert_eq!(positions.first(), Some(&SPAWN_CHUNK));
        let mut unique = std::collections::HashSet::new();
        for pos in &positions {
            assert!(pos.x.abs() <= 1 && pos.z.abs() <= 1);
            assert!(unique.insert((pos.x, pos.z)));
        }
        assert_eq!(unique.len(), 9);

        let dir = temp_dir("batch");
        let runtime = WorldRuntime::new(&dir, 4096).unwrap();
        let packets = runtime.build_initial_chunk_batch_packets();
        assert_eq!(packets.len(), 11);
        let (id, payload) = mc_protocol::packets::split_packet(&packets[0]).unwrap();
        assert_eq!(id, play::clientbound::CHUNK_BATCH_START);
        assert!(payload.is_empty());
        for (index, body) in packets.iter().enumerate().take(10).skip(1) {
            let (id, payload) = mc_protocol::packets::split_packet(body).unwrap();
            assert_eq!(id, play::clientbound::MAP_CHUNK);
            let chunk = play::MapChunk::decode(payload).unwrap();
            let expected = positions[index - 1];
            assert_eq!((chunk.x, chunk.z), (expected.x, expected.z));
            assert!(chunk.light.sky_light.iter().all(|a| a.len() == 2048));
        }
        let (id, payload) = mc_protocol::packets::split_packet(&packets[10]).unwrap();
        assert_eq!(id, play::clientbound::CHUNK_BATCH_FINISHED);
        assert_eq!(
            play::ChunkBatchFinished::decode(payload)
                .unwrap()
                .batch_size,
            9
        );

        // A single chunk packet helper matches the batch entry.
        let single = runtime.build_chunk_packet(SPAWN_CHUNK);
        assert_eq!(single, packets[1]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn anvil_chunk_load_resolves_property_states() {
        let dir = temp_dir("anvil-load");
        let world_dir = dir.join("world");
        std::fs::create_dir_all(world_dir.join("region")).unwrap();
        let pos = ChunkPos { x: 6, z: -3 };
        let mut section = PalettedContainer::uniform(0);
        let index = local_index(2, 8, 3).unwrap();
        section.set(index, 2997).unwrap();
        let nbt = encode_chunk_nbt(pos, &[(4, section)]);
        let region = RegionFile::for_region(&world_dir, 0, -1);
        region
            .write_chunk(
                pos.x,
                pos.z,
                ChunkData {
                    compression: ChunkCompression::Zlib,
                    nbt,
                },
            )
            .await
            .unwrap();

        let runtime = WorldRuntime::with_world_dir(&world_dir, 4096).unwrap();
        assert!(runtime.load_chunk_from_disk(pos));
        assert!(runtime.is_anvil_loaded(pos));
        // Global coordinates corresponding to local (2, 8, 3) in section 4.
        assert_eq!(runtime.get_block(6 * 16 + 2, 4 * 16 + 8, -3 * 16 + 3), 2997);
        // Loaded Anvil chunks replace flat terrain outside edited sections.
        assert_eq!(
            runtime.get_block(6 * 16 + 2, 4 * 16 + 7, -3 * 16 + 3),
            BLOCK_AIR
        );
        assert_eq!(runtime.get_block(6 * 16 + 2, 0, -3 * 16 + 3), BLOCK_AIR);

        let body = runtime.build_chunk_packet(pos);
        let (id, payload) = mc_protocol::packets::split_packet(&body).unwrap();
        assert_eq!(id, play::clientbound::MAP_CHUNK);
        let decoded = play::MapChunk::decode(payload).unwrap();
        assert_eq!((decoded.x, decoded.z), (6, -3));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn touch_chunk_only_updates_genuinely_cached_chunks() {
        let dir = temp_dir("touch");
        let runtime = WorldRuntime::new(&dir, 4096).unwrap();
        let pos = ChunkPos { x: 3, z: -2 };
        assert!(!runtime.touch_chunk(pos, 5));
        assert_eq!(runtime.stats().entries, 0);
        runtime.insert_chunk(pos, chunk(64), 1, false).unwrap();
        assert!(runtime.touch_chunk(pos, 5));
        assert_eq!(runtime.stats().entries, 1);
        assert_eq!(runtime.cache().get(pos, 9).unwrap().last_access_tick, 9);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
