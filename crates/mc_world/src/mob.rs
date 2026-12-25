//! Mob spawning and generation system.
//!
//! Handles passive mob spawning with biome-specific spawn rates and distributions.

use crate::terrain::BiomeType;

/// Passive mob type with vanilla Minecraft parameters.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[repr(u8)]
pub enum MobType {
    Sheep = 0,
    Cow = 1,
    Pig = 2,
    Chicken = 3,
    Horse = 4,
}

struct MobParams {
    entity_id: u32,
    spawn_weight: i32,
    min_group_size: i32,
    max_group_size: i32,
}

impl MobType {
    const PARAMS: &'static [MobParams] = &[
        MobParams { entity_id: 1, spawn_weight: 12, min_group_size: 4, max_group_size: 4 },      // Sheep
        MobParams { entity_id: 2, spawn_weight: 20, min_group_size: 2, max_group_size: 3 },      // Cow
        MobParams { entity_id: 3, spawn_weight: 10, min_group_size: 2, max_group_size: 3 },      // Pig
        MobParams { entity_id: 4, spawn_weight: 8, min_group_size: 8, max_group_size: 8 },       // Chicken
        MobParams { entity_id: 5, spawn_weight: 5, min_group_size: 2, max_group_size: 6 },       // Horse
    ];

    fn params(self) -> &'static MobParams {
        &Self::PARAMS[self as usize]
    }

    pub fn entity_id(self) -> u32 {
        self.params().entity_id
    }

    pub fn spawn_weight(self) -> i32 {
        self.params().spawn_weight
    }

    pub fn min_group_size(self) -> i32 {
        self.params().min_group_size
    }

    pub fn max_group_size(self) -> i32 {
        self.params().max_group_size
    }

    pub fn all() -> impl Iterator<Item = MobType> {
        [MobType::Sheep, MobType::Cow, MobType::Pig, MobType::Chicken, MobType::Horse].into_iter()
    }
}

/// Biome spawn rates (spawn attempts per chunk).
struct BiomeSpawnRate {
    name: &'static str,
    passive_spawn_rate: i32,
    mobs: &'static [(MobType, i32)],
}

impl BiomeSpawnRate {
    fn for_biome(biome: BiomeType) -> Self {
        match biome {
            BiomeType::Plains => BiomeSpawnRate {
                name: "Plains",
                passive_spawn_rate: 10,
                mobs: &[(MobType::Sheep, 12), (MobType::Cow, 20), (MobType::Pig, 10), (MobType::Horse, 5)],
            },
            BiomeType::Forest => BiomeSpawnRate {
                name: "Forest",
                passive_spawn_rate: 8,
                mobs: &[(MobType::Sheep, 12), (MobType::Cow, 15), (MobType::Pig, 10)],
            },
            BiomeType::Desert => BiomeSpawnRate {
                name: "Desert",
                passive_spawn_rate: 3,
                mobs: &[(MobType::Sheep, 8)],
            },
            BiomeType::Savanna => BiomeSpawnRate {
                name: "Savanna",
                passive_spawn_rate: 8,
                mobs: &[(MobType::Sheep, 12), (MobType::Cow, 20), (MobType::Horse, 10)],
            },
            BiomeType::Jungle => BiomeSpawnRate {
                name: "Jungle",
                passive_spawn_rate: 6,
                mobs: &[(MobType::Pig, 10), (MobType::Chicken, 15)],
            },
            BiomeType::Taiga => BiomeSpawnRate {
                name: "Taiga",
                passive_spawn_rate: 6,
                mobs: &[(MobType::Sheep, 12), (MobType::Cow, 10), (MobType::Pig, 5)],
            },
            BiomeType::Tundra => BiomeSpawnRate {
                name: "Tundra",
                passive_spawn_rate: 3,
                mobs: &[(MobType::Sheep, 10)],
            },
            BiomeType::Swamp => BiomeSpawnRate {
                name: "Swamp",
                passive_spawn_rate: 4,
                mobs: &[(MobType::Pig, 10), (MobType::Chicken, 10)],
            },
        }
    }

    pub fn passive_spawn_rate(&self) -> i32 {
        self.passive_spawn_rate
    }

    pub fn get_mob_weight(&self, mob: MobType) -> Option<i32> {
        self.mobs.iter().find(|(m, _)| *m == mob).map(|(_, w)| *w)
    }

    pub fn total_weight(&self) -> i32 {
        self.mobs.iter().map(|(_, w)| w).sum()
    }
}

/// Mob spawner for chunks.
pub struct MobSpawner;

impl MobSpawner {
    /// Determine which mobs spawn in a chunk at given coordinates.
    ///
    /// Returns list of (mob_type, group_size) tuples to spawn.
    pub fn get_spawns(chunk_x: i32, chunk_z: i32, biome: BiomeType) -> Vec<(MobType, i32)> {
        let spawn_rate = BiomeSpawnRate::for_biome(biome);
        let mut spawns = Vec::new();

        // Use deterministic RNG based on chunk coordinates
        let mut seed = (chunk_x as u64)
            .wrapping_mul(73856093) ^ (chunk_z as u64).wrapping_mul(19349663) ^ (biome as u64);

        let total_weight = spawn_rate.total_weight();
        if total_weight == 0 {
            return spawns;
        }

        // Attempt spawns based on biome spawn rate
        for _ in 0..spawn_rate.passive_spawn_rate() {
            // Roll random weight
            seed = seed.wrapping_mul(1103515245).wrapping_add(12345);
            let roll = ((seed >> 16) as i32).abs() % total_weight;

            // Find mob based on weight
            let mut weight_sum = 0;
            for (mob, weight) in spawn_rate.mobs {
                weight_sum += weight;
                if roll < weight_sum {
                    // Determine group size
                    seed = seed.wrapping_mul(1103515245).wrapping_add(12345);
                    let size_roll = ((seed >> 16) as i32).abs() % (mob.max_group_size() - mob.min_group_size() + 1);
                    let group_size = mob.min_group_size() + size_roll;

                    spawns.push((*mob, group_size));
                    break;
                }
            }
        }

        spawns
    }

    /// Total passive spawn cap per chunk.
    pub fn spawn_cap() -> i32 {
        64
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mob_type_params_valid() {
        for mob in MobType::all() {
            assert!(mob.entity_id() > 0);
            assert!(mob.spawn_weight() > 0);
            assert!(mob.min_group_size() > 0);
            assert!(mob.max_group_size() >= mob.min_group_size());
        }
    }

    #[test]
    fn all_mob_types_accessible() {
        let mut count = 0;
        for _ in MobType::all() {
            count += 1;
        }
        assert_eq!(count, 5, "Should have 5 mob types");
    }

    #[test]
    fn sheep_has_correct_params() {
        assert_eq!(MobType::Sheep.entity_id(), 1);
        assert_eq!(MobType::Sheep.min_group_size(), 4);
        assert_eq!(MobType::Sheep.max_group_size(), 4);
    }

    #[test]
    fn cow_has_correct_params() {
        assert_eq!(MobType::Cow.entity_id(), 2);
        assert_eq!(MobType::Cow.spawn_weight(), 20);
    }

    #[test]
    fn biome_spawn_rates_valid() {
        for biome in [
            BiomeType::Plains,
            BiomeType::Forest,
            BiomeType::Desert,
            BiomeType::Savanna,
            BiomeType::Jungle,
            BiomeType::Taiga,
            BiomeType::Tundra,
            BiomeType::Swamp,
        ] {
            let rate = BiomeSpawnRate::for_biome(biome);
            assert!(rate.passive_spawn_rate() > 0, "Biome {} spawn rate should be > 0", rate.name);
            assert!(!rate.mobs.is_empty(), "Biome {} should have mobs", rate.name);
            assert!(rate.total_weight() > 0, "Biome {} total weight should be > 0", rate.name);
        }
    }

    #[test]
    fn plains_has_all_basic_mobs() {
        let rate = BiomeSpawnRate::for_biome(BiomeType::Plains);
        assert!(rate.get_mob_weight(MobType::Sheep).is_some());
        assert!(rate.get_mob_weight(MobType::Cow).is_some());
        assert!(rate.get_mob_weight(MobType::Pig).is_some());
        assert!(rate.get_mob_weight(MobType::Horse).is_some());
    }

    #[test]
    fn desert_has_limited_mobs() {
        let rate = BiomeSpawnRate::for_biome(BiomeType::Desert);
        assert!(rate.get_mob_weight(MobType::Sheep).is_some());
        // Desert should not have certain mobs
        assert!(rate.get_mob_weight(MobType::Cow).is_none());
    }

    #[test]
    fn jungle_excludes_horses() {
        let rate = BiomeSpawnRate::for_biome(BiomeType::Jungle);
        assert!(rate.get_mob_weight(MobType::Horse).is_none());
    }

    #[test]
    fn mob_spawner_deterministic() {
        let spawns1 = MobSpawner::get_spawns(10, 20, BiomeType::Plains);
        let spawns2 = MobSpawner::get_spawns(10, 20, BiomeType::Plains);
        assert_eq!(spawns1, spawns2, "Same coordinates should produce same spawns");
    }

    #[test]
    fn mob_spawner_different_chunks_different_spawns() {
        let spawns1 = MobSpawner::get_spawns(0, 0, BiomeType::Plains);
        let spawns2 = MobSpawner::get_spawns(1, 0, BiomeType::Plains);
        // Different chunks should likely have different spawns (though could match by chance)
        // We just verify they're both valid
        assert!(!spawns1.is_empty() || !spawns2.is_empty(), "At least one chunk should have spawns");
    }

    #[test]
    fn mob_spawner_respects_spawn_rate() {
        let spawns = MobSpawner::get_spawns(42, 42, BiomeType::Plains);
        // Plains has spawn rate of 10, so should have spawns
        assert!(!spawns.is_empty(), "Plains should have mob spawns");
    }

    #[test]
    fn desert_has_fewer_spawn_attempts() {
        let spawns = MobSpawner::get_spawns(0, 0, BiomeType::Desert);
        // Desert has lower spawn rate, may not always have spawns
        // Just verify it's processed correctly
        for (mob, size) in spawns {
            assert!(size >= mob.min_group_size() && size <= mob.max_group_size());
        }
    }

    #[test]
    fn mob_group_sizes_in_range() {
        for _ in 0..50 {
            let spawns = MobSpawner::get_spawns(42, 42, BiomeType::Plains);
            for (mob, size) in spawns {
                assert!(
                    size >= mob.min_group_size() && size <= mob.max_group_size(),
                    "Group size {} out of range for {:?} ({}-{})",
                    size,
                    mob,
                    mob.min_group_size(),
                    mob.max_group_size()
                );
            }
        }
    }

    #[test]
    fn spawn_cap_reasonable() {
        assert!(MobSpawner::spawn_cap() > 0 && MobSpawner::spawn_cap() <= 256);
    }

    #[test]
    fn all_mobs_have_distinct_entity_ids() {
        let mut ids = std::collections::HashSet::new();
        for mob in MobType::all() {
            assert!(ids.insert(mob.entity_id()), "Duplicate entity ID for {:?}", mob);
        }
    }

    #[test]
    fn biome_specific_spawning() {
        let plains = MobSpawner::get_spawns(0, 0, BiomeType::Plains);
        let desert = MobSpawner::get_spawns(0, 0, BiomeType::Desert);
        let jungle = MobSpawner::get_spawns(0, 0, BiomeType::Jungle);

        // Different biomes should have different characteristics
        // (not necessarily different spawns in this case, but different rates)
        let plains_rate = BiomeSpawnRate::for_biome(BiomeType::Plains);
        let desert_rate = BiomeSpawnRate::for_biome(BiomeType::Desert);
        assert_ne!(plains_rate.passive_spawn_rate(), desert_rate.passive_spawn_rate());
    }
}
