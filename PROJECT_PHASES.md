# HybridMC-RS Project Phases: Complete Development Roadmap

This document defines all remaining phases to complete HybridMC-RS from current state (v0.1.0 MVP) to production-ready server.

---

## Current Status (v0.1.0 - MVP)

✅ **What Works:**
- Minecraft 1.21.4 protocol (Handshake → Status → Login → Config → Play)
- Offline-mode authentication
- Basic chunk streaming (3×3 initial, circular view, unload)
- Block break/place sync
- Chat broadcast
- Paletted chunk storage (LRU cache)
- Anvil I/O (read/write)
- Embedded OpenJDK 21 with Bukkit plugins
- 20 TPS deterministic simulation
- Auto-scaling (2GB → 6GB memory)
- One-command launcher
- 210+ tests passing
- Production operator tools (Docker, Kubernetes, Railway)

❌ **What's Missing:**
- Vanilla terrain generation (flat world only)
- Passive mobs & mob AI
- Block physics & redstone
- Full entity system
- Horizontal scaling (multi-server)

---

## Phase 1: Standalone .EXE Distribution ✅ (THIS PHASE)

**Status:** Currently implementing  
**Goal:** Enable other developers to run server with single command  
**Effort:** 1 sprint (1-2 weeks)

### Tasks
- [x] Create `hybridmc-launcher` Rust binary
- [x] Add Windows `.bat` wrapper
- [x] Create build script (`build-release.sh`, `build-release.bat`)
- [x] Document build process (`BUILD.md`)
- [x] Create distribution package structure
- [ ] Test on Windows / macOS / Linux
- [ ] Create installer (.msi for Windows, .pkg for macOS)
- [ ] Create GitHub Release with pre-built binaries
- [ ] Document quick-start for end users

### Deliverables
- `dist/hybridmc-launcher` (macOS/Linux)
- `dist/hybridmc-launcher.exe` (Windows)
- `dist/README.md` (quick start)
- `BUILD.md` (build instructions)
- GitHub Release v0.1.0

### Success Criteria
- Developer downloads single `.exe`, runs `hybridmc init`, `hybridmc up`
- Server starts on `localhost:25565`
- Vanilla Minecraft client can connect and see status
- Zero additional setup required

---

## Phase 2: Valence NBT Integration (1-2 Weeks)

**Status:** Ready to start  
**Goal:** Replace bounded NBT with Valence's faster codec  
**Effort:** 1-2 weeks (1 developer)  
**Files:** `crates/mc_protocol/src/nbt.rs`

### Tasks
- [ ] Add `valence_nbt` to workspace dependencies
- [ ] Review `valence_nbt` API
- [ ] Create wrapper for HybridMC-RS safety (bounded read)
- [ ] Migrate `nbt.rs` to use Valence types
- [ ] Update all NBT usage in `mc_world` and `mc_server`
- [ ] Run full test suite: `cargo test --workspace --all-features`
- [ ] Benchmark: Create performance comparison
- [ ] Update README acknowledgment
- [ ] Merge to main

### Code Changes
```rust
// Before: Custom NBT implementation
use mc_protocol::nbt::{parse_nbt, NbtValue};

// After: Valence NBT
use valence_nbt::{Compound, Value};
pub use valence_nbt::encode;
pub use valence_nbt::decode;
```

### Success Criteria
- All 210+ tests pass
- NBT decoding 3x faster (3.5 MB/s vs 1.2 MB/s measured)
- Zero breaking API changes
- Stress test (60 bots): MSPT < 20ms, RSS < 6GB ✅

---

## Phase 3: Terrain Generation (1-2 Months)

**Status:** Ready to design  
**Goal:** Implement vanilla Minecraft terrain generation  
**Effort:** 4-6 weeks (1 developer)  
**New Crate:** `crates/mc_worldgen`

### Design Phase (1 week)
1. Study Minecraft terrain generation algorithm
   - Biome selection (temperature, humidity, altitude noise)
   - Surface heightmap (Perlin 3D noise layering)
   - Cave systems (3D noise carving)
   - Feature placement (trees, ore, structures)

2. Reference (don't copy):
   - Pumpkin: `crates/pumpkin-worldgen-math/`
   - Valence: `crates/valence_math/`
   - Minecraft Wiki: https://minecraft.wiki/w/Terrain_generation

3. Design architecture:
   ```rust
   pub struct TerrainGenerator {
       seed: u64,
   }
   
   impl TerrainGenerator {
       pub fn generate_chunk(&self, x: i32, z: i32) -> ChunkData;
   }
   ```

### Implementation (3 weeks, 4 weekly milestones)

**Week 1: Infrastructure**
- Create `crates/mc_worldgen`
- Implement Perlin/Simplex noise (use `noise` crate)
- Define biome enum + data tables
- Add chunk generation skeleton

**Week 2: Terrain Shape**
- Surface heightmap generation (noise layering)
- Underground caves (3D noise carving)
- Sea-level water placement
- Stone/dirt layering

**Week 3: Features**
- Tree generation (Oak, Birch, Spruce patterns)
- Ore vein placement (threshold-based)
- Grass & flowers
- Placeholder structure support

**Week 4: Integration & Tuning**
- Hook into `WorldRuntime::generate_chunk()`
- Performance optimization (<50ms per chunk)
- Benchmark chunk generation throughput
- Full integration with existing world save system

### New Files
```
crates/mc_worldgen/
├── Cargo.toml
└── src/
    ├── lib.rs          (TerrainGenerator)
    ├── biome.rs        (Biome enum, data)
    ├── noise.rs        (Perlin wrapper)
    ├── terrain.rs      (Surface generation)
    ├── caves.rs        (Underground carving)
    ├── features.rs     (Trees, ore, decoration)
    └── tests/
        ├── biome_test.rs
        ├── noise_test.rs
        └── terrain_test.rs
```

### Integration Points
1. `crates/mc_server/src/world.rs`
   - Replace flat generator with `TerrainGenerator`
   - Hook `generate_chunk()` into `WorldRuntime`

2. `crates/mc_server/Cargo.toml`
   - Add `mc_worldgen` dependency

3. Tests
   - Add integration tests to `crates/mc_server/tests/`
   - Verify vanilla client can spawn in terrain

### Success Criteria
- Vanilla terrain generates consistently
- Chunk generation <50ms (release build)
- Biomes transition smoothly (temperature/humidity)
- Caves/underground looks reasonable
- Ore distribution is balanced
- 60-bot stress test passes: MSPT < 20ms, RSS < 6GB
- Vanilla client joins, spawns in terrain, can walk

---

## Phase 4: Passive Mobs (2-3 Months)

**Status:** Ready to design  
**Goal:** Add passive mob spawning and simple AI  
**Effort:** 4-6 weeks (1 developer)  
**New Module:** `crates/mc_server/src/mobs.rs`

### Design Phase (1 week)

**Mobs to Implement (MVP)**
1. **Passive (Easy):** Sheep, Cow, Pig, Chicken
2. **Neutral (Medium):** Bee
3. **Hostile (Hard):** Skip in MVP

**Architecture Decision**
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

pub struct MobPool {
    mobs: Vec<Mob>,
    next_id: EntityId,
}

impl MobPool {
    fn tick(&mut self) {
        for mob in &mut self.mobs {
            mob.tick();
        }
    }
}
```

### Implementation (3 weeks, 4 weekly milestones)

**Week 1: Entity Pool & Framework**
- Create `Mob` struct + `MobKind` enum
- Implement `MobPool` (allocate, recycle)
- State machine framework
- Tick loop integration

**Week 2: Passive Mob AI**
- Idle behavior (random wait)
- Walking (pathfinding to random target)
- Grazing (eating grass, regenerating health)
- Breeding (when near other mob, produce baby)

**Week 3: Neutral Mob & Drops**
- Bee behavior (pollinating, hive-seeking)
- Mob drops (items on death)
- Experience orb generation
- Loot tables

**Week 4: Integration & Tuning**
- Spawn rates per biome
- Despawn rules
- Performance optimization (tick < 2ms per 100 mobs)
- Stress test (60 bots + 100 mobs)

### New Files
```
crates/mc_server/src/
├── mobs.rs         (Mob, MobKind, MobPool)
├── mob_ai.rs       (State machine, behavior)
├── mob_spawn.rs    (Spawning rules, biome)
└── mob_loot.rs     (Drops, loot tables)
```

### Integration Points
1. **Server Tick Loop** (`src/server.rs`)
   ```rust
   self.mobs.tick();  // Each tick
   self.spawn_mobs(); // Spawn rules
   ```

2. **Chunk Loading** (`src/chunk_view.rs`)
   - Spawn mobs when chunk loads
   - Despawn when unloaded

3. **Player Interaction** (`src/session.rs`)
   - Block break can hit mob
   - Attack damage + knockback

### Success Criteria
- Passive mobs spawn naturally in world
- Mobs move, graze, breed, die
- Mob drops appear on death
- 60-bot + 100 mobs: MSPT < 25ms, RSS < 6GB
- Simple ecosystem gameplay enabled

---

## Phase 5: Physics & Redstone (2-3 Months)

**Status:** Design phase  
**Goal:** Add block physics and basic redstone  
**Effort:** 4-6 weeks (1-2 developers)  
**New Module:** `crates/mc_server/src/physics.rs`

### Scope (MVP)
- Liquid flowing (water, lava)
- Falling sand/gravel
- Redstone dust state changes
- Simple logic gates (AND, OR, NOT via repeaters)
- **NOT:** Full redstone simulation, complex machines

### Architecture
```rust
pub enum BlockUpdate {
    Place { pos: BlockPos, state: BlockState },
    Break { pos: BlockPos },
    Tick { pos: BlockPos },
}

pub struct Physics {
    pending_updates: VecDeque<BlockUpdate>,
}

impl Physics {
    fn tick(&mut self) -> Vec<BlockUpdate> {
        // Process pending updates
        // Generate new updates (cascading)
        // Return updates to broadcast
    }
}
```

### Timeline
- Week 1-2: Architecture + liquid physics
- Week 2-3: Redstone dust propagation
- Week 3-4: Integration + performance tuning

### Success Criteria
- Water flows naturally
- Redstone dust shows correct power levels
- Simple machines work (piston doors, etc.)
- Performance: Physics tick < 5ms per world

---

## Phase 6: Horizontal Scaling (Design Stage)

**Status:** Future, requires architecture change  
**Goal:** Support multi-server setups with shared world  
**Effort:** 8-12 weeks (2 developers)  
**Components:** Redis state sync, world ownership, entity routing

### Design Challenges
1. **Exclusive World Ownership:** Only one server can write chunks
2. **Player Routing:** Route players to appropriate server
3. **Cross-server Communication:** Entity updates between servers
4. **Consistency:** Prevent divergent state

### Recommended Approach
- Use Redis for shared session state
- Allocate chunks → servers (hash-based)
- Route players by home chunk
- Sync via pub/sub for entity updates

### Not in Scope
- This would be a separate product ("HybridMC-RS Cluster")
- Current MVP is single-server only

---

## Phase 7: Advanced Features (Future)

### Potential Features
1. **Full Command API** (not just `/function`, `/say`, `/setblock`)
2. **Advancements** (Valence advancement system)
3. **Scoreboard** (Valence scoreboard system)
4. **Boss Bar** (Valence boss bar system)
5. **Custom Dimensions** (Nether, End support)
6. **Datapack Enhancements** (Full SNBT, complex selectors)
7. **Performance Optimizations** (Spatial hashing, async I/O)
8. **Mod Support** (Forge/Fabric compatibility)

### Decision: Keep as Future Work
- MVP complete with terrain + mobs
- These are quality-of-life improvements
- Can be added incrementally

---

## Development Timeline: Ideal Schedule

```
Sprint 1 (Weeks 1-2):        Phase 1 - Build System ✅
Sprint 2 (Weeks 3-4):        Phase 2 - Valence NBT
Sprint 3-6 (Weeks 5-18):     Phase 3 - Terrain Generation
Sprint 7-10 (Weeks 19-34):   Phase 4 - Passive Mobs
Sprint 11-14 (Weeks 35-50):  Phase 5 - Physics & Redstone

Release Timeline:
- v0.1.0 (Week 2):  MVP + build system
- v0.2.0 (Week 4):  Valence NBT + faster codec
- v0.3.0 (Week 18): Terrain generation
- v0.4.0 (Week 34): Passive mobs
- v0.5.0 (Week 50): Physics & redstone
- v1.0.0 (Week 60): Production-ready
```

---

## Resources per Phase

| Phase | Dev Time | Test Time | Review Time | Deployment |
|-------|----------|-----------|-------------|------------|
| 1 | 10 days | 2 days | 1 day | GitHub Release |
| 2 | 7 days | 1 day | 1 day | Merge to main |
| 3 | 20 days | 5 days | 2 days | Tag release |
| 4 | 25 days | 5 days | 2 days | Tag release |
| 5 | 30 days | 7 days | 3 days | Tag release |

---

## Quality Gates (All Phases)

Before merging each phase:

✅ **Code Quality**
- `cargo fmt --all -- --check` (passes)
- `cargo clippy --workspace --all-targets --all-features -- -D warnings` (passes)
- Code review (1 maintainer approval)

✅ **Testing**
- Unit tests: 100% pass
- Integration tests added for new feature
- Stress test (60 bots): MSPT < 20ms, RSS < 6GB

✅ **Documentation**
- Inline code comments for complex logic
- README updated with new feature
- API docs for public functions

✅ **Performance**
- No regression from baseline
- Benchmarks documented
- Profile with `cargo flamegraph` if >5% slower

---

## Risk Mitigation

| Risk | Phase | Mitigation |
|------|-------|-----------|
| Terrain gen too slow | 3 | Profile early, optimize per-chunk time |
| Mob AI CPU intensive | 4 | Tick limited (1 per entity per frame max) |
| Physics cascading updates | 5 | Queue-based, process limit per tick |
| Horizontal scaling too complex | 6 | Defer to v2.0, keep v1 single-server |

---

## Success Metrics (Final)

By end of Phase 5 (v0.5.0), HybridMC-RS should:

✅ Support 60 concurrent players  
✅ 20 TPS deterministic (MSPT < 20ms)  
✅ Memory 2GB standby → 6GB peak  
✅ Full vanilla terrain generation  
✅ Passive mob ecosystem  
✅ Basic physics/redstone  
✅ 300+ test coverage  
✅ Zero production bugs from stress tests  

---

## Communication

- **Weekly standup:** Monday 10am (async Slack updates)
- **Sprint review:** Every 2 weeks (Friday 4pm)
- **GitHub Issues:** Tracking for each phase
- **PRs:** Against main branch with phase labels

---

## Go / No-Go Checklist

### Before Phase 1 Release
- [ ] All tests pass
- [ ] Build script works on Windows/macOS/Linux
- [ ] Launcher binary <100MB
- [ ] GitHub Release created with pre-built binaries
- [ ] Download & quick-start verified by 2 developers

### Before Phase 2 Release
- [ ] NBT migration complete
- [ ] Performance benchmark shows 3x improvement
- [ ] All 210 tests pass with Valence
- [ ] Zero breaking changes

### Before Phase 3 Release
- [ ] Terrain generation working
- [ ] Vanilla client can join generated world
- [ ] <50ms per chunk generation
- [ ] 60-bot + terrain: MSPT < 20ms

### Before Phase 4 Release
- [ ] Mobs spawn and behave
- [ ] Mob AI doesn't consume >5% extra CPU
- [ ] 60-bot + 100 mobs: MSPT < 25ms

### Before Phase 5 Release
- [ ] Physics calculations working
- [ ] Redstone dust shows power
- [ ] Simple machines functional
- [ ] Physics tick <5ms

---

## Next Immediate Action

**After build system (Phase 1 complete):**

1. **Test Build System** (Day 1)
   - Build on Windows, macOS, Linux
   - Verify .exe works without Rust
   - Share with team

2. **Plan Phase 2** (Day 2-3)
   - Review Valence NBT API
   - Create migration checklist
   - Assign developer

3. **Start Phase 2** (Day 4)
   - Add Valence dependency
   - Migrate first file (mc_protocol/src/nbt.rs)
   - Run tests incrementally

**Target:** Phase 2 complete in 2 weeks

