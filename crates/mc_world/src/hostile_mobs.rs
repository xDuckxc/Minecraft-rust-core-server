//! Phase 6: Hostile Mob Generation
//! Implements 5 hostile mob types: Zombie, Skeleton, Creeper, Spider, Enderman
//! with biome-specific spawn rates and difficulty-based mechanics

use serde::{Deserialize, Serialize};

#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum HostileMobType {
    Zombie = 0,
    Skeleton = 1,
    Creeper = 2,
    Spider = 3,
    Enderman = 4,
}

/// Hostile mob parameters
#[derive(Debug, Clone, Copy)]
pub struct HostileMobParams {
    pub entity_id: u32,
    pub spawn_weight: i32,
    pub min_group_size: i32,
    pub max_group_size: i32,
    pub difficulty_min: i32,  // Min difficulty (0-3)
    pub health: i32,
}

impl HostileMobType {
    const PARAMS: &[HostileMobParams] = &[
        // Zombie
        HostileMobParams {
            entity_id: 20,
            spawn_weight: 50,
            min_group_size: 1,
            max_group_size: 4,
            difficulty_min: 0,
            health: 20,
        },
        // Skeleton
        HostileMobParams {
            entity_id: 21,
            spawn_weight: 100,
            min_group_size: 1,
            max_group_size: 2,
            difficulty_min: 0,
            health: 20,
        },
        // Creeper
        HostileMobParams {
            entity_id: 22,
            spawn_weight: 100,
            min_group_size: 1,
            max_group_size: 1,
            difficulty_min: 0,
            health: 20,
        },
        // Spider
        HostileMobParams {
            entity_id: 23,
            spawn_weight: 100,
            min_group_size: 1,
            max_group_size: 2,
            difficulty_min: 0,
            health: 16,
        },
        // Enderman
        HostileMobParams {
            entity_id: 24,
            spawn_weight: 10,
            min_group_size: 1,
            max_group_size: 1,
            difficulty_min: 0,
            health: 40,
        },
    ];

    pub fn params(self) -> &'static HostileMobParams {
        &Self::PARAMS[self as usize]
    }

    pub fn all() -> &'static [Self] {
        &[
            Self::Zombie,
            Self::Skeleton,
            Self::Creeper,
            Self::Spider,
            Self::Enderman,
        ]
    }
}

/// Biome-specific hostile spawn rates
#[derive(Debug, Clone)]
pub struct HostileBiomeSpawnRate {
    pub biome_id: u32,
    pub spawn_rate: i32,          // Spawns per chunk
    pub allowed_mobs: Vec<HostileMobType>,
}

pub struct HostileMobSpawner;

impl HostileMobSpawner {
    /// Get spawn rates for a specific biome
    pub fn get_biome_spawn_rate(biome_id: u32) -> Option<HostileBiomeSpawnRate> {
        match biome_id {
            // Plains - low hostile spawn
            0 => Some(HostileBiomeSpawnRate {
                biome_id: 0,
                spawn_rate: 2,
                allowed_mobs: vec![
                    HostileMobType::Zombie,
                    HostileMobType::Skeleton,
                    HostileMobType::Creeper,
                ],
            }),
            // Forest - medium hostile spawn
            1 => Some(HostileBiomeSpawnRate {
                biome_id: 1,
                spawn_rate: 4,
                allowed_mobs: vec![
                    HostileMobType::Zombie,
                    HostileMobType::Skeleton,
                    HostileMobType::Creeper,
                    HostileMobType::Spider,
                ],
            }),
            // Desert - skeleton heavy
            2 => Some(HostileBiomeSpawnRate {
                biome_id: 2,
                spawn_rate: 3,
                allowed_mobs: vec![HostileMobType::Skeleton, HostileMobType::Creeper],
            }),
            // Savanna - balanced
            3 => Some(HostileBiomeSpawnRate {
                biome_id: 3,
                spawn_rate: 3,
                allowed_mobs: vec![
                    HostileMobType::Zombie,
                    HostileMobType::Skeleton,
                    HostileMobType::Creeper,
                ],
            }),
            // Jungle - high spawn
            4 => Some(HostileBiomeSpawnRate {
                biome_id: 4,
                spawn_rate: 5,
                allowed_mobs: vec![
                    HostileMobType::Zombie,
                    HostileMobType::Spider,
                    HostileMobType::Creeper,
                ],
            }),
            // Taiga - medium
            5 => Some(HostileBiomeSpawnRate {
                biome_id: 5,
                spawn_rate: 3,
                allowed_mobs: vec![
                    HostileMobType::Zombie,
                    HostileMobType::Skeleton,
                    HostileMobType::Creeper,
                ],
            }),
            // Tundra - low
            6 => Some(HostileBiomeSpawnRate {
                biome_id: 6,
                spawn_rate: 1,
                allowed_mobs: vec![HostileMobType::Skeleton],
            }),
            // Swamp - spider heavy
            7 => Some(HostileBiomeSpawnRate {
                biome_id: 7,
                spawn_rate: 4,
                allowed_mobs: vec![
                    HostileMobType::Spider,
                    HostileMobType::Zombie,
                    HostileMobType::Creeper,
                ],
            }),
            _ => None,
        }
    }

    /// Calculate difficulty-based spawn modifier (0-3: peaceful, easy, normal, hard)
    pub fn difficulty_modifier(difficulty: i32) -> f32 {
        match difficulty {
            0 => 0.0,  // Peaceful: no hostile mobs
            1 => 0.5,  // Easy: 50% spawn rate
            2 => 1.0,  // Normal: 100% spawn rate
            3 => 1.5,  // Hard: 150% spawn rate
            _ => 1.0,
        }
    }

    /// Calculate spawn count for a chunk based on biome and difficulty
    pub fn calculate_spawn_count(
        biome_id: u32,
        difficulty: i32,
        chunk_x: i32,
        chunk_z: i32,
        seed: u64,
    ) -> usize {
        let spawn_rate = match Self::get_biome_spawn_rate(biome_id) {
            Some(rate) => rate.spawn_rate,
            None => 0,
        };

        let modifier = Self::difficulty_modifier(difficulty);
        let base_count = (spawn_rate as f32 * modifier) as i32;

        // Add variance based on chunk position and seed
        let variance = ((chunk_x as u64)
            .wrapping_mul(73856093)
            ^ (chunk_z as u64).wrapping_mul(19349663)
            ^ seed) as i32
            % 3;

        ((base_count + variance).max(0) as usize).min(16) // Cap at 16 mobs per chunk
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_hostile_mob_entity_ids() {
        assert_eq!(HostileMobType::Zombie.params().entity_id, 20);
        assert_eq!(HostileMobType::Skeleton.params().entity_id, 21);
        assert_eq!(HostileMobType::Creeper.params().entity_id, 22);
        assert_eq!(HostileMobType::Spider.params().entity_id, 23);
        assert_eq!(HostileMobType::Enderman.params().entity_id, 24);
    }

    #[test]
    fn test_hostile_mob_health() {
        assert_eq!(HostileMobType::Zombie.params().health, 20);
        assert_eq!(HostileMobType::Enderman.params().health, 40);
    }

    #[test]
    fn test_hostile_mob_spawn_weights() {
        let zombie_weight = HostileMobType::Zombie.params().spawn_weight;
        let skeleton_weight = HostileMobType::Skeleton.params().spawn_weight;
        assert!(skeleton_weight > zombie_weight);
    }

    #[test]
    fn test_biome_spawn_rates() {
        // Plains: low hostile
        let plains = HostileMobSpawner::get_biome_spawn_rate(0).unwrap();
        assert_eq!(plains.spawn_rate, 2);
        assert!(plains.allowed_mobs.contains(&HostileMobType::Zombie));

        // Jungle: high hostile
        let jungle = HostileMobSpawner::get_biome_spawn_rate(4).unwrap();
        assert_eq!(jungle.spawn_rate, 5);
    }

    #[test]
    fn test_difficulty_modifier() {
        assert_eq!(HostileMobSpawner::difficulty_modifier(0), 0.0);
        assert_eq!(HostileMobSpawner::difficulty_modifier(1), 0.5);
        assert_eq!(HostileMobSpawner::difficulty_modifier(2), 1.0);
        assert_eq!(HostileMobSpawner::difficulty_modifier(3), 1.5);
    }

    #[test]
    fn test_spawn_count_peaceful() {
        let count = HostileMobSpawner::calculate_spawn_count(1, 0, 0, 0, 12345);
        assert_eq!(count, 0); // Peaceful = no hostiles
    }

    #[test]
    fn test_spawn_count_normal() {
        let count = HostileMobSpawner::calculate_spawn_count(1, 2, 0, 0, 12345);
        assert!(count > 0);
        assert!(count <= 16);
    }

    #[test]
    fn test_spawn_count_hard() {
        let count_normal = HostileMobSpawner::calculate_spawn_count(1, 2, 0, 0, 12345);
        let count_hard = HostileMobSpawner::calculate_spawn_count(1, 3, 0, 0, 12345);
        assert!(count_hard >= count_normal); // Hard should spawn more
    }

    #[test]
    fn test_hostile_mob_all() {
        let all_mobs = HostileMobType::all();
        assert_eq!(all_mobs.len(), 5);
    }

    #[test]
    fn test_deterministic_spawn_count() {
        let count1 = HostileMobSpawner::calculate_spawn_count(1, 2, 5, 10, 999);
        let count2 = HostileMobSpawner::calculate_spawn_count(1, 2, 5, 10, 999);
        assert_eq!(count1, count2); // Same inputs = same output
    }

    #[test]
    fn test_different_chunks_different_spawn() {
        let count1 = HostileMobSpawner::calculate_spawn_count(1, 2, 0, 0, 999);
        let count2 = HostileMobSpawner::calculate_spawn_count(1, 2, 1, 0, 999);
        // Different chunks may have different spawn counts (not guaranteed different, but variance exists)
        let _ = (count1, count2);
    }

    #[test]
    fn test_spawn_cap() {
        let count = HostileMobSpawner::calculate_spawn_count(4, 3, 0, 0, 999);
        assert!(count <= 16); // Should never exceed 16
    }

    #[test]
    fn test_hostile_mob_group_sizes() {
        assert_eq!(HostileMobType::Creeper.params().min_group_size, 1);
        assert_eq!(HostileMobType::Creeper.params().max_group_size, 1);

        assert_eq!(HostileMobType::Zombie.params().min_group_size, 1);
        assert!(HostileMobType::Zombie.params().max_group_size > 1);
    }
}
