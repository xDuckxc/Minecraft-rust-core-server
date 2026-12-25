//! Surface terrain generation (grass, stone, dirt).
//!
//! Generates the visible terrain surface with proper layering:
//! - Stone foundation (Y: -64 to surface-3)
//! - Dirt layer (Y: surface-3 to surface-1)
//! - Surface material (Y: surface) - grass/sand/snow per biome
//! - Water (Y: 62) - oceans and lakes

use super::biome::{Biome, BiomeType};
use super::noise::NoiseGenerator;

// Block state IDs from Minecraft 1.21.4
const STONE: u32 = 1;
const WATER: u32 = 86;
const SEA_LEVEL: i32 = 62;

/// Surface terrain generator.
///
/// Generates vertical terrain columns with proper layering based on:
/// - Biome type (determines surface material)
/// - Height noise (determines terrain height)
/// - Sea level (Y=62 for water)
pub struct SurfaceGenerator {
    noise: NoiseGenerator,
}

impl SurfaceGenerator {
    /// Create a new surface generator with the given seed.
    pub fn new(seed: u64) -> Self {
        Self {
            noise: NoiseGenerator::new(seed),
        }
    }

    /// Generate terrain height for a column at world coordinates.
    ///
    /// Uses Perlin noise to create natural-looking terrain variation.
    /// Height range: approximately 40-88 (can exceed in mountains)
    ///
    /// # Parameters
    /// - `x`, `z`: World coordinates
    ///
    /// # Returns
    /// Terrain surface height (Y coordinate)
    pub fn sample_height(&self, x: i32, z: i32) -> i32 {
        // Sample terrain noise at large scale
        // Frequency: 0.01 = ~100 block features
        let noise_value = self.noise.sample(
            x as f64 * 0.01,
            0.0,
            z as f64 * 0.01,
            1.0,
            4,
        );

        // Convert [-1, 1] to [40, 88]
        // This gives 24 blocks of variation (similar to vanilla)
        let height = 64.0 + (noise_value * 24.0);
        height as i32
    }

    /// Generate a column of blocks from bedrock to above terrain.
    ///
    /// Returns Vec of block state IDs for each Y level from -64 to 320.
    /// Only contains blocks up to max_y (doesn't fill entire build height).
    ///
    /// # Parameters
    /// - `surface_height`: Terrain height from `sample_height()`
    /// - `biome`: Biome properties (determines surface material)
    ///
    /// # Returns
    /// Vec of (y, block_state_id) tuples for all placed blocks
    pub fn generate_column(
        &self,
        surface_height: i32,
        biome: &Biome,
    ) -> Vec<(i32, u32)> {
        let mut blocks = Vec::new();

        // Bedrock layer (Y: -64 to -60, single block sometimes)
        // Vanilla has sporadic bedrock, we'll place one at bottom
        blocks.push((-64, 7)); // Bedrock (block ID 7)

        // Stone foundation (Y: -63 to surface-3)
        for y in (-63)..=(surface_height - 3).max(-63) {
            blocks.push((y, STONE));
        }

        // Dirt layer (Y: surface-3 to surface-1)
        for y in ((surface_height - 3).max(-63))..surface_height {
            blocks.push((y, biome.subsurface_block));
        }

        // Surface material (Y: surface)
        blocks.push((surface_height, biome.surface_block));

        // Water (Y: 63 and above if below sea level)
        if surface_height <= SEA_LEVEL {
            for y in (surface_height + 1)..=SEA_LEVEL {
                blocks.push((y, WATER));
            }
        }

        blocks
    }

    /// Generate all blocks for a chunk column (single X,Z position).
    ///
    /// This is the high-level API that combines:
    /// 1. Height sampling (noise)
    /// 2. Biome lookup
    /// 3. Block generation
    ///
    /// # Parameters
    /// - `x`, `z`: World coordinates
    /// - `biome`: Biome to use for surface material
    ///
    /// # Returns
    /// Vec of (y, block_id) for all placed blocks
    pub fn generate_terrain_column(&self, x: i32, z: i32, biome: &Biome) -> Vec<(i32, u32)> {
        let height = self.sample_height(x, z);
        self.generate_column(height, biome)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn surface_generator_samples_deterministic_height() {
        let gen1 = SurfaceGenerator::new(12345);
        let gen2 = SurfaceGenerator::new(12345);

        for x in 0..10 {
            for z in 0..10 {
                let h1 = gen1.sample_height(x, z);
                let h2 = gen2.sample_height(x, z);
                assert_eq!(h1, h2, "Height mismatch at ({}, {})", x, z);
            }
        }
    }

    #[test]
    fn surface_height_in_reasonable_range() {
        let gen = SurfaceGenerator::new(12345);

        for x in 0..100 {
            for z in 0..100 {
                let height = gen.sample_height(x, z);
                // Height should be in range 40-88
                assert!(
                    height >= 40 && height <= 88,
                    "Height {} out of range at ({}, {})",
                    height,
                    x,
                    z
                );
            }
        }
    }

    #[test]
    fn generate_column_places_stone() {
        let gen = SurfaceGenerator::new(12345);
        let biome = Biome::for_type(BiomeType::Plains);
        let blocks = gen.generate_column(70, &biome);

        // Should have many stone blocks
        let stone_count = blocks.iter().filter(|(_, id)| *id == STONE).count();
        assert!(stone_count > 100, "Expected >100 stone blocks, got {}", stone_count);
    }

    #[test]
    fn generate_column_places_surface_material() {
        let gen = SurfaceGenerator::new(12345);
        let biome = Biome::for_type(BiomeType::Plains);
        let blocks = gen.generate_column(70, &biome);

        // Should have surface block at exact height
        let has_surface = blocks.iter().any(|(y, id)| *y == 70 && *id == biome.surface_block);
        assert!(has_surface, "Should have surface material at Y=70");
    }

    #[test]
    fn generate_column_places_water_below_sea_level() {
        let gen = SurfaceGenerator::new(12345);
        let biome = Biome::for_type(BiomeType::Plains);

        // Test low height (below sea level)
        let blocks = gen.generate_column(50, &biome);

        // Should have water blocks
        let water_count = blocks.iter().filter(|(_, id)| *id == WATER).count();
        assert!(water_count > 0, "Should have water blocks below sea level");

        // Water should go from surface to sea level
        let max_water_y = blocks
            .iter()
            .filter(|(_, id)| *id == WATER)
            .map(|(y, _)| *y)
            .max()
            .unwrap_or(0);
        assert_eq!(max_water_y, SEA_LEVEL, "Water should reach sea level");
    }

    #[test]
    fn generate_column_no_water_above_sea_level() {
        let gen = SurfaceGenerator::new(12345);
        let biome = Biome::for_type(BiomeType::Plains);

        // Test high height (above sea level)
        let blocks = gen.generate_column(80, &biome);

        // Should have no water blocks
        let water_count = blocks.iter().filter(|(_, id)| *id == WATER).count();
        assert_eq!(water_count, 0, "Should have no water above sea level");
    }

    #[test]
    fn generate_terrain_column_combines_noise_and_biome() {
        let gen = SurfaceGenerator::new(12345);
        let biome = Biome::for_type(BiomeType::Desert);

        let blocks = gen.generate_terrain_column(0, 0, &biome);

        // Should have surface material
        let has_surface = blocks.iter().any(|(_, id)| *id == biome.surface_block);
        assert!(has_surface, "Should have desert surface material");

        // Should have stone foundation
        let has_stone = blocks.iter().any(|(_, id)| *id == STONE);
        assert!(has_stone, "Should have stone foundation");
    }

    #[test]
    fn different_biomes_have_different_surface_materials() {
        let gen = SurfaceGenerator::new(12345);
        let plains = Biome::for_type(BiomeType::Plains);
        let desert = Biome::for_type(BiomeType::Desert);

        // Sample same location with different biomes
        let plains_blocks = gen.generate_terrain_column(100, 100, &plains);
        let desert_blocks = gen.generate_terrain_column(100, 100, &desert);

        // Extract surface materials
        let plains_surface = plains_blocks
            .iter()
            .find(|(_y, id)| *id == plains.surface_block)
            .map(|(y, _)| *y);
        let desert_surface = desert_blocks
            .iter()
            .find(|(_y, id)| *id == desert.surface_block)
            .map(|(y, _)| *y);

        // Both should have surface material
        assert!(plains_surface.is_some(), "Plains should have surface");
        assert!(desert_surface.is_some(), "Desert should have surface");

        // Different materials
        assert_ne!(
            plains.surface_block, desert.surface_block,
            "Different biomes should have different surface materials"
        );
    }

    #[test]
    fn height_variation_creates_terrain_features() {
        let gen = SurfaceGenerator::new(12345);

        // Sample a grid of heights
        let mut heights = Vec::new();
        for x in 0..50 {
            for z in 0..50 {
                heights.push(gen.sample_height(x * 10, z * 10));
            }
        }

        // Check variance
        let min_height = heights.iter().min().copied().unwrap_or(0);
        let max_height = heights.iter().max().copied().unwrap_or(0);
        let height_range = max_height - min_height;

        // Should have good variation (at least 20 blocks)
        assert!(
            height_range >= 20,
            "Height variation too low: {} blocks",
            height_range
        );
    }
}
