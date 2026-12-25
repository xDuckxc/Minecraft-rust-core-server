# Engineering Backlog & Milestones

## Status Snapshot (2026-12-25)

- **Protocol target:** Minecraft **1.21.4** (protocol **769**); binary name `mc_server`; Rust **1.91** (`rust-version = "1.91"`).
- **Completed:** 1.1, 1.2, 1.3, 1.4, 1.5, 2.1, 2.2, 2.3, **2.4**, 3.1, 3.2, 3.3, 3.4, **4.1, 4.2, 4.3, 4.4, 4.5, 5.1, 5.2**, 5.4, **5.5**; **5.3 local Docker + Railway repo artifacts done** (Railway cloud deploy pending account/CLI access).
- **Tests:** **217 passing with `--all-features`** — 71 `mc_protocol` unit + 28 `mc_world` unit + 4 `mc_jvm_bridge` unit + 1 live OpenJDK 21 JVM integration (`crates/mc_jvm_bridge/tests/jvm_live.rs`) + 87 `mc_server` unit + 18 `mc_server` end-to-end (`crates/mc_server/tests/protocol_flow.rs`) + 3 online-mode integration (`crates/mc_server/tests/online_mode_flow.rs`) + 3 CLI integration (`crates/mc_server/tests/cli_tools.rs`) + 2 resource-pack HTTP integration (`crates/mc_server/tests/resource_http_flow.rs`). Default build: **210 passing** (87→83 `mc_server` unit, 0 online-mode tests, all others unchanged).
- **Verified locally:** `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets --all-features -- -D warnings`, `cargo test --workspace --all-targets --all-features`, default `cargo clippy --workspace --all-targets -- -D warnings` + `cargo test --workspace --all-targets`, `java_shim/build/libs/bukkit-shim.jar` build (`javac --release 21`), live embedded OpenJDK 21 ZGC `ZUncommit` test (`32 MiB → 208 MiB → 32 MiB`), 60-bot stress test (Rust core & Rust+JVM), Docker image build/run/status-ping/graceful-stop via `docker compose`, online-mode image startup with `ONLINE_MODE=true` (default `false`), analysis report generation, `./hybridmc` native smoke (`init`, `config set/get`, `up` + `SIGTERM` exit 0), `./hybridmc` Docker mode end-to-end (one-off `init`/`config set`/`plugin add`/`resourcepack add --enable`/`datapack add`/`world import --use`/`list`, `up` with custom game+pack ports, resource pack `GET`/`HEAD`/`404`/`405` over HTTP, status ping/pong, graceful `down`).
- **Known limitation:** vanilla 1.21.4 clients can now finish the full offline/online join (known-pack configuration, synced registries, play login, initial 3x3 chunk batch, deferred spawn/teleport) and stream chunks in a radius-4 circular view with unload/view-distance updates. Terrain still comes from the flat generator or existing Anvil region records (no vanilla terrain/biome generation, block entities, or per-state physics/luminance); datapack support covers functions, `/function`/`say`/`setblock`/`reload` and block tags, not the full command/SNBT/selector surface; see `README.md` §5 and `VALENCE_ADAPTATION.md`.

## Milestone 1: Protocol & Async Core (`mc_protocol`, `mc_server`)
- [x] **1.1 Workspace & CI:** Initialize Cargo workspace, `clippy`, `rustfmt`, and GitHub Actions check.
  - *Done:* workspace (`mc_protocol`, `mc_world`, `mc_server`), `rustfmt.toml`, `.github/workflows/ci.yml`.
- [x] **1.2 Framing & Codec:** Implement `VarInt` (max 5 bytes), UTF-8 length-prefixed strings, and packet decompression/compression (Zlib threshold = 256 bytes).
  - *AC:* Malformed/oversized packet (> 2 MB) returns `ProtocolError` and drops connection without panicking.
  - *Done:* `mc_protocol::{buf, frame}`; VarInt21 frame prefix, 2 MiB cap, bounded-inflation zlib, 41 unit tests.
- [x] **1.3 Handshake & Status:** Respond to Server List Ping with valid JSON MOTD, player count, and protocol version.
  - *Done:* Minecraft 1.21.4 / protocol 769 status JSON (`version`, `players`, `description`, `enforcesSecureChat`) + ping/pong echo.
- [x] **1.4 Login & KeepAlive:** Complete Offline-mode Login (Online-mode Mojang Auth behind feature flag), send KeepAlive every 15s, disconnect on 30s timeout.
  - *Done:* Offline-mode Login Start → Set Compression(256) → Login Success → Login Acknowledged → Configuration → Play; KeepAlive every 15s, disconnect after 30s without response; login/handshake timeouts.
  - *Done (online mode):* `online-mode` Cargo feature implements Minecraft 1.21.4 Encryption Request/Response (RSA-1024 SPKI DER, PKCS#1 v1.5 shared secret/verify-token, AES-128/CFB8 stream over all following frames, signed SHA-1 server hash). `Session` runs bounded Mojang `hasJoined` HTTP off the tick loop via `spawn_blocking`; `SESSION_SERVER_URL` overrides the endpoint; failed checks disconnect. Default build rejects `ONLINE_MODE=true`; Docker image compiles with `--features online-mode` and defaults to `ONLINE_MODE=false`. 3 mock-session-server end-to-end tests cover success, bad token, and unverified profile.
  - *Done (vanilla join):* 1.21.4 known-pack negotiation (`minecraft:core`), synced registry data, tags, play login sequence and deferred spawn/teleport are implemented; see Milestone 2.5.
- [x] **1.5 Bounded Channel Architecture:** Wire `tokio::net::TcpStream` reader/writer tasks to main tick loop via bounded `mpsc::channel(256)` per client.
  - *Done:* per-client inbound + outbound `mpsc::channel(256)`, per-client `try_send` in tick loop with slow-consumer disconnect, accept backpressure, `MAX_CONNECTIONS` cap, 20 TPS tick loop.

## Milestone 2: Paletted World & Disk I/O (`mc_world`)
- [x] **2.1 PalettedContainer:** Implement indirect/direct bit-packed storage for 16x16x16 chunk sections (`4096` blocks).
  - *AC:* Empty/uniform sections consume < 64 bytes of RAM.
  - *Done:* `PalettedContainer` (16 bytes inline, zero heap when uniform): single → 4-bit palette → widen to 8 bits → 15-bit direct, compact/merge back, `local_index` = `(y<<8)|(z<<4)|x`, 10 unit tests.
- [x] **2.2 Anvil (`.mca`) Async I/O:** Read/write region files using `tokio::task::spawn_blocking` / `rayon`.
  - *Done:* `mc_world::RegionFile` serializes operations per region handle and moves all filesystem/zlib work into Tokio's blocking pool. It validates Anvil location tables before allocation, supports gzip/zlib/uncompressed records and external `.mcc` streams, bounds decompressed NBT to 8 MiB, writes payload before the location entry, and reuses unreferenced sectors.
- [x] **2.3 LRU Chunk Cache:** Implement thread-safe cache tracking last-accessed tick and active player ticket count.
  - *Done:* byte-bounded `mc_world::ChunkCache` has mutex-protected metadata, `Arc<ChunkData>` payloads, deterministic un-ticketed LRU eviction, access-tick updates, and saturating player-ticket accounting. It performs no I/O while locked.
- [x] **2.4 Entity & Block Sync:** Broadcast player position/rotation deltas, block break/place, and global chat.
  - *Done:* protocol 769 codecs in `mc_protocol::packets::play` (`BlockPos`, `MovePlayerPos`/`PosRot`/`Rot`, `PlayerAction`, `UseItemOn`, `BlockUpdate`, `MoveEntityPos`/`PosRot`/`Rot`, `SystemChat`/`ChatMessage`); block edits stored inside `mc_world::PalettedContainer` sections in `WorldRuntime` (Rule 1.2) and released on standby (Rule 1.3); player movement touches chunk cache and broadcasts deltas to peers; block break/place & chat broadcast to all Play-state players. End-to-end test `entity_block_and_chat_sync_broadcasts_to_players` verifies all 3 flows.

### Milestone 2.5/2.6: Vanilla Join, Chunk View, Anvil Runtime & Datapacks (Valence-informed)
- [x] **2.5 Vanilla 1.21.4 join + chunk view streaming:**
  - *Done:* `select_known_packs` (`minecraft:core` 1.21.4) → `RegistryData` (`has_data=false` via known-pack ids for every `SYNCED_REGISTRIES` entry) → `UpdateTags` → `FinishConfiguration`; play `Login`, `Difficulty`, `PlayerAbilities`, `UpdateViewPosition`, `HeldItemSlot` → initial 3x3 `ChunkBatch` → `SpawnPosition` + `PlayerPosition` teleport (so the client never spawns before terrain).
  - *Chunk view (adapted from Valence `ChunkView`):* circular distance-sorted `ChunkView` (`crates/mc_server/src/chunk_view.rs`), incremental `diff`/unload, play-state `ClientSettings` view-distance clamping (`2..=32`, streaming radius capped at `4`), `UpdateViewPosition`, `UpdateViewDistance`, `UnloadChunk` (`0x22`), bounded `spawn_blocking` chunk worker, tick-loop batch framing after stale-position filtering.
- [x] **2.6 World/datapack gameplay:**
  - *Done:* `WorldRuntime` reads spawn from `level.dat` and loads existing Anvil region chunks (`r.X.Z.mca`) property-aware; block-state properties generated for all 1.21.4 blocks (`crates/mc_protocol/src/block_properties_1_21_4.rs`) with `namespace:block[prop=value,...]` parsing/decoding used by `/function setblock` and Anvil palette decode/encode; NBT strings use Java modified UTF-8 (CESU-8) with bounded validation.
  - *Datapacks:* folder/zip loader in `world/datapacks` (bounded files/sizes, path-traversal guarded) loads `.mcfunction` functions and block tag JSON; `/reload` runs on `spawn_blocking`, swaps state off-tick via bounded channel, and broadcasts play-state `tags` (`0x7f`, distinct from configuration `0x0d`); `/function`, `/say`, `/setblock` (inside functions) and `/help` are handled in play.

## Milestone 3: Auto-Scaling Monitor (Standby 2GB ↔ Peak 6GB)
- [x] **3.1 RSS Telemetry:** Poll process RSS every 10s (via `/proc/self/statm` on Linux or `sysinfo` crate).
  - *Done:* lock-free `ServerMetrics` atomics + bounded tick-sample channel (2048, `try_send` only); background analysis task writes atomically `SERVER_DATA_DIR/analysis/latest.json` and logs an `analysis report` summary (`ANALYSIS_ENABLED`, `ANALYSIS_INTERVAL_SECS`, default 30 s) with MSPT percentiles, traffic/connection counters and health warnings. RSS sampled every 10 s in `spawn_blocking` (`/proc/self/status` `VmRSS` on Linux, `ps` on macOS) plus cgroup v1/v2 limit detection.
  - *Consumed by:* 3.2 standby hibernation and 3.3 RSS-driven soft throttling via shared `ServerMetrics` atomics; `memory_monitor_loop` samples every `RSS_SAMPLE_INTERVAL_SECS` even when analysis reports are disabled.
- [x] **3.2 Standby Hibernation:** At `0` players for `STANDBY_IDLE_SECS`, drop tick frequency to 1 TPS, flush dirty chunks to disk, and evict all non-spawn chunks.
  - *Done:* `StandbyController` switches the tick loop to 1 TPS (`STANDBY_HIBERNATION`/`STANDBY_TICK_RATE_HZ`) after `STANDBY_IDLE_SECS` with zero Play-state players and wakes immediately on a new connection/player. `WorldRuntime::enter_standby` snapshots dirty chunks and evicts every non-spawn chunk; `flush_dirty_chunks` writes them to Anvil regions through `RegionFile` in a background task (no tick-loop I/O). Integration test verifies ~1 TPS and wake-on-login.
- [x] **3.3 Dynamic Soft Throttling:**
  - RSS > 4.5 GB → Reduce active `view-distance` from `8` to `6`.
  - RSS > 5.2 GB → Reduce `view-distance` to `4` + trigger emergency LRU eviction.
  - *Done:* `ThrottleController` maps sampled RSS (`4.5 GiB` / `5.2 GiB`, capped by `HARD_RSS_LIMIT_MB - 200 MB`) to view distances `6` / `4` (never above `VIEW_DISTANCE`) and triggers un-ticketed LRU eviction to 75% of `CHUNK_CACHE_MB` once on entering emergency; metrics/logs expose view distance, level, and evicted chunks.
- [x] **3.4 Resource Pack Dispatch:** Send `ResourcePackPush` packet with configurable URL & SHA-1 checksum on player join.
  - *Done:* protocol 769 `configuration::ResourcePackPush` (id `0x09`, UUID, URL, SHA-1, required, optional NBT prompt) sent after `Login Acknowledged` and before `Finish Configuration` when `RESOURCE_PACK_URL` + `RESOURCE_PACK_SHA1` are configured (`RESOURCE_PACK_REQUIRED`, `RESOURCE_PACK_PROMPT` optional); config validation + end-to-end test cover the push.

## Milestone 4: Embedded JVM & Bukkit Shim (`mc_jvm_bridge`, `java_shim`)
- [x] **4.1 JVM Bootstrap:** Load `libjvm.so` dynamically via `JAVA_HOME`, apply `JVM_OPTS`, and verify `ZUncommit` works under synthetic load.
  - *Done:* `crates/mc_jvm_bridge` dynamically loads `libjvm.so`/`libjvm.dylib` via POSIX `dlopen`/`dlsym`, starts OpenJDK 21 with `JVM_OPTS`/`MIN_JVM_HEAP`/`MAX_JVM_HEAP`, wired into `mc_server` (`JVM_ENABLED`, `SHIM_JAR_PATH`, `spawn_blocking` bootstrap). Live test `crates/mc_jvm_bridge/tests/jvm_live.rs` verified ZGC `ZUncommit` (`before=32MiB peak=208MiB after=32MiB`).
- [x] **4.2 Off-Heap RingBuffer IPC:** Allocate 2 shared `DirectByteBuffer` regions (Rust→Java Event Queue, Java→Rust Command Queue) to eliminate per-event JNI calls.
  - *Done:* cache-line-padded 192-byte header wait-free SPSC ring buffers (`mc_jvm_bridge::RingBuffer` ↔ `com.hybridmc.shim.ipc.RingBuffer`) using `AtomicU64` ↔ `VarHandle` Acquire/Release over 2 `DirectByteBuffer` regions (`Box<[u64]>` 8-byte aligned). Events batch in the ring and flush via a single `flushTick()` JNI crossing per tick (Rule 3.1).
- [x] **4.3 Exception Firewall:** Wrap every JNI invocation in `exception_check()` + structured tracing log.
  - *Done:* every JNI call in `mc_jvm_bridge::jvm` uses `PushLocalFrame`/`PopLocalFrame` (Rule 3.2) and `check_and_clear_exception()` (`ExceptionCheck` slot 228, `ExceptionOccurred`, `toString()`, `tracing::error!`, `ExceptionClear`) — verified with a throwing plugin listener in `jvm_live.rs`. All `unsafe` is isolated to `crates/mc_jvm_bridge/` with `// SAFETY:` comments (Rule 3.3).
- [x] **4.4 Bukkit Shim v0.1:** Implement `JavaPlugin`, `Logger`, `CommandExecutor`, `Player.sendMessage`, `PlayerJoinEvent`, `AsyncPlayerChatEvent`, `BlockBreakEvent`.
  - *Done:* implemented in `java_shim/src/main/java/org/bukkit/**` + `com.hybridmc.shim.NativeBridge`; compiled to `java_shim/build/libs/bukkit-shim.jar` (`--release 21`, 28 KiB). Live test verifies join welcome, chat broadcast, block break cancellation, and `/ping` command response.
- [x] **4.5 Plugin Loader:** Scan `${SERVER_DATA_DIR}/plugins/*.jar`, parse `plugin.yml`, load via isolated `URLClassLoader`.
  - *Done:* `com.hybridmc.shim.PluginLoader` + `resolve_plugins_dir` path-traversal guard (Rule 4.3); scans sorted `*.jar`, parses `plugin.yml`, instantiates `JavaPlugin` in an isolated per-plugin `URLClassLoader`, invokes `onEnable()`/`onDisable()`, closes classloaders on shutdown.

## Milestone 5: Load Testing & Railway Deployment
- [x] **5.1 Stress Bot (`tools/stress_bot`):** Simulate 60 bots logging in concurrently, walking random vectors (forcing chunk loads), and chatting every 5s.
  - *Done:* `tools/stress_bot/stress_bot.py` (+ `README.md`) simulates 60 async MC 1.21.4 bots completing login→configuration→play, answering KeepAlive, walking random vectors, breaking blocks, and chatting every 5s.
- [x] **5.2 Performance Gate (60 Bots):**
  - Mean MSPT < 20ms, P99 MSPT < 45ms.
  - Peak RSS ≤ 5.8 GB.
  - Post-disconnect RSS shrinks back to ≤ 2.1 GB within 180s.
  - *Done (release build, 60 bots, 16s, local macOS arm64):*
    - Rust core only: `60/60` connected, `0` disconnects, `9,300` moves, `191` chats, `420` block actions, `585,364` packets rx, `60` KeepAlives OK — **Mean MSPT `0.171 ms`**, **P99 MSPT `1.025 ms`**, **Peak RSS `5.9 MiB`**, **Post-dc RSS `5.9 MiB`** (ALL PASS).
    - Rust + embedded OpenJDK 21 JVM (`JVM_ENABLED=true`, ZGC): `60/60` connected, `0` disconnects, `9,300` moves, `189` chats, `420` block actions, `585,244` packets rx, `60` KeepAlives OK — **Mean MSPT `0.340 ms`**, **P99 MSPT `1.959 ms`**, **Peak RSS `52.3 MiB`**, **Post-dc RSS `52.3 MiB`** (ALL PASS).
- [ ] **5.3 Railway Production Deploy:** Multi-stage `Dockerfile`, attach `/data` Volume, configure TCP Proxy (`:25565`), configure Billing Hard Limit.
  - *Done (local):* multi-stage `Dockerfile` (Gradle `java_shim` → Rust 1.91 release build → Debian trixie + OpenJDK 21 JRE, `online-mode` compiled by default via `CARGO_FEATURES`), `docker-compose.yml` (25565, `./local_data:/data`, 6G limit / 2G reservation), `.dockerignore`, `docker-entrypoint.sh` (creates `/data/{world,plugins}`, execs `mc_server` as PID 1); verified `docker compose build/up`, status ping/pong, graceful SIGTERM stop, and `ONLINE_MODE=true` startup in the built image locally (runtime default remains `false`).
  - *Done (Railway artifacts):* `railway.json` (Dockerfile builder, 1 replica, restart on failure), `deploy/railway.env.example` (production variables incl. `ONLINE_MODE=true`, `/data`), `deploy/.env.example` + `deploy/compose.vps.yml` synced with online/session/standby/throttle settings.
  - *Remaining (external blocker):* Railway account/CLI/token is not available in this environment, so the cloud deploy, volume/TCP proxy provisioning, and account-side billing hard limit still require `railway login` + `railway up`/dashboard steps in `DEPLOYMENT.md`.
- [x] **5.4 Private Operator Distribution:** Deliver private, prebuilt container images with documented VPS/DDC and single-replica Kubernetes operation.
  - *Done:* proprietary source license, image-only Compose manifest, operator env template, single-replica StatefulSet with PVC/resource guardrails, and `DEPLOYMENT.md` describing private-registry access, backups, vertical scaling and the horizontal-scaling boundary.
  - *Constraint:* scaling replicas is intentionally unsupported until proxy/routing and exclusive world-ownership work exists; never mount one world volume into multiple server replicas.
- [x] **5.5 One-Command Startup, Configuration & Content Tooling:** Make running the server, configuring it, and installing plugins / datapacks / resource packs / worlds a single-command flow for both project developers and external server operators across autoscaling platforms, VPS and DDC servers.
  - *Done:* `mc_server` CLI (`up/serve/run/start`, `init`, `down`, `config path|list|get|set|unset|show`, `plugin add|list|remove`, `datapack add|list|remove`, `resourcepack add|list|enable|disable|remove`, `world list|import|use|remove`, `help`, `version`) with one-shot blocking commands on `spawn_blocking`; persistent `${SERVER_DATA_DIR}/server.env` parser/atomic writer with precedence process env > `server.env` > defaults, `PORT` fallback for `SERVER_PORT`, and validated `config set`; safe content installer (path-traversal checks, zip descriptor/traversal/symlink/size/entry bounds, duplicate rejection, atomic staging, wrapper-dir stripping for world zips, SHA-1 for packs) with layout `plugins/`, `resourcepacks/`, `world/datapacks/`, `worlds/<name>/`; `WORLD_NAME` selects the runtime world dir (`world/` default, `worlds/<name>/` named) and Anvil flush path; built-in bounded HTTP resource pack server (separate Tokio task, 16-connection semaphore, 8 KiB head, 10 s/30 s timeouts, 64 KiB streaming buffer, `GET`/`HEAD /resourcepacks/<file>` only, startup path + SHA-1 verification in `spawn_blocking`, `RESOURCE_PACK_PUBLIC_URL` public URL override); root `./hybridmc` wrapper (auto native/Docker/in-container modes, `HYBRIDMC_*` knobs, host env override forwarding, port + resource-pack port mapping, read-only source mounts for `add`/`import`, `down` = `docker stop -t 15`); Docker image now bundles `/usr/local/bin/hybridmc`, exposes 25565 + 25566, and keeps server settings in `/data/server.env`; Compose/VPS/Kubernetes/Railway manifests updated to the same model.
  - *RAM / threads:* CLI + installers are one-shot and use `spawn_blocking`; pack HTTP server is a separate runtime task with bounded buffers/connections (~a couple of MiB worst case) and never touches the 20 TPS tick loop; steady-state server memory budget unchanged (2 GB standby ↔ 6 GB peak).
  - *Limit:* full vanilla terrain/biome generation, block entities, full command/SNBT syntax and per-state physics remain future work; management commands still require a restart (datapack content hot-reloads with `/reload`).

## Quick Run & Verify (developer commands)

### One command: developer (native) or operator (Docker / VPS / DDC / autoscaling)

```bash
# Developer: first run creates ./local_data/{server.env,world,worlds,plugins,resourcepacks} and serves
./hybridmc up                                # Ctrl+C = graceful shutdown
HYBRIDMC_CARGO_FEATURES=online-mode ./hybridmc up   # native binary with online-mode compiled in

# Configure / install content while it runs, then restart
./hybridmc init
./hybridmc config list
./hybridmc config set MOTD "My HybridMC Server"
./hybridmc plugin add ~/Downloads/MyPlugin.jar
./hybridmc datapack add ~/Downloads/MyPack.zip
./hybridmc resourcepack add ~/Downloads/MyPack.zip --enable --required --prompt "Please accept"
./hybridmc world import ~/Downloads/MyWorld.zip --name survival --use
./hybridmc world list

# Operator (only Docker + the private image + this script; no Rust/Java/Gradle/source tree)
HYBRIDMC_IMAGE=registry.example.com/hybridmc/mc-server:0.1.0 \
HYBRIDMC_DATA_DIR=/srv/hybridmc/data ./hybridmc up    # foreground; ./hybridmc down from another shell stops it
```

See `README.md` §6 and `DEPLOYMENT.md` for `server.env` precedence, resource pack HTTP/URL setup, wrapper env vars, and platform notes.

### Local (Rust 1.91+)

```bash
cargo build --workspace
SERVER_DATA_DIR=./local_data cargo run -p mc_server            # 0.0.0.0:25565, Ctrl+C to stop gracefully
SERVER_DATA_DIR=./local_data MOTD="Dev Server" RUST_LOG=debug cargo run -p mc_server
SERVER_DATA_DIR=./local_data cargo run -p mc_server -- config list
# or simply: ./hybridmc up   (defaults to ./local_data, no /data needed)
```

### Docker (Docker Desktop / Compose v2+)

```bash
./hybridmc up                                # wrapper builds the image if missing, mounts ./local_data:/data, serves foreground
# or Compose:
docker compose build                         # java-builder -> rust-builder -> runtime
docker compose up -d                         # game 25565 + pack HTTP 25566, ./local_data:/data
docker compose ps && docker compose logs --tail=20
docker compose stop                          # graceful SIGTERM drain
docker compose down
```

### Test gates

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --all-features -- -D warnings
cargo test --workspace --all-targets --all-features  # expected: 217 passed
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace --all-targets                 # default build: 210 passed

# Targeted suites (all-features)
cargo test -p mc_protocol                           # 71 tests
cargo test -p mc_world                              # 28 tests
cargo test -p mc_jvm_bridge                         # 4 unit + 1 live OpenJDK 21 JVM test
cargo test -p mc_server --all-features --lib        # 87 tests (config, config_file, content, resource_http, online auth, metrics, analysis, network, scaling, chunk_view, datapack, world)
cargo test -p mc_server --test protocol_flow        # 18 end-to-end tests
cargo test -p mc_server --all-features --test online_mode_flow # 3 mock-session-server tests
cargo test -p mc_server --test cli_tools            # 3 CLI/config/content workflow tests
cargo test -p mc_server --test resource_http_flow   # 2 pack HTTP + startup validation tests

# Separate local server process: status/ping + analysis JSON + SIGTERM.
cargo build -p mc_server && python3 tools/local_system_test.py

# 60-bot stress test & performance gate (Milestone 5.1 / 5.2)
cargo build --release --bin mc_server
python3 tools/stress_bot/stress_bot.py --spawn-server --bots 60 --duration 16
python3 tools/stress_bot/stress_bot.py --spawn-server --jvm --bots 60 --duration 16
```

### Manual smoke test

- Start the server with `./hybridmc up` (default data dir `./local_data`, or set `HYBRIDMC_DATA_DIR`), `docker compose up -d`, or `SERVER_DATA_DIR=./local_data cargo run -p mc_server`.
- Run the Python status-ping script in `README.md` §9.4 against `127.0.0.1:25565` (or the configured port).
- Expect `version.name = "1.21.4"`, `version.protocol = 769`, `players.max = 60`, `description.text = "HybridMC-RS"`, and `pong OK`.
- CLI checks: `./hybridmc config list`, `./hybridmc world list`, `./hybridmc help`. Container-specific: `docker compose exec hybrid-mc-rs java -version` (OpenJDK 21), `/app/lib/bukkit-shim.jar`, `/usr/local/bin/hybridmc`, `/data/world`, `/data/plugins`.
- Resource pack: after `./hybridmc resourcepack add <file.zip> --enable --url http://127.0.0.1:25566`, start `./hybridmc up` and run `curl -I http://127.0.0.1:25566/resourcepacks/<name>.zip` (expect `200 OK`, `Content-Type: application/zip`).
- Performance analysis: run with `SERVER_DATA_DIR=./local_data ANALYSIS_INTERVAL_SECS=5 ./hybridmc up` (or Docker) and inspect `./local_data/analysis/latest.json` plus the `analysis report` stdout log; see `README.md` §10 for schema, thresholds and health rules.

See `README.md` §4 for configuration/env vars, §6 for the one-command wrapper/CLI, §9–§10 for tests and analysis details, and `DEPLOYMENT.md` for VPS/DDC/Kubernetes/Railway deployment.
