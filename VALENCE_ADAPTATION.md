# Valence Study & Adaptation Notes

Reference fork studied: [`xDuckxc/valence`](https://github.com/xDuckxc/valence) (fork of
[`valence-rs/valence`](https://github.com/valence-rs/valence), MIT license; main
commit `c4177cab47ae109c848a431756d5d7c0207c05ed`, targeting Minecraft 1.20.1 /
protocol 763). HybridMC-RS targets Minecraft 1.21.4 / protocol 769 and keeps its
own protocol codecs, Tokio tick loop and `PalettedContainer`; Valence was used
as a design reference, not as a dependency. All code written from these ideas
is our own implementation constrained by `Rules.md` (no `unsafe`, no
`.unwrap()`/`.expect()`/indexing in protocol/server code, bounded allocations,
no blocking I/O on the tick loop).

## What was studied

- `valence_server/src/chunk_view.rs` and `valence_generated/build/chunk_view.rs`
  — circular chunk view, distance ordering, `contains`, `diff`, large view
  distances.
- `valence_server/src/spawn.rs`, `teleport.rs`, `client.rs` — join ordering,
  deferring position/spawn until chunks are visible, view-distance changes,
  chunk batch framing and per-client unload behavior.
- `valence_generated` block pipeline (`build/block.rs` + generated block state
  lookups) and `prismarine-block`'s mixed-radix state formula — block state
  properties and global state ids.
- `valence_nbt` — named-root NBT, Java modified UTF-8 (CESU-8) string handling,
  bounded decoding.
- `valence_network` — `set_nodelay(true)` and connection admission control
  (already present or implemented independently in our accept loop), legacy
  ping handling, packet framing/timeouts.

## Adaptations landed in HybridMC-RS

| Valence idea | HybridMC-RS implementation |
| :--- | :--- |
| Circular `ChunkView` with `contains`/`diff` | `crates/mc_server/src/chunk_view.rs`: value-type view sorted by `(distance², dz, dx)`, radius clamped to `0..=32`, streaming radius capped at `MAX_STREAMING_RADIUS = 4` by the tick loop. Unit tested. |
| Incremental streaming + unloading | `crates/mc_server/src/server.rs` keeps per-player `ClientChunks { view, sent_view_distance, initial_batch_done, teleported, spawn, sent, pending }`. Moving chunks sends `UpdateViewPosition`, unloads chunks outside the new circle with `UnloadChunk` (`0x22`), retains/cancels pending jobs and streams new chunks in bounded batches. |
| View-distance changes from Play state | `session.rs` handles Play-state `ClientSettings`; `effective_view_distance` clamps to `2..=32`; the tick loop emits `UpdateViewDistance` and unloads chunks outside the smaller circle. |
| Chunk batch framing after filtering | The blocking chunk worker returns per-position `MapChunk` payloads only; the tick loop drops stale/duplicate/cancelled positions against the current view and then emits `ChunkBatchStart`/`ChunkBatchFinished`. |
| Position + spawn only after initial chunks | Play join sends `Login`, `Difficulty`, `PlayerAbilities`, `UpdateViewPosition`, `HeldItemSlot`, then the initial 3x3 chunk batch; `SpawnPosition` and the `PlayerPosition` teleport are deferred until that batch is delivered. |
| Generated block-state property model | `crates/mc_protocol/src/block_properties_1_21_4.rs` (generated from `minecraft-data` 1.21.4 `blocks.json`): property metadata for every block, mixed-radix `state_id` formula, `parse_block_state("minecraft:oak_stairs[facing=east,half=top,...]")` and `block_state_values` decoding, with round-trip tests. Used by `/function setblock` and Anvil palette conversion. |
| Modified UTF-8 NBT strings | `crates/mc_world/src/nbt_value.rs`: `decode_modified_utf8` (NUL as `C0 80`, CESU-8 surrogate pairs, rejects raw NUL/overlong/4-byte/unpaired surrogates) and bounded `NbtWriter` string/name encoding. |
| Spawn from world data | `WorldRuntime::with_world_dir` reads `level.dat` (`read_level_spawn`) for spawn coordinates/chunk, and `load_chunk_from_disk` loads existing Anvil region chunks (`r.X.Z.mca`) with property-aware palettes. |
| Datapack gameplay + hot reload | `crates/mc_server/src/datapack.rs` loads folder/zip packs under `world/datapacks` (bounded, traversal-safe): `.mcfunction` files, block tag JSON. `/reload` runs on `spawn_blocking` and swaps `DatapackState` through a bounded channel; the tick loop broadcasts Play-state tags using id `0x7f` (separate from configuration `0x0d`). `/function`, `/say`, property-aware `setblock`, nested function calls and `/help` run in Play. |
| `set_nodelay` | Already set in the accept loop (`crates/mc_server/src/server.rs`). |

## Studied but not ported

- **Bevy ECS / system scheduling** — HybridMC-RS keeps its deterministic Tokio
  20 TPS tick loop and `Session` state machine; replacing it would break the
  existing performance/standby/throttle guarantees.
- **Pre-generated `CHUNK_VIEW_LUT` + `EXTRA_VIEW_RADIUS = 2`** — unnecessary at
  our streaming cap of 4; the view computes offsets directly and deterministically.
- **Legacy pre-1.7 server-list ping (`0xFE`)** — not needed for a 1.21.4
  server; modern status ping is fully supported. (Can be added later at accept
  time following `valence_network/src/legacy_ping.rs`.)
- **Brigadier-style command graph / `DeclareCommands`**, adventure text
  components, SNBT parser, scoreboard/storage/loot datapack registries — noted
  as future work in `README.md` §5 and `TODO.md`.
- **Valence's proxy/velocity forwarding modes** — out of scope for the current
  single-replica server.

## Verification

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --all-features -- -D warnings
cargo test --workspace --all-targets --all-features   # 217 tests
cargo test --workspace --all-targets                  # 210 tests (default features)
```

Additional tests added for the adaptation:

- `mc_server::chunk_view::tests::*` — view membership, ordering, diff and clamp.
- `mc_protocol::block_properties_1_21_4::tests::*` — table integrity, default
  state round trips for every block, oak_stairs parse/encode across all states,
  invalid specs rejected.
- `mc_world::nbt_value::tests::*` — modified UTF-8 decode/encode and malformed
  sequence rejection.
- `mc_world::anvil_chunk::tests::non_default_block_state_properties_round_trip_anvil`
  and `mc_server::world::tests::anvil_chunk_load_resolves_property_states`.
- `protocol_flow::chunk_view_streams_unloads_and_tracks_view_distance_changes`,
  `anvil_level_spawn_and_region_chunks_drive_join`,
  `datapack_function_properties_and_reload_work_in_play`.

## License note

Valence is MIT-licensed; HybridMC-RS is proprietary. No Valence source files
were copied. `chunk_view.rs` carries an adaptation attribution comment; the
remaining ideas were reimplemented from the protocol/engine behavior described
above.
