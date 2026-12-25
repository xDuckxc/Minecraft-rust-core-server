# Phase 3: Vanilla Minecraft Terrain Generation

**Status:** 🚀 Starting  
**Timeline:** 6 weeks (can work in parallel with Phase 2)  
**Goal:** Implement Minecraft 1.21.4 vanilla terrain generation from scratch

## Overview

Phase 3 implements Minecraft's terrain generation pipeline to generate procedurally-generated chunks. This enables exploration and survival gameplay.

### What We're Building

**Input:** Chunk position (x, z)  
**Output:** Complete 16×16×24-section chunk with:
- Block palette (grass, stone, dirt, etc.)
- Heightmap (motion blocking, world surface)
- Biome data (determines appearance)

**No External Dependencies:** Pure implementation using only standard math.

## Architecture

```
Chunk Generation Pipeline:
┌─────────────────────────────────────────────────────────┐
│ ChunkGenerator::generate(x, z) -> Chunk                 │
├─────────────────────────────────────────────────────────┤
│                                                          │
│  1. Noise Generation (Perlin 3D)                        │
│     ├─ Surface height noise                             │
│     ├─ Terrain erosion noise                            │
│     └─ Cave noise                                       │
│                                                          │
│  2. Biome Assignment                                    │
│     ├─ Temperature noise (tropical to tundra)           │
│     ├─ Humidity noise (arid to humid)                   │
│     └─ Select biome from temperature × humidity        │
│                                                          │
│  3. Surface Generation                                  │
│     ├─ Place stone base (Y: -64 to bedrock)            │
│     ├─ Place dirt layer (Y: surface-3 to surface)      │
│     ├─ Place grass top (Y: surface)                    │
│     └─ Place water (Y: 63, oceans and lakes)           │
│                                                          │
│  4. Feature Generation                                  │
│     ├─ Ore generation (coal, iron, gold, etc.)         │
│     ├─ Mineral generation (diamonds, lapis, etc.)      │
│     ├─ Gravel & dirt blobs                             │
│     └─ Caves (perlin noise erosion)                    │
│                                                          │
│  5. Decoration                                          │
│     ├─ Trees (oak, birch, spruce)                      │
│     ├─ Grass/tall grass                                │
│     └─ Flowers                                          │
│                                                          │
│  6. Chunk Encoding                                      │
│     ├─ Paletted containers per section                │
│     └─ Heightmap encoding                              │
│                                                          │
└─────────────────────────────────────────────────────────┘
```

## Implementation Phases

### Phase 3.1: Noise Layer (Weeks 1-2)
**Output:** Properly seeded random noise for deterministic generation

**Components:**
1. **SeededRandom**
   - Input: seed (u64)
   - Methods: next_int(), next_float(), next_long()
   - Used by: All noise generators

2. **Perlin Noise (3D Simplex)**
   - Input: (x, y, z, scale, octaves)
   - Output: Noise value [-1.0, 1.0]
   - Methods:
     - `at(x, y, z) -> f64`
     - `at_octaves(x, y, z, octaves) -> f64` (summed)
   - Used by: Terrain height, erosion, caves

3. **Noise Accumulator**
   - Combine multiple octaves (fractal Brownian motion)
   - Lacunarity: 2.0 (frequency doubles per octave)
   - Persistence: 0.5 (amplitude halves per octave)

**Tests:**
- Noise is deterministic (same seed → same output)
- Noise range is [-1, 1] after normalization
- Octaves properly blend
- Performance: generate 100 chunks/sec in single-threaded

**Reference:** Pumpkin/Valence math without direct dependency

### Phase 3.2: Biome Selection (Weeks 2-3)
**Output:** Biome assigned to each block position

**Biomes (8 vanilla types):**
```
Temperature/Humidity Matrix:
            Arid  Normal  Humid
Warm    →  Desert  Savanna  Jungle
Temperate → Plains  Forest   Swamp
Cold    →  Tundra  Taiga   Forest
```

**Implementation:**
1. **Temperature Noise** - Determine warm/temperate/cold
2. **Humidity Noise** - Determine arid/normal/humid
3. **Biome Lookup** - Select biome from 2D table
4. **Properties** - Surface material, spawn rules per biome

**Biome Properties:**
```rust
struct Biome {
    name: &'static str,
    surface_block: BlockState,     // grass, sand, mycelium, etc.
    subsurface_block: BlockState,   // dirt, red sand, podzol, etc.
    top_height: i32,                // how many blocks of top material
    subsurface_height: i32,         // how many blocks below top
}
```

**Tests:**
- Biomes form coherent regions (not noisy/scattered)
- Biome transitions smooth
- Correct material per biome (deserts = sand, etc.)

### Phase 3.3: Surface Generation (Weeks 3-4)
**Output:** Terrain surface with correct block types

**Algorithm:**
1. For each (x, z) in chunk:
   - Get biome from noise
   - Get surface height from noise
   - Fill Y: -64 to surface-3 with stone
   - Fill Y: surface-3 to surface-1 with subsurface (dirt)
   - Place Y: surface with surface block (grass)
   - If Y > 62: place water at Y=62

**Block Logic:**
```
For each column (x, z):
  height = noise.perlin(x/4.0, 0, z/4.0) * 32 + 64  // typical terrain 32-96
  biome = get_biome(x, z)
  
  For y = -64 to height:
    if y < height - 3:
      block = STONE
    elif y < height:
      block = biome.subsurface  // usually DIRT
    else:
      block = biome.surface     // GRASS, SAND, etc.
  
  For y = height+1 to 62:
    if y <= 62:
      block = WATER
```

**Tests:**
- Terrain is continuous (no holes)
- Biome materials correct
- Heightmap matches Y-values
- Water fills oceans to Y=62

### Phase 3.4: Ore & Mineral Generation (Weeks 4-5)
**Output:** Ore distributed through stone

**Ores (vanilla 1.21.4):**
- Coal (Y: -64 to 136, common)
- Iron (Y: -64 to 72, uncommon)
- Gold (Y: -64 to 32, rare)
- Diamonds (Y: -64 to 16, very rare)
- Lapis (Y: -64 to 32, rare)
- Redstone (Y: -64 to 16, rare)
- Copper (Y: -64 to 112, uncommon)

**Algorithm (Blob Generation):**
```
For each ore type:
  For each chunk:
    For each vein attempt (e.g., 20 attempts per chunk):
      random_x = chunk_x + random(0, 15)
      random_y = random(-64, 136)
      random_z = chunk_z + random(0, 15)
      
      blob_size = ore_config.size (e.g., 8-10 blocks)
      fill_sphere_around(x, y, z, blob_size, ore_block)
```

**Deterministic:** Seeded by chunk position, so same chunk always has same ores

**Tests:**
- Ore distribution matches vanilla rates
- Ores in correct Y-ranges
- No ores in bedrock or ocean
- Deterministic per seed

### Phase 3.5: Cave Generation (Weeks 5-6)
**Output:** Caves eroded from stone

**Algorithm (Perlin Erosion):**
```
cave_noise = perlin_3d(x, y, z, scale=0.05)
If cave_noise > 0.5:
  Replace stone with air at this position
```

**Parameters:**
- Scale: 0.05 (10x smaller = larger caves)
- Threshold: 0.5 (what % of space is carved)
- Y-range: -64 to 100

**Advanced (optional):**
- Lava at Y < 10
- Ore veins in cave walls (more ore near lava)

**Tests:**
- Caves are connected and large
- Reasonable ore distribution inside caves
- No caves above Y=100 or below Y=-64

### Phase 3.6: Decoration & Integration (Week 6)
**Output:** Trees, vegetation, final chunk

**Trees:**
- Oak (temperate biomes, 1-2 per chunk)
- Birch (temperate biomes)
- Spruce (cold biomes)
- Jungle (jungle biome)

**Simple Algorithm:**
```
tree_positions = find_valid_ground(chunk)
for each position:
  if random < tree_chance:
    place_tree_structure(x, y, z)
```

**Integration:**
- Chunk encoding with PalettedContainer
- Heightmap calculation
- Register chunk in ChunkCache
- Send to players on first load

## Module Organization

```
crates/mc_world/src/
├─ terrain/                 (NEW)
│  ├─ mod.rs               (exports)
│  ├─ seeded_random.rs     (SeededRandom)
│  ├─ noise.rs             (Perlin3D)
│  ├─ biome.rs             (Biome types & lookup)
│  ├─ surface.rs           (Surface terrain)
│  ├─ ore.rs               (Ore generation)
│  ├─ cave.rs              (Cave generation)
│  ├─ decoration.rs        (Trees, vegetation)
│  └─ generator.rs         (ChunkGenerator coordinator)
├─ lib.rs                  (export terrain module)
└─ ... (existing files)
```

## Interface Design

```rust
// User-facing API
pub struct ChunkGenerator {
    seed: u64,
}

impl ChunkGenerator {
    pub fn new(seed: u64) -> Self { ... }
    
    pub fn generate(&self, x: i32, z: i32) -> Chunk {
        // Returns complete chunk with all blocks
    }
}

// Usage:
let gen = ChunkGenerator::new(12345);
let chunk = gen.generate(0, 0);
cache.insert(chunk);
```

## Testing Strategy

### Unit Tests
- Noise generation determinism
- Biome assignment correctness
- Ore distribution rates
- Block placement logic

### Integration Tests
- Full chunk generation
- Chunk consistency (adjacent chunks align)
- Performance: generate 100 chunks/sec

### Visual Tests
- Render chunks and verify terrain looks correct
- Check for obvious artifacts (floating blocks, etc.)

## Success Criteria

✅ Chunk generation works deterministically  
✅ Terrain looks reasonable (not random noise)  
✅ Performance: 50+ chunks/sec in single-threaded  
✅ All existing tests still pass  
✅ 100+ new tests for terrain generation  
✅ Documentation complete

## Dependencies

**None added.** Uses only:
- `std::` (Random, math)
- Existing `mc_world` modules (PalettedContainer, etc.)
- Existing block definitions from `mc_protocol`

## Next Steps After Phase 3

**Phase 4:** Passive mobs (sheep, cows, etc.) can spawn in generated terrain  
**Phase 5:** Physics (water flowing) uses terrain  

## References

- Minecraft Wiki: Terrain Generation
- Pumpkin project (terrain math, no dependency)
- Valence project (optional implementation patterns)
- Not using external noise library: pure implementation
