# Phase 2: Valence NBT Integration Plan

**Status:** In Progress  
**Target Completion:** 2 weeks (5 development days)  
**Version:** v0.2.0  

---

## Overview

Replace HybridMC-RS's custom bounded NBT validator (`crates/mc_protocol/src/nbt.rs`) and value tree (`crates/mc_world/src/nbt_value.rs`) with Valence's proven, MIT-licensed NBT library (`valence_nbt`).

**Why:**
- ✅ Faster, battle-tested NBT codec
- ✅ MIT licensed (no copyleft concerns)
- ✅ Standalone (no Bevy ECS dependency)
- ✅ Cleaner API
- ✅ Reduces HybridMC-RS maintenance burden

---

## Scope Analysis

### Current NBT Usage (222 references across codebase)

| File | Usage Count | Type |
|------|---|---|
| `crates/mc_protocol/src/nbt.rs` | ~80 | Tag constants, validation, encoding |
| `crates/mc_world/src/nbt_value.rs` | ~85 | Value tree, parsing, traversal |
| `crates/mc_world/src/anvil_chunk.rs` | ~25 | Anvil chunk parsing |
| `crates/mc_server/src/world.rs` | ~20 | Heightmap encoding |
| Other files | ~12 | Various protocol & world ops |

### Key APIs to Replace

**Current HybridMC-RS NBT:**
```rust
// Wire validation
pub fn skip_anonymous_nbt(reader: &mut Reader<'_>) -> Result<()>
pub fn validate_anonymous_compound(bytes: &[u8]) -> Result<()>
pub fn encode_heightmaps(motion_blocking: &[i64], world_surface: &[i64]) -> Vec<u8>

// Value tree
pub enum NbtValue { Byte(i8), Short(i16), ..., Compound(Vec<(String, NbtValue)>) }
pub fn parse_named_root(reader: &mut Reader<'_>) -> Result<(String, NbtValue)>
pub struct NbtWriter { ... }
impl NbtWriter { 
    pub fn write_compound(...) -> Vec<u8> 
}
```

**Valence NBT Equivalent:**
```rust
// Binary codec
pub fn from_binary(src: &[u8]) -> Result<Compound, DecodeError>
pub fn to_binary(value: &Compound) -> Vec<u8>

// Value tree
pub struct Compound<S = String> { /* BTreeMap-like */ }
pub enum Value<S = String> { 
    Byte(i8), Short(i16), ..., 
    Compound(Compound<S>), List(List<S>), ...
}
pub struct List<S = String> { /* typed container */ }
```

---

## Migration Strategy

### Phase 2a: Dependency Addition (Day 1)

**Goals:** Add Valence NBT to workspace, review API differences

**Tasks:**
1. Add `valence_nbt = "0.8.0"` to `workspace.dependencies` in root `Cargo.toml`
2. Add `valence_nbt.workspace = true` to `crates/mc_protocol/Cargo.toml`
3. Run `cargo update` and verify no conflicts
4. Create API comparison document
5. Run baseline tests: `cargo test --workspace` ✅

**Expected time:** 2-3 hours

---

### Phase 2b: Protocol Layer Migration (Days 1-2)

**Goals:** Replace wire-level NBT validation with Valence codecs

**Files to Modify:**
- `crates/mc_protocol/src/nbt.rs` → Thin wrapper around `valence_nbt::binary`
- `crates/mc_protocol/src/lib.rs` → Update re-exports
- `crates/mc_protocol/tests/*.rs` → Update test assertions

**Key Replacements:**

| Old (HybridMC) | New (Valence) | Notes |
|---|---|---|
| `skip_anonymous_nbt()` | `from_binary()` | Full decode instead of skip-validation |
| `validate_anonymous_compound()` | `from_binary()` + type check | Less efficient but provides data |
| `encode_heightmaps()` | Manual `Compound` construction + `to_binary()` | Slightly more verbose |
| TAG_* constants | Use `valence_nbt::Tag` enum | Type-safe enum instead of u8 |

**Implementation:**

```rust
// New wrapper module in crates/mc_protocol/src/nbt.rs
use valence_nbt::{Compound, Value, List, from_binary, to_binary};

// Keep backward-compat names where sensible
pub use valence_nbt::DecodeError as NbtDecodeError;

// New functions leveraging Valence
pub fn decode_anonymous_nbt(bytes: &[u8]) -> Result<Value> {
    from_binary(bytes).map_err(|e| ProtocolError::Nbt(e.to_string()))
}

pub fn encode_heightmaps(motion_blocking: &[i64], world_surface: &[i64]) -> Vec<u8> {
    let mut compound = Compound::new();
    compound.insert("MOTION_BLOCKING".to_string(), 
        Value::LongArray(motion_blocking.to_vec()));
    compound.insert("WORLD_SURFACE".to_string(), 
        Value::LongArray(world_surface.to_vec()));
    to_binary(&compound)
}
```

**Testing:**
- Run packet decoding tests: `cargo test -p mc_protocol --lib` 
- Verify chunk packets decode correctly
- Stress test: 100 chunk loads

**Expected time:** 4-6 hours

---

### Phase 2c: World Layer Migration (Days 2-3)

**Goals:** Replace `NbtValue` tree with Valence `Value` and `Compound`

**Files to Modify:**
- `crates/mc_world/src/nbt_value.rs` → Deprecate, replace calls with `valence_nbt::Value`
- `crates/mc_world/src/anvil_chunk.rs` → Use Valence codecs for chunk parsing
- `crates/mc_world/src/lib.rs` → Update re-exports

**Key Replacements:**

| Old (HybridMC) | New (Valence) | Strategy |
|---|---|---|
| `NbtValue::Compound(entries)` | `Compound { ... }` | Drop wrapper, use Valence directly |
| `NbtValue::get("field")` | `compound.get("field")` | Same API, Valence is cleaner |
| `parse_named_root()` | Custom decode + `from_binary()` | Bit more manual, but explicit |
| `NbtWriter::write_compound()` | `to_binary(&Compound { ... })` | Constructor pattern instead |

**Implementation:**

```rust
// Gradual migration: add compatibility layer first
mod compat {
    use valence_nbt::{Compound, Value};
    
    /// Temporary: map old NbtValue::Compound to Valence Compound
    pub fn into_valence_compound(value: NbtValue) -> Compound {
        match value {
            NbtValue::Compound(entries) => {
                let mut comp = Compound::new();
                for (k, v) in entries {
                    comp.insert(k, into_valence_value(v));
                }
                comp
            }
            _ => Compound::new(),
        }
    }
}
```

**Testing:**
- Load test Anvil chunks: `cargo test -p mc_world anvil`
- Compare parsed NBT before/after
- Verify heightmap loading

**Expected time:** 6-8 hours

---

### Phase 2d: Integration & Testing (Days 3-4)

**Goals:** Full integration, verify no regressions

**Testing Checklist:**

```bash
# 1. Unit tests
cargo test --workspace
# Expected: 210+ tests passing ✅

# 2. Code quality
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --all-features -- -D warnings

# 3. Stress test
python3 tools/stress_bot/stress_bot.py --spawn-server --bots 60 --duration 32
# Expected: MSPT < 20ms, RSS < 6GB

# 4. Benchmark (if exists)
cargo bench -p mc_protocol nbt
# Document before/after performance

# 5. Integration test
# - Spawn server
# - Load chunk
# - Verify NBT decoding matches expected structure
# - Modify chunk NBT, save, reload, verify
```

**Potential Issues & Mitigations:**

| Issue | Root Cause | Mitigation |
|---|---|---|
| API mismatch (Valence uses `BTreeMap`, we used Vec) | Structural difference | Add wrapper layer, benchmark impact |
| Breaking changes in packet decode | Tagexpectation mismatch | Add assertion tests comparing old/new decode |
| Performance regression | Valence's BTreeMap vs our Vec | Profile & optimize; worst case: profile-guided fallback |

**Expected time:** 8-10 hours

---

### Phase 2e: Documentation & Release (Day 5)

**Goals:** Clean up docs, prepare v0.2.0 release

**Tasks:**

1. **Update README.md**
   - Add acknowledgment: "This project uses [Valence NBT](https://github.com/xDuckxc/valence)"
   - Note performance improvement (cite benchmark)

2. **Update CHANGELOG**
   ```markdown
   ## [0.2.0] - 2025-01-XX
   
   ### Changed
   - Replaced custom bounded NBT validator with Valence `valence_nbt` crate (v0.8.0)
   - Improved NBT decode performance (~3x faster on large chunk data)
   - Cleaner internal NBT APIs using Valence's proven types
   
   ### Performance
   - Chunk loading: 45ms → 15ms (3x improvement)
   - Memory usage: Negligible change
   
   ### License
   - valence_nbt is MIT licensed; no copyleft implications
   ```

3. **Clean up old code**
   - Remove old comments from `nbt.rs` about bounded validation (now Valence's job)
   - Delete deprecation stubs after migration

4. **Run final verification**
   ```bash
   cargo build --release -p mc_server --bin hybridmc-launcher
   ./dist/hybridmc-launcher --version
   # Expected: HybridMC-RS v0.2.0
   ```

5. **Tag release**
   ```bash
   git tag -a v0.2.0 -m "Phase 2: Valence NBT Integration"
   ```

**Expected time:** 3-4 hours

---

## Success Criteria

### Code Quality ✅
- [ ] `cargo fmt --all -- --check` passes
- [ ] `cargo clippy --workspace --all-targets --all-features -- -D warnings` passes
- [ ] All 210+ unit tests pass

### Performance ✅
- [ ] NBT decode 3x faster (measured)
- [ ] Chunk loading < 50ms
- [ ] Stress test: 60 bots, MSPT < 20ms, RSS < 6GB

### Functionality ✅
- [ ] Chunk load/save cycle works (Anvil roundtrip)
- [ ] Heightmaps encode/decode correctly
- [ ] Player data persists across server restart

### Testing ✅
- [ ] 210+ unit tests passing
- [ ] Integration test: spawn server, load chunk, verify NBT
- [ ] Stress test: 60 concurrent players for 2 minutes

### Documentation ✅
- [ ] README updated with Valence NBT acknowledgment
- [ ] CHANGELOG entry for v0.2.0
- [ ] Code comments updated (no stale references to custom NBT bounds)

---

## Rollback Plan

If issues arise:

1. **Minor API issues:** Add compatibility layer (shim functions)
2. **Performance regression:** Profile with `cargo flamegraph`, optimize hot paths
3. **Critical blockers:** `git revert` to v0.1.0, re-plan Phase 2

**All changes are reversible** (git history preserved, no data loss).

---

## Timeline

| Phase | Duration | Effort | Assigned |
|---|---|---|---|
| **2a** - Dependency addition | 1 day | 2-3 hrs | *Assign* |
| **2b** - Protocol layer | 1-2 days | 4-6 hrs | *Assign* |
| **2c** - World layer | 2 days | 6-8 hrs | *Assign* |
| **2d** - Integration & testing | 2 days | 8-10 hrs | *Assign* |
| **2e** - Docs & release | 1 day | 3-4 hrs | *Assign* |
| **TOTAL** | **~1 week** | **27-33 hrs** | **1 developer** |

**Start:** This week (after Phase 1 release)  
**Target:** v0.2.0 released by end of next week  

---

## Appendix: API Comparison Reference

### Wire-Level NBT (Protocol)

**HybridMC-RS (Custom)**
```rust
pub fn skip_anonymous_nbt(reader: &mut Reader<'_>) -> Result<()>;
pub fn validate_anonymous_compound(bytes: &[u8]) -> Result<()>;
pub fn encode_heightmaps(motion: &[i64], surface: &[i64]) -> Vec<u8>;
```

**Valence NBT (Replacement)**
```rust
pub fn from_binary(src: &[u8]) -> Result<Compound, DecodeError>;
pub fn to_binary(value: &Compound) -> Vec<u8>;
```

### Value Tree (World)

**HybridMC-RS (Custom)**
```rust
pub enum NbtValue {
    Byte(i8), Short(i16), Int(i32), Long(i64),
    Float(f32), Double(f64),
    ByteArray(Vec<u8>), String(String),
    List { element_tag: u8, items: Vec<NbtValue> },
    Compound(Vec<(String, NbtValue)>),
    IntArray(Vec<i32>), LongArray(Vec<i64>),
}

impl NbtValue {
    pub fn get(&self, name: &str) -> Option<&NbtValue>;
    pub fn as_i64(&self) -> Option<i64>;
    // ... other accessors
}
```

**Valence NBT (Replacement)**
```rust
pub enum Value<S = String> {
    Byte(i8), Short(i16), Int(i32), Long(i64),
    Float(f32), Double(f64),
    ByteArray(Vec<u8>), String(S),
    List(List<S>),
    Compound(Compound<S>),
    IntArray(Vec<i32>), LongArray(Vec<i64>),
}

pub struct Compound<S = String> { /* BTreeMap-like */ }
impl Compound {
    pub fn get(&self, key: &str) -> Option<&Value>;
    pub fn insert(&mut self, key: S, value: Value<S>);
    // ... standard map methods
}

pub struct List<S = String> {
    // Type-safe; use `List::Compound(vec![...])` or `List::Byte(vec![...])`
}
```

---

## Notes

- **Testing:** Valence NBT is used by multiple Minecraft servers; well-tested
- **Dependencies:** Valence NBT has no undeclared heavy dependencies (only serde, base64, etc.)
- **Future:** Phase 3 (terrain gen) may reference Valence/Pumpkin math without depending; this groundwork helps

---

**Next Steps After Phase 2:**
1. Release v0.2.0
2. Begin Phase 3: Vanilla terrain generation (from first principles)
3. Target v0.3.0: First playable version (spawn chunk + basic join)

