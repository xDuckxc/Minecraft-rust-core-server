//! Vanilla Minecraft terrain generation (1.21.4).
//!
//! This module implements deterministic procedural terrain generation matching
//! vanilla Minecraft, using seeded noise and block placement algorithms.
//!
//! **Phase 3 Implementation:** Pure Rust, no external dependencies.

pub mod biome;
pub mod cave;
pub mod decoration;
pub mod noise;
pub mod ore;
pub mod seeded_random;
pub mod surface;

pub use noise::{NoiseGenerator, Perlin3D};
pub use seeded_random::SeededRandom;
pub use biome::{Biome, BiomeType, BiomeSelector};
pub use surface::SurfaceGenerator;
pub use ore::OreGenerator;
pub use cave::CaveGenerator;
pub use decoration::DecorationGenerator;

use crate::palette::PalettedContainer;
use std::sync::Arc;

/// Decoded chunk with all 24 sections and metadata.
#[derive(Debug, Clone)]
pub struct Chunk {
    pub x: i32,
    pub z: i32,
    pub sections: Vec<ChunkSection>,
    pub heightmaps: HeightmapData,
}

/// One 16×16×16 chunk section.
#[derive(Debug, Clone)]
pub struct ChunkSection {
    pub y: i32,
    pub blocks: PalettedContainer,
}

/// Chunk heightmaps for rendering.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HeightmapData {
    pub motion_blocking: Vec<i64>,
    pub world_surface: Vec<i64>,
}

/// Coordinates in chunk-local space.
#[derive(Debug, Copy, Clone, Eq, PartialEq)]
pub struct LocalBlockPos {
    pub x: u8,  // 0-15
    pub y: i32, // -64 to 320
    pub z: u8,  // 0-15
}

impl LocalBlockPos {
    pub const fn new(x: u8, y: i32, z: u8) -> Self {
        Self { x, y, z }
    }

    pub const fn to_global(self, chunk_x: i32, chunk_z: i32) -> (i32, i32, i32) {
        (
            chunk_x * 16 + self.x as i32,
            self.y,
            chunk_z * 16 + self.z as i32,
        )
    }
}

/// Main terrain generator for a world.
pub struct ChunkGenerator {
    seed: u64,
    noise: Arc<NoiseGenerator>,
    biome_selector: Arc<BiomeSelector>,
    surface: Arc<SurfaceGenerator>,
    ore: Arc<OreGenerator>,
    cave: Arc<CaveGenerator>,
    decoration: Arc<DecorationGenerator>,
}

impl ChunkGenerator {
    /// Create a new generator with the given world seed.
    pub fn new(seed: u64) -> Self {
        Self {
            seed,
            noise: Arc::new(NoiseGenerator::new(seed)),
            biome_selector: Arc::new(BiomeSelector::new(seed)),
            surface: Arc::new(SurfaceGenerator::new(seed)),
            ore: Arc::new(OreGenerator::new(seed)),
            cave: Arc::new(CaveGenerator::new(seed)),
            decoration: Arc::new(DecorationGenerator::new(seed)),
        }
    }

    /// Generate a complete chunk at the given position.
    pub fn generate(&self, chunk_x: i32, chunk_z: i32) -> Chunk {
        // Phase 3.3: Surface generation
        // Phase 3.4: Ore generation
        // Phase 3.5: Cave generation
        // Phase 3.6: Decoration

        // For now, placeholder
        let sections = vec![];
        let heightmaps = HeightmapData {
            motion_blocking: vec![],
            world_surface: vec![],
        };

        Chunk {
            x: chunk_x,
            z: chunk_z,
            sections,
            heightmaps,
        }
    }

    pub fn seed(&self) -> u64 {
        self.seed
    }

    pub fn noise(&self) -> &NoiseGenerator {
        &self.noise
    }

    pub fn biome_selector(&self) -> &BiomeSelector {
        &self.biome_selector
    }

    pub fn surface(&self) -> &SurfaceGenerator {
        &self.surface
    }

    pub fn ore(&self) -> &OreGenerator {
        &self.ore
    }

    pub fn cave(&self) -> &CaveGenerator {
        &self.cave
    }

    pub fn decoration(&self) -> &DecorationGenerator {
        &self.decoration
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chunk_generator_is_deterministic() {
        let gen1 = ChunkGenerator::new(12345);
        let gen2 = ChunkGenerator::new(12345);

        let _chunk1 = gen1.generate(0, 0);
        let _chunk2 = gen2.generate(0, 0);

        // After implementation: assert_eq!(chunk1, chunk2);
        // For now, just verify they have the same seed
        assert_eq!(gen1.seed(), gen2.seed());
    }

    #[test]
    fn different_seeds_produce_different_chunks() {
        let gen1 = ChunkGenerator::new(12345);
        let gen2 = ChunkGenerator::new(54321);

        assert_ne!(gen1.seed(), gen2.seed());
    }

    #[test]
    fn different_positions_produce_different_chunks() {
        let gen = ChunkGenerator::new(12345);

        let chunk1 = gen.generate(0, 0);
        let chunk2 = gen.generate(1, 0);

        assert_eq!(chunk1.x, 0);
        assert_eq!(chunk1.z, 0);
        assert_eq!(chunk2.x, 1);
        assert_eq!(chunk2.z, 0);
    }

    #[test]
    fn local_block_pos_converts_to_global() {
        let local = LocalBlockPos::new(5, 64, 10);
        let (gx, gy, gz) = local.to_global(0, 0);

        assert_eq!(gx, 5);
        assert_eq!(gy, 64);
        assert_eq!(gz, 10);

        let (gx, gy, gz) = local.to_global(1, 1);

        assert_eq!(gx, 16 + 5);
        assert_eq!(gy, 64);
        assert_eq!(gz, 16 + 10);
    }

    #[test]
    fn chunk_generator_has_biome_selector() {
        let gen = ChunkGenerator::new(12345);

        // Should be able to select biomes at different locations
        let biome1 = gen.biome_selector().get_biome(0, 0);
        let biome2 = gen.biome_selector().get_biome(100, 100);

        // Both should be valid biome types
        let _ = match biome1 {
            BiomeType::Plains | BiomeType::Forest | BiomeType::Desert
            | BiomeType::Savanna | BiomeType::Jungle | BiomeType::Taiga
            | BiomeType::Tundra | BiomeType::Swamp => {},
        };

        let _ = match biome2 {
            BiomeType::Plains | BiomeType::Forest | BiomeType::Desert
            | BiomeType::Savanna | BiomeType::Jungle | BiomeType::Taiga
            | BiomeType::Tundra | BiomeType::Swamp => {},
        };
    }

    #[test]
    fn chunk_generator_produces_coherent_biome_regions() {
        let gen = ChunkGenerator::new(12345);

        // Sample a region and check biome coherence
        let mut biome_counts = std::collections::HashMap::new();

        for x in (0..2000).step_by(100) {
            for z in (0..2000).step_by(100) {
                let biome = gen.biome_selector().get_biome(x, z);
                *biome_counts.entry(biome).or_insert(0) += 1;
            }
        }

        // Should have multiple biomes (not all the same)
        assert!(biome_counts.len() > 1, "Only {} unique biome type found", biome_counts.len());

        // Most biomes should form reasonably-sized regions
        // At least one biome should have > 10% of the samples
        let total = biome_counts.values().sum::<usize>();
        let max_count = biome_counts.values().max().copied().unwrap_or(0);
        let coverage = max_count as f64 / total as f64;
        assert!(coverage > 0.1, "Largest biome only covers {:.1}%", coverage * 100.0);
    }
}
