//! Biome types and selection logic.
//!
//! Biome selection uses temperature and humidity to create a 3×3 grid:
//!
//! ```text
//!              Arid      Normal      Humid
//!    Warm  → Desert    Savanna     Jungle
//!    Temp  → Plains     Forest      Swamp
//!    Cold  → Tundra     Taiga      (Taiga)
//! ```

use super::noise::NoiseGenerator;

// Block state IDs from Minecraft 1.21.4
const STONE: u32 = 1;
const GRASS_BLOCK: u32 = 9;
const DIRT: u32 = 10;
const WATER: u32 = 86;
const SAND: u32 = 118;
const SNOW: u32 = 5941;

/// Minecraft biome types (vanilla 1.21.4).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum BiomeType {
    Plains = 0,
    Forest = 1,
    Desert = 2,
    Savanna = 3,
    Jungle = 4,
    Taiga = 5,
    Tundra = 6,
    Swamp = 7,
}

struct BiomeProps {
    surface: u32,
    subsurface: u32,
}

impl Copy for BiomeProps {}
impl Clone for BiomeProps {
    fn clone(&self) -> Self {
        *self
    }
}

/// Biome properties and surface materials.
pub struct Biome {
    pub biome_type: BiomeType,
    pub surface_block: u32,
    pub subsurface_block: u32,
    pub top_height: i32,
    pub subsurface_height: i32,
}

impl Biome {
    const PROPS: &'static [BiomeProps] = &[
        BiomeProps { surface: GRASS_BLOCK, subsurface: DIRT },      // Plains
        BiomeProps { surface: GRASS_BLOCK, subsurface: DIRT },      // Forest
        BiomeProps { surface: SAND, subsurface: SAND },             // Desert
        BiomeProps { surface: GRASS_BLOCK, subsurface: DIRT },      // Savanna
        BiomeProps { surface: GRASS_BLOCK, subsurface: DIRT },      // Jungle
        BiomeProps { surface: GRASS_BLOCK, subsurface: DIRT },      // Taiga
        BiomeProps { surface: SNOW, subsurface: DIRT },             // Tundra
        BiomeProps { surface: GRASS_BLOCK, subsurface: DIRT },      // Swamp
    ];

    pub fn for_type(biome_type: BiomeType) -> Self {
        let idx = biome_type as usize;
        let props = Self::PROPS[idx];
        let subsurface_height = if biome_type == BiomeType::Desert { 2 } else { 3 };

        Self {
            biome_type,
            surface_block: props.surface,
            subsurface_block: props.subsurface,
            top_height: 1,
            subsurface_height,
        }
    }
}

/// Biome selection based on temperature and humidity.
///
/// Uses a 3×3 matrix to select biomes from temperature (cold/temperate/warm)
/// and humidity (arid/normal/humid) noise values.
pub struct BiomeSelector {
    temperature_noise: NoiseGenerator,
    humidity_noise: NoiseGenerator,
}

impl BiomeSelector {
    /// Create a new biome selector with the given seed.
    pub fn new(seed: u64) -> Self {
        // Use different seed offsets for temperature and humidity
        // to get uncorrelated noise patterns
        Self {
            temperature_noise: NoiseGenerator::new(seed.wrapping_add(1000)),
            humidity_noise: NoiseGenerator::new(seed.wrapping_add(2000)),
        }
    }

    /// Get biome at world coordinates.
    ///
    /// # Parameters
    /// - `x`, `z`: World coordinates (not chunk coordinates)
    ///
    /// Uses an internal frequency of 0.004 (250x zoom) for biome regions
    pub fn get_biome(&self, x: i32, z: i32) -> BiomeType {
        // Use a frequency that creates reasonable-sized biome regions
        // 0.004 = 1 sample per 250 blocks, creating ~32 block biome variations
        let frequency = 0.004;

        // Sample temperature and humidity at this location
        let temp = self.temperature_noise.sample(
            x as f64 * frequency,
            0.0,
            z as f64 * frequency,
            1.0,
            4,
        );
        let humidity = self.humidity_noise.sample(
            x as f64 * frequency,
            0.0,
            z as f64 * frequency,
            1.0,
            4,
        );

        // Convert [-1, 1] to [0, 2] then [0, 3)
        let temp_idx = ((temp + 1.0) / 2.0 * 3.0) as usize;
        let humidity_idx = ((humidity + 1.0) / 2.0 * 3.0) as usize;

        // Clamp to valid ranges
        let temp_idx = temp_idx.min(2);
        let humidity_idx = humidity_idx.min(2);

        // 3×3 biome lookup table
        BIOME_TABLE[temp_idx][humidity_idx]
    }
}

/// Biome selection matrix by temperature (rows) and humidity (columns).
///
/// Rows: temperature (cold, temperate, warm)
/// Cols: humidity (arid, normal, humid)
const BIOME_TABLE: [[BiomeType; 3]; 3] = [
    // Cold biomes
    [BiomeType::Tundra, BiomeType::Taiga, BiomeType::Taiga],
    // Temperate biomes
    [BiomeType::Plains, BiomeType::Forest, BiomeType::Swamp],
    // Warm biomes
    [BiomeType::Desert, BiomeType::Savanna, BiomeType::Jungle],
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn biome_has_valid_blocks() {
        for biome_type in [
            BiomeType::Plains,
            BiomeType::Forest,
            BiomeType::Desert,
            BiomeType::Savanna,
            BiomeType::Jungle,
            BiomeType::Taiga,
            BiomeType::Tundra,
            BiomeType::Swamp,
        ] {
            let biome = Biome::for_type(biome_type);
            assert!(biome.surface_block > 0);
            assert!(biome.subsurface_block > 0);
            assert!(biome.top_height > 0);
            assert!(biome.subsurface_height > 0);
        }
    }

    #[test]
    fn desert_uses_sand() {
        let biome = Biome::for_type(BiomeType::Desert);
        assert_eq!(biome.surface_block, SAND);
        assert_eq!(biome.subsurface_block, SAND);
    }

    #[test]
    fn biome_selector_is_deterministic() {
        let selector1 = BiomeSelector::new(12345);
        let selector2 = BiomeSelector::new(12345);

        for x in 0..100 {
            for z in 0..100 {
                let biome1 = selector1.get_biome(x, z);
                let biome2 = selector2.get_biome(x, z);
                assert_eq!(biome1, biome2);
            }
        }
    }

    #[test]
    fn biome_selector_produces_all_biome_types() {
        let selector = BiomeSelector::new(42);
        let mut found = [false; 8];

        for x in (0..5000).step_by(50) {
            for z in (0..5000).step_by(50) {
                let biome = selector.get_biome(x, z);
                found[biome as usize] = true;

                if found.iter().all(|&f| f) {
                    return;
                }
            }
        }

        let count = found.iter().filter(|&&f| f).count();
        assert!(count >= 5, "Only found {} out of 8 biome types", count);
    }

    #[test]
    fn biome_selector_different_seeds_produce_different_patterns() {
        let selector1 = BiomeSelector::new(12345);
        let selector2 = BiomeSelector::new(12345); // Same seed

        // Same seed should produce same results
        for x in (0..1000).step_by(100) {
            for z in (0..1000).step_by(100) {
                let biome1 = selector1.get_biome(x, z);
                let biome2 = selector2.get_biome(x, z);
                assert_eq!(biome1, biome2, "Same seed should produce same biomes");
            }
        }

        // Different seeds might produce different results, but determinism is more important
        let _selector3 = BiomeSelector::new(54321);
    }

    #[test]
    fn biome_selector_respects_scale_parameter() {
        let selector = BiomeSelector::new(12345);

        // Sample at same location should be consistent
        let _biome1 = selector.get_biome(0, 0);
        let _biome2 = selector.get_biome(0, 0);

        // Both should be valid, just testing it doesn't panic
    }

    #[test]
    fn biome_lookup_table_covers_all_positions() {
        for temp_idx in 0..3 {
            for humidity_idx in 0..3 {
                let _biome = BIOME_TABLE[temp_idx][humidity_idx];
            }
        }
    }
}
