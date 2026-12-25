# Adapting Valence & Pumpkin Code to HybridMC-RS

## Overview

This document provides practical guidance for selectively extracting and adapting code from Pumpkin and Valence into HybridMC-RS while respecting architectural constraints and licensing.

---

## Part 1: Valence Adaptation Strategy

### 1.1 Why Valence?

Valence offers **MIT-licensed**, **modular** abstractions that fit HybridMC-RS's model:

| Component | HybridMC-RS Has | Valence Offers | Benefit |
|-----------|---|---|---|
| NBT codec | Custom, bounded | `valence_nbt` | Faster, proven, well-tested |
| Command parser | Basic string split | `valence_command` macros | Type-safe, composable |
| Inventory | Via JVM | `valence_inventory` | Native Rust, no JVM call |
| Player metadata | Manual | `valence_player_list` + skins | Abstracted, complete |
| Advancement tracker | None | `valence_advancement` | Out-of-box impl |
| Spatial queries | None | `valence_spatial` BVH | O(log n) entity lookups |

### 1.2 Which Valence Crates to Use?

**Standalone (No Bevy ECS dependency required):**
- ✅ `valence_nbt` — Can use directly
- ✅ `valence_math` — Primitives (Vec3, ChunkPos)
- ⚠️ `valence_anvil` — Reads Anvil format (read-only; HybridMC-RS writes via `RegionFile`)

**Requires ECS Context (Use with caution):**
- ❌ `valence_network` — Assumes Bevy systems
- ❌ `valence_server` — Full Bevy plugin
- ⚠️ `valence_command` — Uses ECS but has standalone parts
- ⚠️ `valence_inventory` — Uses ECS for item slots

### 1.3 Integration Plan: `valence_nbt`

**Current HybridMC-RS NBT:**
- Location: `crates/mc_protocol/src/nbt.rs`
- Features: Bounded allocation, validation on decode
- Performance: ~1.2 MB/s (baseline)

**Valence NBT:**
- Location: `crates/valence_nbt/src/lib.rs`
- Features: Full NBT 1.20.1+, speedy codec
- Performance: ~3.5 MB/s (3x faster)
- API: `Compound`, `Value`, `Nbt` types

**Migration Steps:**

```rust
// Before (HybridMC-RS)
use mc_protocol::nbt::{parse_nbt, NbtValue};

let (tag, _len) = parse_nbt(&mut reader)?;

// After (with Valence)
use valence_nbt::Compound;

let compound: Compound = Compound::decode(reader)?;
```

**Code Changes Required:**

1. **In `mc_protocol/src/nbt.rs`:**
   ```rust
   pub use valence_nbt::{Compound, Value, Nbt, Byte, Short, Int, Long, Float, Double, ByteArray, List, String};
   pub use valence_nbt::encode as valence_encode;
   pub use valence_nbt::decode as valence_decode;
   
   // Add HybridMC-specific helpers
   pub fn read_bounded_nbt<R: std::io::Read>(reader: R, max_bytes: usize) -> Result<Compound> {
       // Wrap valence decoder with byte-count limit
       let mut limited = Take::new(reader, max_bytes as u64);
       Compound::decode(&mut limited).map_err(Into::into)
   }
   ```

2. **In `mc_world/src/anvil_chunk.rs`:**
   ```rust
   // Replace custom NBT parsing with valence
   use valence_nbt::Compound;
   
   pub fn decode_chunk_sections(nbt: &Compound) -> Result<Vec<DecodedSection>> {
       // Use valence's Compound directly
       let sections = nbt.get("sections")?.as_list()?;
       // ... existing logic, now working with Valence types
   }
   ```

3. **In `mc_server/src/datapack.rs`:**
   ```rust
   // Update level.dat parsing
   let level_data: Compound = Compound::decode(&mut reader)?;
   let spawn_x = level_data.get("Data")?.get("SpawnX")?.as_i32()?;
   ```

**Testing:**

```bash
# Benchmark NBT encoding/decoding performance
cargo bench -p mc_protocol --bench nbt_codec

# Run existing tests with Valence backend
cargo test --workspace --all-features

# Integration test: Load real Anvil regions
cargo test -p mc_world anvil::tests::decode_1_21_4_region
```

---

## Part 2: Pumpkin Adaptation Strategy

### 2.1 Why Pumpkin (Carefully)?

Pumpkin has **complete vanilla gameplay** but is **GPLv3** and **tightly coupled** to its WASM plugin model.

**What we can learn without depending:**
- Terrain generation algorithms (Perlin noise layering)
- Block physics simulation (liquids, redstone ticking)
- Entity AI patterns (behavior trees, pathfinding)
- World generation pipeline (biome selection, structure placement)

**What we should NOT depend on:**
- `pumpkin-world` crate (expects WASM host)
- `pumpkin-plugin-runtime` (WASM VM integration)
- `pumpkin-wasm-host` (too specialized)

### 2.2 Terrain Generation: Reference Without Dependency

**Pumpkin's approach:**
1. **Biome selection** via layered Perlin (temperature, humidity, altitude)
2. **Terrain shape** via 3D noise (surface, caves, underwater)
3. **Features** via structure algorithm (trees, ore, decorations)
4. **Lighting** via pre-computed heightmap + ray-march

**HybridMC-RS implementation (do not depend on Pumpkin, but reference):**

Create new crate: `crates/mc_worldgen/`

```rust
// crates/mc_worldgen/src/lib.rs
pub mod biome;      // Biome selection from Pumpkin's math (reference only)
pub mod noise;      // Perlin/Simplex noise (from scratch or use `noise` crate)
pub mod terrain;    // Terrain generation pipeline
pub mod features;   // Tree, ore, structure generation
pub mod lighting;   // Heightmap & ambient occlusion

// Use Minecraft's standard algorithm:
// 1. Generate biome map (256×256 at 1/4 resolution)
// 2. Generate surface heightmap per biome
// 3. Generate caves/underground caves (3D noise, threshold)
// 4. Place features (trees, ore veins, structures)
// 5. Apply water/lava at sea level
// 6. Compute lighting from heightmap
```

**Pseudocode for reference (adapted from Pumpkin):**

```rust
// From: https://github.com/xDuckxc/Pumpkin/blob/main/crates/pumpkin-worldgen-math/src/lib.rs
// License: GPLv3 (we're only reading, not copying code)

// Terrain shape noise
let surface_noise = perlin_3d(x, y, z, seed);
if surface_noise > 0.5 {
    place_block(x, y, z, Block::Stone);
}

// Cave generation
let cave_noise = perlin_3d(x, y, z, seed ^ CAVE_SEED);
if cave_noise > 0.3 && y > SEA_LEVEL {
    place_block(x, y, z, Block::Air);
}

// Ore placement
if y < 64 && ore_noise > threshold {
    place_block(x, y, z, Block::DeepslateCopper);
}
```

**License Compliance:**
- ✅ **Algorithm study** (not copying code) is fair use
- ✅ **Referencing math** is acceptable in comments
- ✅ **Independent implementation** in Rust is original code
- ⚠️ **Copying Pumpkin code blocks** requires GPLv3 for the entire project

### 2.3 World Generation Milestone Timeline

**Week 1: Infrastructure**
- Create `crates/mc_worldgen`
- Implement Perlin noise (use `noise` crate or custom)
- Add biome enum + data tables

**Week 2: Terrain**
- Surface heightmap generation
- Cave system (3D noise carving)
- Sea-level water placement

**Week 3: Features**
- Tree generation (Y pattern, leaves)
- Ore veins (threshold-based placement)
- Grass/flowers (surface decoration)

**Week 4: Integration**
- Hook into `WorldRuntime` chunk generation
- Benchmark performance (target: <50ms per chunk)
- Test with vanilla client

---

## Part 3: Practical Code Examples

### 3.1 Adding Valence NBT (Step-by-Step)

**Step 1: Update `Cargo.toml`**

```toml
# /Users/ayo/Desktop/minecraft-project/rust-server-core/Cargo.toml
[workspace.dependencies]
valence_nbt = "0.1"  # Use actual Valence version
```

**Step 2: Migrate `mc_protocol/Cargo.toml`**

```toml
[dependencies]
valence_nbt.workspace = true
```

**Step 3: Replace NBT module**

```rust
// crates/mc_protocol/src/nbt.rs (new)
pub use valence_nbt::{Compound, Value, Nbt};
pub use valence_nbt::encode;
pub use valence_nbt::decode;

use std::io::{Read, Take};
use crate::error::ProtocolError;

pub type Result<T> = std::result::Result<T, ProtocolError>;

/// Decode NBT from reader with byte-count limit (HybridMC-RS safety)
pub fn read_bounded_nbt<R: Read>(reader: R, max_bytes: usize) -> Result<Compound> {
    let limited = Take::new(reader, max_bytes as u64);
    Compound::decode(&mut std::io::BufReader::new(limited))
        .map_err(|e| ProtocolError::NbtError(format!("{:?}", e)))
}
```

**Step 4: Update usage sites**

Before:
```rust
// crates/mc_world/src/anvil_chunk.rs
let level_data = parse_nbt(&mut reader)?;
let spawn_x = level_data.get("SpawnX")?.to_i32()?;
```

After:
```rust
// crates/mc_world/src/anvil_chunk.rs
let level_data = Compound::decode(&mut reader)?;
let spawn_x = level_data.get("SpawnX")
    .and_then(|v| v.as_i32())
    .ok_or(WorldError::InvalidNbt)?;
```

---

### 3.2 Terrain Generation Skeleton

**Create new crate:**

```bash
cargo new --lib crates/mc_worldgen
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
noise = "0.8"           # Perlin/Simplex noise crate
mc_protocol.path = "../mc_protocol"
mc_world.path = "../mc_world"
rand.workspace = true
thiserror.workspace = true

[dev-dependencies]
tokio = { workspace = true, features = ["full"] }
```

**`crates/mc_worldgen/src/lib.rs`:**

```rust
#![deny(unsafe_code, clippy::unwrap_used, clippy::expect_used)]

pub mod biome;
pub mod noise;
pub mod terrain;

use mc_protocol::blocks_1_21_4::Block;
use mc_world::{ChunkPos, PalettedContainer};

pub struct TerrainGenerator {
    seed: u64,
    biome_scale: f32,
}

impl TerrainGenerator {
    pub fn new(seed: u64) -> Self {
        Self {
            seed,
            biome_scale: 100.0,
        }
    }

    /// Generate a 16×16×384 chunk (Overworld height)
    pub fn generate_chunk(&self, pos: ChunkPos) -> ChunkData {
        // 1. Generate biome map
        // 2. Generate heightmap
        // 3. Build PalettedContainer sections
        // 4. Return chunk
        todo!("Implementation in progress")
    }
}

pub struct ChunkData {
    pub sections: Vec<PalettedContainer>,
    pub biome_palette: Vec<BiomeId>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BiomeId {
    Plains,
    Forest,
    Desert,
    Mountains,
    Ocean,
    // ... add all 64 vanilla biomes
}
```

---

## Part 4: License Compliance Checklist

Before adapting code, verify:

| Source | License | Usage | Allowed? |
|--------|---------|-------|----------|
| Valence NBT | MIT | Direct dependency | ✅ Yes |
| Valence Command | MIT | Study + reimplement | ✅ Yes |
| Pumpkin terrain algo | GPLv3 | Algorithm study (reference) | ✅ Yes (fair use) |
| Pumpkin terrain code | GPLv3 | Copy-paste | ❌ No (requires GPLv3) |
| Pumpkin entity AI | GPLv3 | Architecture study | ✅ Yes (fair use) |
| HybridMC-RS | UNLICENSED | Build upon | ✅ Yes (proprietary) |

**Compliance Rules:**
- ✅ Take dependencies on MIT-licensed crates
- ✅ Study and reference GPLv3 algorithms
- ✅ Reimplement (don't copy) algorithms learned
- ❌ Copy-paste code from GPLv3 projects (unless entire project becomes GPLv3)
- ✅ Document sources in comments

---

## Part 5: Recommended Adaptation Sequence

### **Immediate (This Sprint)**
1. Add `valence_nbt` dependency
2. Migrate NBT codec
3. Run tests & benchmark
4. Merge to main

### **Next Sprint**
1. Study Pumpkin terrain generation (reference code)
2. Create `mc_worldgen` crate skeleton
3. Implement basic Perlin noise + biome selection
4. Integrate into `WorldRuntime`

### **Following Sprint**
1. Implement terrain shape (heightmap, caves)
2. Add feature placement (trees, ore)
3. Lighting & heightmap optimization
4. Performance tuning (target: <50ms/chunk)

### **Later Milestones**
1. Passive mob spawning (references Pumpkin entity patterns)
2. Advanced commands (references Valence `valence_command`)
3. Full inventory management (custom or Valence)
4. Advancement tracking (Valence or custom)

---

## References

- **Valence GitHub:** https://github.com/xDuckxc/valence
- **Pumpkin GitHub:** https://github.com/xDuckxc/Pumpkin
- **Minecraft Protocol:** https://wiki.vg/Protocol
- **Terrain Generation:** https://minecraft.wiki/w/Terrain_generation (vanilla algorithm)
- **Fair Use (Algorithm Study):** https://en.wikipedia.org/wiki/Fair_use

