//! Errors returned by world containers.

use thiserror::Error;

/// Failure modes of [`crate::PalettedContainer`] operations.
#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum ContainerError {
    #[error("block index {index} is out of range (section volume is 4096)")]
    IndexOutOfRange { index: usize },

    #[error("block state id {value} exceeds the direct-palette maximum of {max}")]
    ValueOutOfRange { value: u32, max: u32 },
}

/// Failure modes of the bounded chunk cache.
#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum CacheError {
    #[error("chunk cache capacity must be greater than zero")]
    ZeroCapacity,

    #[error("chunk payload of {size} bytes exceeds cache capacity {capacity} bytes")]
    EntryTooLarge { size: usize, capacity: usize },
}

/// Failure modes for Anvil chunk NBT conversion and `level.dat` parsing.
#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum ChunkFormatError {
    #[error("invalid chunk NBT: {0}")]
    Nbt(String),

    #[error("invalid chunk data: {0}")]
    Invalid(String),
}

/// Failure modes for Anvil region I/O.
#[derive(Debug, Error)]
pub enum RegionError {
    #[error("region I/O failed: {0}")]
    Io(#[from] std::io::Error),

    #[error("chunk coordinates ({x}, {z}) are outside region ({region_x}, {region_z})")]
    ChunkOutsideRegion {
        x: i32,
        z: i32,
        region_x: i32,
        region_z: i32,
    },

    #[error("invalid Anvil location entry for chunk ({x}, {z}): {detail}")]
    InvalidLocation { x: i32, z: i32, detail: String },

    #[error("chunk ({x}, {z}) uses unknown compression type {compression}")]
    UnknownCompression { x: i32, z: i32, compression: u8 },

    #[error("chunk ({x}, {z}) has invalid stored length {length}")]
    InvalidChunkLength { x: i32, z: i32, length: u32 },

    #[error("chunk ({x}, {z}) expands beyond the {limit}-byte safety limit")]
    ChunkTooLarge { x: i32, z: i32, limit: usize },

    #[error("chunk ({x}, {z}) decompression failed: {detail}")]
    Decompression { x: i32, z: i32, detail: String },

    #[error("blocking region task failed: {0}")]
    Join(#[from] tokio::task::JoinError),
}
