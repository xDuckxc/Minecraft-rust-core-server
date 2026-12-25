#![deny(unsafe_code)]
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]
//! HybridMC-RS world model.
//!
//! Milestone 2.1: [`PalettedContainer`] — bit-packed block-state storage for a
//! 16×16×16 chunk section (4096 entries) with:
//! * a [`SingleValue`](PalettedContainer) mode for uniform sections (≤ 16 bytes, no heap),
//! * indirect palettes at 4–8 bits per entry,
//! * direct 15-bit storage once a palette exceeds 256 distinct values.
//!
//! Packing is compact: entries are tightly packed across `u64` boundaries,
//! matching the modern Anvil section format (no per-entry padding).

pub mod anvil_chunk;
pub mod cache;
pub mod error;
pub mod hostile_mobs;
pub mod mob;
pub mod nbt_value;
pub mod palette;
pub mod redstone;
pub mod region;
pub mod terrain;

pub use anvil_chunk::{
    decode_chunk_sections, decode_level_spawn, encode_chunk_nbt, read_level_spawn, DecodedSection,
    OVERWORLD_MIN_SECTION_Y, OVERWORLD_SECTIONS,
};
pub use cache::{ChunkCache, ChunkCacheEntry, ChunkCacheStats, ChunkPos};
pub use error::{CacheError, ChunkFormatError, ContainerError};
pub use hostile_mobs::{HostileMobSpawner, HostileMobType};
pub use palette::{
    local_index, PalettedContainer, DIRECT_BITS, MAX_BLOCK_STATE_ID, MAX_INDIRECT_BITS,
    SECTION_VOLUME,
};
pub use redstone::{PhysicsEngine, RedstoneSimulator};
pub use region::{ChunkCompression, ChunkData, RegionFile, MAX_CHUNK_NBT_BYTES};
pub use terrain::{ChunkGenerator, NoiseGenerator, SeededRandom};
