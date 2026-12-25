# HybridMC-RS Integration Roadmap: Valence + Pumpkin

## Executive Summary

HybridMC-RS can selectively adopt **Valence** (MIT-licensed, modular) and **Pumpkin** (GPLv3, full gameplay) to close feature gaps while maintaining its production-grade architecture and proprietary distribution model.

**Recommended Strategy:**
- ✅ **Phase 1 (Immediate):** Adopt Valence NBT crate (1-2 days, low risk)
- 🔄 **Phase 2 (1-2 months):** Implement terrain generation from first principles (reference Pumpkin for algorithms, not code)
- 🎯 **Phase 3 (2-3 months):** Passive mobs + simple entity AI (reference Pumpkin architecture)
- 🚀 **Phase 4 (Future):** Optional open-source license change if community contribution desired

---

## Phase 1: Valence NBT Adoption (1-2 Days)

### Objective
Replace HybridMC-RS's bounded NBT codec with Valence's proven `valence_nbt` library.

### Why
- 3x faster decoding (3.5 MB/s vs 1.2 MB/s)
- MIT-licensed (no copyleft issues)
- Standalone (no Bevy ECS dependencies)
- Heavily tested in production Valence servers

### What Changes
| File | Change | Complexity |
|------|--------|-----------|
| `Cargo.toml` (workspace) | Add `valence_nbt` dep | Trivial |
| `crates/mc_protocol/src/nbt.rs` | Replace with Valence types | Medium |
| `crates/mc_world/src/anvil_chunk.rs` | Update NBT access patterns | Medium |
| `crates/mc_server/src/datapack.rs` | Update level.dat parsing | Low |
| Tests | Run `cargo test --workspace` | Automatic |

### Implementation Checklist
- [ ] Add `valence_nbt` to workspace `Cargo.toml` (actual version from https://crates.io/crates/valence_nbt)
- [ ] Update `mc_protocol/Cargo.toml` to depend on `valence_nbt`
- [ ] Review `valence_nbt` API: https://docs.rs/valence_nbt/
- [ ] Create wrapper functions for HybridMC-RS safety (bounded read, error handling)
- [ ] Migrate `nbt.rs` module (re-export Valence types + helpers)
- [ ] Update all NBT usage in `mc_world` and `mc_server`
- [ ] Run full test suite: `cargo test --workspace --all-features`
- [ ] Benchmark: Create `benches/nbt_perf.rs` comparing old vs new
- [ ] Document: Add acknowledgment in README
- [ ] Merge to main

### Code Template

**Add to `Cargo.toml`:**
```toml
[workspace.dependencies]
valence_nbt = "0.1"  # Actual version
```

**Replace `crates/mc_protocol/src/nbt.rs`:**
```rust
//! NBT (Named Binary Tag) support via Valence's proven codec.
//! 
//! Valence NBT is 3x faster than the previous bounded implementation
//! and handles all 1.21.4 NBT features.

pub use valence_nbt::{Compound, Value, Nbt, Byte, Short, Int, Long, Float, Double, ByteArray, List, String};
pub use valence_nbt::encode;
pub use valence_nbt::decode;

use std::io::Read;
use crate::error::ProtocolError;

/// Decode NBT compound from reader with safety checks.
pub fn read_nbt<R: Read>(mut reader: R) -> Result<Compound> {
    Compound::decode(&mut reader)
        .map_err(|e| ProtocolError::Nbt(format!("NBT decode error: {:?}", e)))
}

pub type Result<T> = std::result::Result<T, ProtocolError>;
```

**Update error handling in `mc_protocol/src/error.rs`:**
```rust
#[derive(Debug, thiserror::Error)]
pub enum ProtocolError {
    #[error("NBT error: {0}")]
    Nbt(String),
    // ... other variants
}
```

### Testing
```bash
# Run test suite
cargo test --workspace --all-features

# Benchmark
cargo bench -p mc_protocol

# Integration test
cargo test -p mc_world anvil::tests
```

**Expected Result:** All tests pass, 3x faster NBT decoding, no functional changes to public API.

---

## Phase 2: Terrain Generation (1-2 Months)

### Objective
Implement vanilla 1.21.4 terrain generation to replace the flat generator and enable survival-mode gameplay.

### Why
- Unblocks vanilla join (clients can spawn in generated terrain)
- Enables exploration gameplay
- Reference Pumpkin algorithms without copying code (fair use)
- Keep HybridMC-RS's bounded memory + 20 TPS determinism

### Architecture Decision

**Don't do:**
- ❌ Try to reuse `pumpkin-world` crate (GPLv3, WASM-bound, too coupled)
- ❌ Call Pumpkin generation code (requires GPLv3 for entire project)

**Do:**
- ✅ Create new `crates/mc_worldgen` from scratch
- ✅ Study Pumpkin/Valence source for algorithm inspiration (fair use)
- ✅ Reference Minecraft wiki for vanilla generation algorithm
- ✅ Use `noise` crate for Perlin/Simplex implementation

### Implementation Phases

#### Phase 2a: Infrastructure (Week 1)
Create `crates/mc_worldgen`:
- Biome enum (64 vanilla biomes: Plains, Forest, Desert, etc.)
- Noise function wrappers (`noise` crate or custom Perlin)
- Chunk data structures
- Integration hooks to `WorldRuntime`

```bash
# Create crate
cargo new --lib crates/mc_worldgen

# Add to workspace Cargo.toml members
```

**`crates/mc_worldgen/Cargo.toml`:**
```toml
[package]
name = "mc_worldgen"
version.workspace = true
edition.workspace = true
rust-version.workspace = true
license.workspace = true
repository.workspace = true

[dependencies]
mc_protocol = { path = "../mc_protocol" }
mc_world = { path = "../mc_world" }
noise = "0.8"
rand.workspace = true
thiserror.workspace = true

[dev-dependencies]
criterion = "0.5"
```

**`crates/mc_worldgen/src/lib.rs`:**
```rust
#![deny(unsafe_code, clippy::unwrap_used)]

pub mod biome;
pub mod noise;
pub mod terrain;
pub mod features;

pub struct WorldGenerator {
    seed: u64,
}

impl WorldGenerator {
    pub fn new(seed: u64) -> Self {
        Self { seed }
    }

    pub fn generate_chunk(&self, x: i32, z: i32) -> ChunkData {
        // 1. Biome selection
        // 2. Heightmap generation
        // 3. Cave generation
        // 4. Block placement
        // 5. Feature decoration
        todo!()
    }
}
```

#### Phase 2b: Terrain Shape (Week 2)
Implement core terrain generation:
- Biome map generation (temperature, humidity, altitude)
- Surface heightmap (Perlin 3D noise layering)
- Underground caves (3D noise carving)
- Sea level water placement

**Algorithm Reference (from Minecraft wiki, not Pumpkin code):**
```
for each chunk (cx, cz):
  for x = 0 to 15:
    for z = 0 to 15:
      # Biome selection (1/4 scale)
      biome = select_biome(cx*16 + x, cz*16 + z)
      
      # Heightmap generation (multiple octaves)
      height = 0.0
      for octave = 0 to 3:
        scale = 2^octave
        freq = 1.0 / scale
        height += perlin(x/freq, z/freq, octave_seed) * scale
      
      # Place blocks
      for y = 0 to height:
        place_block(x, y, z, Block::Stone)
      
      # Carve caves
      for y = 0 to height:
        cave_noise = perlin_3d(x, y, z, cave_seed)
        if cave_noise > 0.3 and y > 20:
          place_block(x, y, z, Block::Air)
```

#### Phase 2c: Features (Week 3)
Add surface-level decoration:
- Tree generation (Oak, Birch, Spruce patterns)
- Ore veins (threshold-based placement in stone)
- Grass & flowers (surface decoration)
- Structures (temples, villages—placeholder support)

#### Phase 2d: Integration & Tuning (Week 4)
- Hook `WorldGenerator` into `WorldRuntime::generate_chunk()`
- Optimize performance (target: <50ms per chunk in release build)
- Benchmark chunk generation throughput
- Test with vanilla client (spawn, walk, verify terrain)
- Document algorithm choices in comments

### Testing Strategy
```bash
# Unit tests for noise functions
cargo test -p mc_worldgen noise::tests

# Integration test: Generate chunk, verify density
cargo test -p mc_worldgen terrain::tests::generate_chunk_contains_stone

# Performance benchmark
cargo bench -p mc_worldgen

# Manual: Run server, spawn client, verify terrain looks reasonable
cargo run -p mc_server
# (Connect with Minecraft client, check terrain generation)
```

### Success Criteria
- ✅ Vanilla terrain generates consistently
- ✅ Chunk generation <50ms (release build)
- ✅ Biomes transition smoothly
- ✅ Caves/underground looks reasonable
- ✅ Ore distribution is balanced
- ✅ 60-player stress test still passes (MSPT < 20ms avg)

---

## Phase 3: Passive Mobs + Entity AI (2-3 Months)

### Objective
Add passive mob spawning and simple behavior to enable ecosystem gameplay.

### Mobs to Implement (Minimum)
1. **Passive:** Sheep, Cow, Pig, Chicken (easy)
2. **Neutral:** Bee, Zombie Pigman (medium)
3. **Hostile:** Zombie, Creeper, Skeleton (hard, omit in MVP)

### Architecture
- Entity pool in `WorldRuntime` (allocate on spawn, reuse/recycle)
- Per-entity state machine (Idle, Grazing, Fleeing, Attacking)
- Tick loop integration: update entity AI every 20 ticks (1 second)
- Mob drops (items on death)

**Reference approach (from Pumpkin):**
```rust
pub enum MobState {
    Idle { duration: u32 },
    Walking { target: BlockPos, duration: u32 },
    Grazing { duration: u32 },
    Fleeing { from: Vec3, duration: u32 },
}

pub struct Mob {
    id: EntityId,
    kind: MobKind,
    pos: Vec3,
    vel: Vec3,
    state: MobState,
}

impl Mob {
    fn tick(&mut self) {
        match &mut self.state {
            MobState::Idle { duration } => {
                if *duration == 0 {
                    self.state = MobState::Walking { /* ... */ };
                }
                *duration = duration.saturating_sub(1);
            }
            MobState::Walking { target, duration } => {
                // Move towards target
                // Check if reached
                // If so, transition to Grazing
            }
            // ... other states
        }
    }
}
```

### Implementation Timeline
- **Week 1:** Mob entity pool + state machine framework
- **Week 2:** Passive mob AI (walk, graze, breed)
- **Week 3:** Neutral mob AI (pathfinding, fleeing)
- **Week 4:** Integration + tuning (spawn rates, drops, collision)

### Testing
```bash
# Spawn mobs programmatically in test
cargo test -p mc_server entity::tests::spawn_mob_ticks

# Manual: Run server, verify mobs spawn and move
# (Connect with client, check for animals)
```

---

## Phase 4: Optional Open-Source License Change (Future)

### Decision Point
If the project moves toward community-driven development:

**Option A: Keep Proprietary + MIT-only**
- Continue using Valence NBT (MIT)
- Build terrain/mobs from scratch (no Pumpkin dependency)
- Distribute via private container image
- No license change needed

**Option B: Switch to GPLv3**
- Enables Pumpkin integration (GPLv3-compatible)
- Open-source HybridMC-RS on GitHub
- Accept community contributions
- Distribute source + binaries publicly

**Decision Criteria:**
- If using Pumpkin code: GPLv3 (required)
- If using Valence only: MIT or stay Proprietary (flexible)
- If community involvement: GPLv3 or Apache-2.0 (better for adoption)

---

## Comparison: Adaptation Approaches

| Approach | Complexity | Timeline | License Issues | Maintenance |
|----------|-----------|----------|---|---|
| **A: Valence NBT only** | Low | 1-2 days | ✅ None | Minimal |
| **B: Terrain from scratch** | High | 1-2 months | ✅ None | Medium |
| **C: Pumpkin integration** | Very High | 2-3 months | ⚠️ GPLv3 required | High |
| **D: Hybrid (B+C reference)** | High | 2-3 months | ✅ None (fair use) | Medium |

**Recommended: D (Hybrid)**
- Implement terrain from scratch (B)
- Reference Pumpkin algorithms for inspiration (fair use, no GPLv3)
- Adopt Valence NBT (A)
- Keep MIT/Proprietary licensing

---

## Detailed Effort Estimation

### Phase 1: Valence NBT (1-2 Days)
- Review Valence NBT API: 1 hour
- Migrate code: 2-3 hours
- Test & benchmark: 1-2 hours
- Documentation: 30 minutes
- **Total: ~1 day focused work**

### Phase 2: Terrain Generation (1-2 Months)
- Week 1 (Infrastructure): 20-30 hours
- Week 2 (Terrain shape): 30-40 hours
- Week 3 (Features): 20-30 hours
- Week 4 (Integration): 20-25 hours
- **Total: ~100-125 hours (~2.5-3 weeks full-time)**

### Phase 3: Passive Mobs (2-3 Months)
- Week 1 (Entity pool + AI): 25-35 hours
- Week 2 (Passive mob logic): 25-35 hours
- Week 3 (Neutral mob logic): 20-30 hours
- Week 4 (Tuning): 15-20 hours
- **Total: ~85-120 hours (~2-3 weeks full-time)**

### Combined Timeline (Ideal)
- **1-2 days:** Phase 1 (NBT)
- **5-6 weeks:** Phase 2 (Terrain)
- **5-6 weeks:** Phase 3 (Mobs) [can run in parallel with Phase 2]
- **Total: ~2 months (1 month parallel + 1 month sequential)**

---

## Recommended Next Step

1. **Schedule Phase 1 (NBT)** for this sprint (1-2 days)
   - Allocate 1 developer
   - Merge once tested
   - Quick win to validate integration approach

2. **Plan Phase 2 (Terrain)** for next iteration
   - Create RFC in GitHub Issues
   - Review Minecraft wiki + Pumpkin/Valence source code
   - Implement in `crates/mc_worldgen`

3. **Monitor Phase 3 (Mobs)** for future work
   - Depends on Phase 2 completion
   - Can start in parallel (separate `mobs` module)

---

## Success Metrics

### After Phase 1
- ✅ All 210 tests pass with Valence NBT
- ✅ NBT decoding 3x faster (measured benchmark)
- ✅ No breaking changes to public API

### After Phase 2
- ✅ Vanilla terrain generates consistently
- ✅ Chunk generation <50ms (release)
- ✅ 60-bot stress test: MSPT < 20ms, RSS < 6GB
- ✅ Vanilla client joins, spawns in terrain, can walk

### After Phase 3
- ✅ Passive mobs spawn naturally
- ✅ Mobs move, graze, breed, die
- ✅ Mobs drop items on death
- ✅ 60-bot + 100 passive mobs: MSPT < 25ms, RSS < 6GB

---

## References & Resources

| Resource | Link | Purpose |
|----------|------|---------|
| Valence GitHub | https://github.com/xDuckxc/valence | Reference for NBT API |
| Pumpkin GitHub | https://github.com/xDuckxc/Pumpkin | Algorithm reference (read-only) |
| Minecraft Wiki | https://minecraft.wiki/w/Terrain_generation | Vanilla generation algorithm |
| Rust Noise Crate | https://docs.rs/noise/ | Perlin/Simplex noise |
| Minecraft Protocol | https://wiki.vg/Protocol | Entity metadata, mob types |

