//! Ore and mineral generation using data-driven vein placement.

use super::noise::NoiseGenerator;
use super::seeded_random::SeededRandom;

const STONE: u32 = 1;
const EROSION_THRESHOLD: f64 = 0.3;
const EROSION_NOISE_SCALE: f64 = 0.5;

/// Ore type with vanilla Minecraft 1.21.4 parameters.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[repr(u8)]
pub enum OreType {
    Coal = 0,
    Iron = 1,
    Gold = 2,
    Diamond = 3,
    Lapis = 4,
    Redstone = 5,
    Copper = 6,
    Emerald = 7,
}

struct OreParams {
    block_id: u32,
    y_min: i32,
    y_max: i32,
    vein_size: usize,
    veins_per_chunk: usize,
    erosion_freq: f64,
}

impl OreType {
    const PARAMS: &'static [OreParams] = &[
        OreParams { block_id: 16, y_min: 0, y_max: 320, vein_size: 17, veins_per_chunk: 20, erosion_freq: 0.015 },
        OreParams { block_id: 15, y_min: -64, y_max: 72, vein_size: 9, veins_per_chunk: 16, erosion_freq: 0.015 },
        OreParams { block_id: 14, y_min: -64, y_max: 32, vein_size: 9, veins_per_chunk: 2, erosion_freq: 0.02 },
        OreParams { block_id: 56, y_min: -64, y_max: 16, vein_size: 8, veins_per_chunk: 1, erosion_freq: 0.02 },
        OreParams { block_id: 21, y_min: -64, y_max: 32, vein_size: 7, veins_per_chunk: 1, erosion_freq: 0.025 },
        OreParams { block_id: 73, y_min: -64, y_max: 16, vein_size: 8, veins_per_chunk: 8, erosion_freq: 0.02 },
        OreParams { block_id: 9015, y_min: -16, y_max: 112, vein_size: 10, veins_per_chunk: 16, erosion_freq: 0.015 },
        OreParams { block_id: 129, y_min: -64, y_max: 32, vein_size: 5, veins_per_chunk: 1, erosion_freq: 0.03 },
    ];

    fn params(self) -> &'static OreParams {
        &Self::PARAMS[self as usize]
    }

    pub fn block_id(self) -> u32 {
        self.params().block_id
    }

    pub fn y_range(self) -> (i32, i32) {
        (self.params().y_min, self.params().y_max)
    }

    pub fn vein_size(self) -> usize {
        self.params().vein_size
    }

    pub fn veins_per_chunk(self) -> usize {
        self.params().veins_per_chunk
    }

    pub fn erosion_frequency(self) -> f64 {
        self.params().erosion_freq
    }

    pub fn all() -> impl Iterator<Item = OreType> {
        [
            OreType::Coal,
            OreType::Iron,
            OreType::Gold,
            OreType::Diamond,
            OreType::Lapis,
            OreType::Redstone,
            OreType::Copper,
            OreType::Emerald,
        ]
        .into_iter()
    }
}

/// Ore generator using vein-based blob placement.
pub struct OreGenerator {
    noise: NoiseGenerator,
}

impl OreGenerator {
    pub fn new(seed: u64) -> Self {
        Self {
            noise: NoiseGenerator::new(seed),
        }
    }

    pub fn place_ores(&self, chunk_x: i32, chunk_z: i32, blocks: &mut [[u32; 384]; 16 * 16]) {
        for ore_type in OreType::all() {
            self.place_ore_type(ore_type, chunk_x, chunk_z, blocks);
        }
    }

    fn place_ore_type(
        &self,
        ore_type: OreType,
        chunk_x: i32,
        chunk_z: i32,
        blocks: &mut [[u32; 384]; 16 * 16],
    ) {
        let (y_min, y_max) = ore_type.y_range();
        let vein_count = ore_type.veins_per_chunk();
        let vein_size = ore_type.vein_size();
        let erosion_freq = ore_type.erosion_frequency();

        let mut rng = SeededRandom::new(
            (chunk_x as u64).wrapping_mul(73856093) ^ (chunk_z as u64).wrapping_mul(19349663) ^ (ore_type as u64)
        );

        for _ in 0..vein_count {
            let vein_x = chunk_x * 16 + rng.next_int_bounded(16);
            let vein_y = y_min + rng.next_int_bounded((y_max - y_min + 1) as i32);
            let vein_z = chunk_z * 16 + rng.next_int_bounded(16);

            self.place_vein(ore_type, vein_x, vein_y, vein_z, vein_size, erosion_freq, blocks);
        }
    }

    fn place_vein(
        &self,
        ore_type: OreType,
        center_x: i32,
        center_y: i32,
        center_z: i32,
        max_size: usize,
        erosion_freq: f64,
        blocks: &mut [[u32; 384]; 16 * 16],
    ) {
        let radius = (max_size as f64).sqrt() as i32 + 2;
        let radius_sq = (radius * radius) as f64;
        let ore_id = ore_type.block_id();
        let scale = 1.0 / erosion_freq;

        for dx in -radius..=radius {
            for dy in -radius..=radius {
                for dz in -radius..=radius {
                    let dist_sq = (dx * dx + dy * dy + dz * dz) as f64;

                    if dist_sq > radius_sq {
                        continue;
                    }

                    let block_x = center_x + dx;
                    let block_y = center_y + dy;
                    let block_z = center_z + dz;

                    if block_y < -64 || block_y > 320 {
                        continue;
                    }

                    let noise_val = self.noise.sample(
                        block_x as f64 * erosion_freq,
                        block_y as f64 * erosion_freq,
                        block_z as f64 * erosion_freq,
                        scale,
                        2,
                    );

                    if (dist_sq / radius_sq) + noise_val * EROSION_NOISE_SCALE > EROSION_THRESHOLD {
                        continue;
                    }

                    let chunk_x = block_x.div_euclid(16);
                    let chunk_z = block_z.div_euclid(16);

                    if chunk_x != (center_x / 16) || chunk_z != (center_z / 16) {
                        continue;
                    }

                    let local_x = block_x.rem_euclid(16) as usize;
                    let local_z = block_z.rem_euclid(16) as usize;
                    let column_idx = local_z * 16 + local_x;
                    let y_idx = (block_y + 64) as usize;

                    if y_idx < 384 && column_idx < 256 && blocks[column_idx][y_idx] == STONE {
                        blocks[column_idx][y_idx] = ore_id;
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ore_type_block_ids_valid() {
        for ore in OreType::all() {
            assert!(ore.block_id() > 0);
        }
    }

    #[test]
    fn ore_type_y_ranges_valid() {
        for ore in OreType::all() {
            let (min, max) = ore.y_range();
            assert!(min <= max && min >= -64 && max <= 320);
        }
    }

    #[test]
    fn ore_type_vein_sizes_reasonable() {
        for ore in OreType::all() {
            let size = ore.vein_size();
            assert!(size >= 1 && size <= 32);
        }
    }

    #[test]
    fn ore_generator_creates_coal() {
        let gen = OreGenerator::new(42);
        let mut blocks = [[STONE; 384]; 256];

        gen.place_ore_type(OreType::Coal, 0, 0, &mut blocks);

        let found_coal = blocks.iter().any(|col| col.iter().any(|&b| b == 16));
        assert!(found_coal);
    }

    #[test]
    fn ore_generator_respects_y_range() {
        let gen = OreGenerator::new(42);
        let mut blocks = [[STONE; 384]; 256];

        gen.place_ore_type(OreType::Diamond, 0, 0, &mut blocks);

        let (y_min, y_max) = OreType::Diamond.y_range();

        for column in &blocks {
            for (y_offset, &block) in column.iter().enumerate() {
                if block == 56 {
                    let y = y_offset as i32 - 64;
                    assert!(y >= y_min && y <= y_max);
                }
            }
        }
    }

    #[test]
    fn ore_generator_only_replaces_stone() {
        let gen = OreGenerator::new(42);
        let mut blocks = [[STONE; 384]; 256];

        for col in &mut blocks {
            col[126] = 86;
        }

        gen.place_ore_type(OreType::Coal, 0, 0, &mut blocks);

        for column in &blocks {
            if column[126] != 86 {
                assert_ne!(column[126], 16);
            }
        }
    }

    #[test]
    fn ore_generator_different_seeds_different_patterns() {
        let gen1 = OreGenerator::new(42);
        let gen2 = OreGenerator::new(43);

        let mut blocks1 = [[STONE; 384]; 256];
        let mut blocks2 = [[STONE; 384]; 256];

        gen1.place_ore_type(OreType::Coal, 0, 0, &mut blocks1);
        gen2.place_ore_type(OreType::Coal, 0, 0, &mut blocks2);

        assert_ne!(blocks1, blocks2);
    }

    #[test]
    fn ore_generator_deterministic() {
        let gen = OreGenerator::new(42);

        let mut blocks1 = [[STONE; 384]; 256];
        let mut blocks2 = [[STONE; 384]; 256];

        gen.place_ore_type(OreType::Coal, 5, 7, &mut blocks1);
        gen.place_ore_type(OreType::Coal, 5, 7, &mut blocks2);

        assert_eq!(blocks1, blocks2);
    }

    #[test]
    fn ore_generator_place_ores_all_types() {
        let gen = OreGenerator::new(12345);
        let mut blocks = [[STONE; 384]; 256];

        gen.place_ores(0, 0, &mut blocks);

        let mut ore_types_found = 0usize;
        for ore in OreType::all() {
            if blocks.iter().any(|col| col.iter().any(|&b| b == ore.block_id())) {
                ore_types_found += 1;
            }
        }

        assert!(ore_types_found >= 2);
    }

    #[test]
    fn ore_generator_veins_form_blobs() {
        let gen = OreGenerator::new(999);
        let mut blocks = [[STONE; 384]; 256];

        gen.place_ore_type(OreType::Coal, 0, 0, &mut blocks);

        let coal_count: usize = blocks.iter().map(|col| col.iter().filter(|&&b| b == 16).count()).sum();
        assert!(coal_count >= 5);
    }

    #[test]
    fn ore_type_erosion_params_reasonable() {
        for ore in OreType::all() {
            let freq = ore.erosion_frequency();
            assert!(freq > 0.0 && freq < 0.1);
        }
    }
}
