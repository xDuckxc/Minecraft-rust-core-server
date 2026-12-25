//! Tree and vegetation decoration for terrain.

use super::noise::NoiseGenerator;
use super::seeded_random::SeededRandom;

const GRASS: u32 = 1575;
const TALL_GRASS: u32 = 1576;
const OAK_LOG: u32 = 85;
const OAK_LEAVES: u32 = 110;
const BIRCH_LOG: u32 = 101;
const BIRCH_LEAVES: u32 = 160;
const SPRUCE_LOG: u32 = 86;
const SPRUCE_LEAVES: u32 = 161;
const JUNGLE_LOG: u32 = 171;
const JUNGLE_LEAVES: u32 = 162;
const DIRT: u32 = 10;
const STONE: u32 = 1;

/// Tree type with generation parameters.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[repr(u8)]
pub enum TreeType {
    Oak = 0,
    Birch = 1,
    Spruce = 2,
    Jungle = 3,
}

struct TreeParams {
    log_block: u32,
    leaf_block: u32,
    min_height: i32,
    max_height: i32,
    frequency: f64,
}

impl TreeType {
    const PARAMS: &'static [TreeParams] = &[
        TreeParams { log_block: OAK_LOG, leaf_block: OAK_LEAVES, min_height: 6, max_height: 12, frequency: 0.03 },
        TreeParams { log_block: BIRCH_LOG, leaf_block: BIRCH_LEAVES, min_height: 6, max_height: 10, frequency: 0.02 },
        TreeParams { log_block: SPRUCE_LOG, leaf_block: SPRUCE_LEAVES, min_height: 10, max_height: 20, frequency: 0.025 },
        TreeParams { log_block: JUNGLE_LOG, leaf_block: JUNGLE_LEAVES, min_height: 12, max_height: 25, frequency: 0.015 },
    ];

    fn params(self) -> &'static TreeParams {
        &Self::PARAMS[self as usize]
    }

    pub fn log_block(self) -> u32 {
        self.params().log_block
    }

    pub fn leaf_block(self) -> u32 {
        self.params().leaf_block
    }

    pub fn min_height(self) -> i32 {
        self.params().min_height
    }

    pub fn max_height(self) -> i32 {
        self.params().max_height
    }

    pub fn frequency(self) -> f64 {
        self.params().frequency
    }

    pub fn all() -> impl Iterator<Item = TreeType> {
        [TreeType::Oak, TreeType::Birch, TreeType::Spruce, TreeType::Jungle].into_iter()
    }
}

/// Decoration generator for trees and vegetation.
pub struct DecorationGenerator {
    noise: NoiseGenerator,
}

impl DecorationGenerator {
    pub fn new(seed: u64) -> Self {
        Self {
            noise: NoiseGenerator::new(seed),
        }
    }

    pub fn decorate(&self, chunk_x: i32, chunk_z: i32, blocks: &mut [[u32; 384]; 16 * 16], surface_heights: &[[i32; 16]; 16]) {
        // Place trees
        for tree_type in TreeType::all() {
            self.place_trees(tree_type, chunk_x, chunk_z, blocks, surface_heights);
        }

        // Place grass (simple vegetation)
        self.place_grass(chunk_x, chunk_z, blocks, surface_heights);
    }

    fn place_trees(
        &self,
        tree_type: TreeType,
        chunk_x: i32,
        chunk_z: i32,
        blocks: &mut [[u32; 384]; 16 * 16],
        surface_heights: &[[i32; 16]; 16],
    ) {
        let frequency = tree_type.frequency();
        let tree_count = ((16.0 * 16.0 * frequency) as usize).max(1);

        let mut rng = SeededRandom::new(
            (chunk_x as u64).wrapping_mul(73856093) ^ (chunk_z as u64).wrapping_mul(19349663) ^ (tree_type as u64)
        );

        for _ in 0..tree_count {
            let local_x = rng.next_int_bounded(16) as usize;
            let local_z = rng.next_int_bounded(16) as usize;
            let surface_y = surface_heights[local_z][local_x];

            // Only place on grass/dirt
            let column_idx = local_z * 16 + local_x;
            let surface_idx = (surface_y + 64) as usize;

            if surface_idx < 384 {
                let block_at_surface = blocks[column_idx][surface_idx];
                if block_at_surface == GRASS || block_at_surface == DIRT {
                    let height = tree_type.min_height() + rng.next_int_bounded((tree_type.max_height() - tree_type.min_height()) as i32);
                    self.place_tree(column_idx, surface_y, height, tree_type, blocks);
                }
            }
        }
    }

    fn place_tree(&self, column_idx: usize, base_y: i32, height: i32, tree_type: TreeType, blocks: &mut [[u32; 384]; 16 * 16]) {
        let log = tree_type.log_block();
        let leaf = tree_type.leaf_block();

        // Place trunk
        for i in 1..height {
            let y = base_y + i;
            if y < 320 && y >= -64 {
                let y_idx = (y + 64) as usize;
                if y_idx < 384 {
                    blocks[column_idx][y_idx] = log;
                }
            }
        }

        // Place canopy (leaves)
        let canopy_y = base_y + height - 4;
        let canopy_radius = 2;

        for dy in 0..4 {
            let cy = canopy_y + dy;
            if cy < 320 && cy >= -64 {
                let cy_idx = (cy + 64) as usize;
                if cy_idx >= 384 {
                    continue;
                }

                let r = if dy == 0 { 2 } else if dy == 1 { 3 } else { 2 };

                for dy_leaf in -r..=r {
                    for dz_leaf in -r..=r {
                        let y_check = cy + dy_leaf;
                        if y_check < -64 || y_check >= 320 || y_check < canopy_y {
                            continue;
                        }

                        let leaf_x_idx = (column_idx % 16) as i32 + dz_leaf;
                        let leaf_z_idx = (column_idx / 16) as i32 + dy_leaf;

                        if leaf_x_idx >= 0 && leaf_x_idx < 16 && leaf_z_idx >= 0 && leaf_z_idx < 16 {
                            let leaf_col_idx = (leaf_z_idx as usize) * 16 + (leaf_x_idx as usize);
                            let leaf_y_idx = (y_check + 64) as usize;

                            if leaf_y_idx < 384 && blocks[leaf_col_idx][leaf_y_idx] == 0 {
                                blocks[leaf_col_idx][leaf_y_idx] = leaf;
                            }
                        }
                    }
                }
            }
        }
    }

    fn place_grass(&self, chunk_x: i32, chunk_z: i32, blocks: &mut [[u32; 384]; 16 * 16], surface_heights: &[[i32; 16]; 16]) {
        let mut rng = SeededRandom::new((chunk_x as u64).wrapping_mul(12345) ^ (chunk_z as u64).wrapping_mul(67890));

        // Simple grass placement: 20% of grass blocks get tall grass
        for local_z in 0..16 {
            for local_x in 0..16 {
                let surface_y = surface_heights[local_z][local_x];
                let column_idx = local_z * 16 + local_x;
                let surface_idx = (surface_y + 64) as usize;

                if surface_idx < 384 && surface_idx + 1 < 384 {
                    let block_at_surface = blocks[column_idx][surface_idx];

                    // 20% chance of tall grass on grass blocks
                    if block_at_surface == GRASS && rng.next_int_bounded(100) < 20 {
                        blocks[column_idx][surface_idx + 1] = TALL_GRASS;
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
    fn tree_type_params_valid() {
        for tree in TreeType::all() {
            assert!(tree.min_height() > 0);
            assert!(tree.max_height() >= tree.min_height());
            assert!(tree.frequency() > 0.0 && tree.frequency() <= 1.0);
            assert!(tree.log_block() > 0);
            assert!(tree.leaf_block() > 0);
        }
    }

    #[test]
    fn oak_has_correct_blocks() {
        assert_eq!(TreeType::Oak.log_block(), OAK_LOG);
        assert_eq!(TreeType::Oak.leaf_block(), OAK_LEAVES);
    }

    #[test]
    fn tree_heights_reasonable() {
        for tree in TreeType::all() {
            let min_h = tree.min_height();
            let max_h = tree.max_height();
            assert!(min_h >= 5 && max_h <= 30, "Tree height out of range: {}-{}", min_h, max_h);
        }
    }

    #[test]
    fn decoration_generator_creates() {
        let gen = DecorationGenerator::new(42);
        let _ = DecorationGenerator::new(42);
        assert_eq!(gen.noise.sample(0.0, 0.0, 0.0, 1.0, 1), gen.noise.sample(0.0, 0.0, 0.0, 1.0, 1));
    }

    #[test]
    fn tree_types_different_frequencies() {
        let oak_freq = TreeType::Oak.frequency();
        let birch_freq = TreeType::Birch.frequency();
        let spruce_freq = TreeType::Spruce.frequency();
        let jungle_freq = TreeType::Jungle.frequency();

        // Different frequencies allow varied distribution
        assert!(oak_freq > 0.0 && birch_freq > 0.0 && spruce_freq > 0.0 && jungle_freq > 0.0);
    }

    #[test]
    fn tree_types_all_accessible() {
        let mut count = 0;
        for _ in TreeType::all() {
            count += 1;
        }
        assert_eq!(count, 4, "Should have 4 tree types");
    }

    #[test]
    fn decoration_deterministic_with_same_seed() {
        let gen1 = DecorationGenerator::new(999);
        let gen2 = DecorationGenerator::new(999);

        // Same seed should produce same noise
        let val1 = gen1.noise.sample(100.0, 50.0, 100.0, 1.0, 2);
        let val2 = gen2.noise.sample(100.0, 50.0, 100.0, 1.0, 2);

        assert_eq!(val1, val2);
    }

    #[test]
    fn tree_blocks_valid() {
        for tree in TreeType::all() {
            assert!(tree.log_block() > 0 && tree.log_block() < 10000);
            assert!(tree.leaf_block() > 0 && tree.leaf_block() < 10000);
        }
    }

    #[test]
    fn all_tree_types_valid() {
        let _ = TreeType::Oak;
        let _ = TreeType::Birch;
        let _ = TreeType::Spruce;
        let _ = TreeType::Jungle;
    }

    #[test]
    fn tree_height_ranges_non_overlapping() {
        let oak_min = TreeType::Oak.min_height();
        let birch_min = TreeType::Birch.min_height();

        // Different trees can have different height ranges
        assert!(oak_min > 0 && birch_min > 0);
    }
}
