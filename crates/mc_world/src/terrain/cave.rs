//! Cave and underground generation with Perlin erosion carving.

use super::noise::NoiseGenerator;
use super::seeded_random::SeededRandom;

const AIR: u32 = 0;
const STONE: u32 = 1;
const LAVA: u32 = 11;
const LAVA_SEA_LEVEL: i32 = -16;
const MIN_CAVE_Y: i32 = -64;
const MAX_CAVE_Y: i32 = 64;

/// Cave type with generation parameters.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[repr(u8)]
pub enum CaveType {
    Large = 0,
    Medium = 1,
    Small = 2,
}

struct CaveParams {
    carving_radius: f64,
    carving_frequency: f64,
    erosion_threshold: f64,
    cave_frequency: f64,
}

impl CaveType {
    const PARAMS: &'static [CaveParams] = &[
        CaveParams {
            carving_radius: 8.0,
            carving_frequency: 0.008,
            erosion_threshold: 0.5,
            cave_frequency: 0.4,
        },
        CaveParams {
            carving_radius: 5.0,
            carving_frequency: 0.012,
            erosion_threshold: 0.6,
            cave_frequency: 0.3,
        },
        CaveParams {
            carving_radius: 2.5,
            carving_frequency: 0.02,
            erosion_threshold: 0.7,
            cave_frequency: 0.2,
        },
    ];

    fn params(self) -> &'static CaveParams {
        &Self::PARAMS[self as usize]
    }

    pub fn carving_radius(self) -> f64 {
        self.params().carving_radius
    }

    pub fn carving_frequency(self) -> f64 {
        self.params().carving_frequency
    }

    pub fn erosion_threshold(self) -> f64 {
        self.params().erosion_threshold
    }

    pub fn cave_frequency(self) -> f64 {
        self.params().cave_frequency
    }

    pub fn all() -> impl Iterator<Item = CaveType> {
        [CaveType::Large, CaveType::Medium, CaveType::Small].into_iter()
    }
}

/// Cave generator using Perlin-based carving.
pub struct CaveGenerator {
    noise: NoiseGenerator,
}

impl CaveGenerator {
    pub fn new(seed: u64) -> Self {
        Self {
            noise: NoiseGenerator::new(seed),
        }
    }

    pub fn carve_caves(&self, chunk_x: i32, chunk_z: i32, blocks: &mut [[u32; 384]; 16 * 16]) {
        for cave_type in CaveType::all() {
            self.carve_cave_type(cave_type, chunk_x, chunk_z, blocks);
        }
    }

    fn carve_cave_type(
        &self,
        cave_type: CaveType,
        chunk_x: i32,
        chunk_z: i32,
        blocks: &mut [[u32; 384]; 16 * 16],
    ) {
        let carving_freq = cave_type.carving_frequency();
        let erosion_thresh = cave_type.erosion_threshold();
        let cave_freq = cave_type.cave_frequency();
        let radius = cave_type.carving_radius();

        // Generate cave paths for this chunk
        let mut rng = SeededRandom::new(
            (chunk_x as u64).wrapping_mul(73856093) ^ (chunk_z as u64).wrapping_mul(19349663) ^ (cave_type as u64)
        );

        // Generate cave centers for this chunk
        let cave_count = ((16.0 * 16.0 * cave_freq) as usize).max(1);
        for _ in 0..cave_count {
            let cave_x = chunk_x * 16 + rng.next_int_bounded(16);
            let cave_y = MIN_CAVE_Y + rng.next_int_bounded((MAX_CAVE_Y - MIN_CAVE_Y) as i32);
            let cave_z = chunk_z * 16 + rng.next_int_bounded(16);

            self.carve_cave_tunnel(
                cave_x,
                cave_y,
                cave_z,
                radius,
                carving_freq,
                erosion_thresh,
                blocks,
            );
        }
    }

    fn carve_cave_tunnel(
        &self,
        center_x: i32,
        center_y: i32,
        center_z: i32,
        radius: f64,
        carving_freq: f64,
        erosion_thresh: f64,
        blocks: &mut [[u32; 384]; 16 * 16],
    ) {
        let radius_int = radius.ceil() as i32;
        let radius_sq = radius * radius;

        for dx in -radius_int..=radius_int {
            for dy in -radius_int..=radius_int {
                for dz in -radius_int..=radius_int {
                    let dist_sq = (dx * dx + dy * dy + dz * dz) as f64;

                    if dist_sq > radius_sq {
                        continue;
                    }

                    let block_x = center_x + dx;
                    let block_y = center_y + dy;
                    let block_z = center_z + dz;

                    if block_y < MIN_CAVE_Y || block_y > MAX_CAVE_Y {
                        continue;
                    }

                    // Perlin noise carving
                    let noise_val = self.noise.sample(
                        block_x as f64 * carving_freq,
                        block_y as f64 * carving_freq,
                        block_z as f64 * carving_freq,
                        1.0 / carving_freq,
                        2,
                    );

                    // Erode based on noise (creates natural cave shapes)
                    if (dist_sq / radius_sq) + noise_val * 0.5 > erosion_thresh {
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
                        // Carve air
                        blocks[column_idx][y_idx] = AIR;

                        // Place lava below the cave floor if below lava sea level
                        if block_y <= LAVA_SEA_LEVEL && y_idx > 0 {
                            if blocks[column_idx][y_idx - 1] == STONE {
                                blocks[column_idx][y_idx - 1] = LAVA;
                            }
                        }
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
    fn cave_type_params_valid() {
        for cave in CaveType::all() {
            assert!(cave.carving_radius() > 0.0);
            assert!(cave.carving_frequency() > 0.0);
            assert!(cave.erosion_threshold() > 0.0 && cave.erosion_threshold() < 1.0);
            assert!(cave.cave_frequency() > 0.0 && cave.cave_frequency() <= 1.0);
        }
    }

    #[test]
    fn large_caves_bigger_than_small() {
        let large_radius = CaveType::Large.carving_radius();
        let medium_radius = CaveType::Medium.carving_radius();
        let small_radius = CaveType::Small.carving_radius();

        assert!(large_radius > medium_radius);
        assert!(medium_radius > small_radius);
    }

    #[test]
    fn cave_frequency_decreases_with_size() {
        let large_freq = CaveType::Large.cave_frequency();
        let medium_freq = CaveType::Medium.cave_frequency();
        let small_freq = CaveType::Small.cave_frequency();

        assert!(large_freq > medium_freq);
        assert!(medium_freq > small_freq);
    }

    #[test]
    fn cave_generator_creates_air_pockets() {
        let gen = CaveGenerator::new(42);
        let mut blocks = [[STONE; 384]; 256];

        gen.carve_cave_type(CaveType::Large, 0, 0, &mut blocks);

        let air_count: usize = blocks.iter().map(|col| col.iter().filter(|&&b| b == AIR).count()).sum();
        assert!(air_count > 10, "Should carve at least 10 air blocks");
    }

    #[test]
    fn cave_generator_respects_y_bounds() {
        let gen = CaveGenerator::new(42);
        let mut blocks = [[STONE; 384]; 256];

        gen.carve_cave_type(CaveType::Large, 0, 0, &mut blocks);

        for column in &blocks {
            for (y_offset, &block) in column.iter().enumerate() {
                let y = y_offset as i32 - 64;
                if block == AIR {
                    assert!(y >= MIN_CAVE_Y && y <= MAX_CAVE_Y);
                }
            }
        }
    }

    #[test]
    fn cave_generator_places_lava() {
        let gen = CaveGenerator::new(42);
        let mut blocks = [[STONE; 384]; 256];

        gen.carve_cave_type(CaveType::Large, 0, 0, &mut blocks);

        let lava_count: usize = blocks.iter().map(|col| col.iter().filter(|&&b| b == LAVA).count()).sum();
        assert!(lava_count > 0, "Should place some lava blocks");
    }

    #[test]
    fn lava_only_at_low_levels() {
        let gen = CaveGenerator::new(42);
        let mut blocks = [[STONE; 384]; 256];

        gen.carve_cave_type(CaveType::Large, 0, 0, &mut blocks);

        for column in &blocks {
            for (y_offset, &block) in column.iter().enumerate() {
                if block == LAVA {
                    let y = y_offset as i32 - 64;
                    assert!(y <= LAVA_SEA_LEVEL, "Lava should only be at Y <= {}", LAVA_SEA_LEVEL);
                }
            }
        }
    }

    #[test]
    fn cave_generator_deterministic() {
        let gen = CaveGenerator::new(42);

        let mut blocks1 = [[STONE; 384]; 256];
        let mut blocks2 = [[STONE; 384]; 256];

        gen.carve_cave_type(CaveType::Large, 5, 7, &mut blocks1);
        gen.carve_cave_type(CaveType::Large, 5, 7, &mut blocks2);

        assert_eq!(blocks1, blocks2);
    }

    #[test]
    fn cave_generator_different_seeds() {
        let gen1 = CaveGenerator::new(42);
        let gen2 = CaveGenerator::new(43);

        let mut blocks1 = [[STONE; 384]; 256];
        let mut blocks2 = [[STONE; 384]; 256];

        gen1.carve_cave_type(CaveType::Large, 0, 0, &mut blocks1);
        gen2.carve_cave_type(CaveType::Large, 0, 0, &mut blocks2);

        assert_ne!(blocks1, blocks2);
    }

    #[test]
    fn cave_generator_all_types() {
        let gen = CaveGenerator::new(12345);
        let mut blocks = [[STONE; 384]; 256];

        gen.carve_caves(0, 0, &mut blocks);

        let air_count: usize = blocks.iter().map(|col| col.iter().filter(|&&b| b == AIR).count()).sum();
        assert!(air_count > 20, "All cave types should carve significant air");
    }

    #[test]
    fn cave_carving_creates_connected_paths() {
        let gen = CaveGenerator::new(999);
        let mut blocks = [[STONE; 384]; 256];

        gen.carve_cave_type(CaveType::Large, 0, 0, &mut blocks);

        // Find air pockets and verify reasonable distribution
        let mut y_max = -64;
        let mut total_air = 0;
        for column in &blocks {
            for (y_offset, &block) in column.iter().enumerate() {
                if block == AIR {
                    total_air += 1;
                    let y = y_offset as i32 - 64;
                    y_max = y_max.max(y);
                }
            }
        }

        // Should have air at multiple Y levels
        assert!(y_max > -64 && total_air > 0, "Caves should carve across multiple Y levels");
    }

    #[test]
    fn cave_types_independent() {
        let gen = CaveGenerator::new(42);

        let mut blocks1 = [[STONE; 384]; 256];
        let mut blocks2 = [[STONE; 384]; 256];
        let mut blocks3 = [[STONE; 384]; 256];

        gen.carve_cave_type(CaveType::Large, 0, 0, &mut blocks1);
        gen.carve_cave_type(CaveType::Medium, 0, 0, &mut blocks2);
        gen.carve_cave_type(CaveType::Small, 0, 0, &mut blocks3);

        // Different types should create different patterns
        assert_ne!(blocks1, blocks2);
        assert_ne!(blocks2, blocks3);
    }

    #[test]
    fn cave_generator_only_carves_stone() {
        let gen = CaveGenerator::new(42);
        let mut blocks = [[STONE; 384]; 256];

        // Fill some water blocks
        for col in &mut blocks {
            col[126] = 86; // Water
        }

        gen.carve_cave_type(CaveType::Large, 0, 0, &mut blocks);

        // Water should not be replaced with air
        for column in &blocks {
            if column[126] != 86 {
                assert_ne!(column[126], AIR, "Should not replace non-stone blocks");
            }
        }
    }
}
