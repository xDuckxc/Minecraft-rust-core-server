# Engineering Rules & Invariants

Violating any rule below is considered a P0 bug during code review.

## 1. Memory & Allocation Invariants
1. **Zero Unbounded Queues:** All `tokio::sync::mpsc`, `crossbeam`, and ring buffers MUST have explicit upper bounds. Apply backpressure or disconnect slow consumers; never let buffers grow infinitely.
2. **No Raw Chunk Arrays:** Block states MUST be stored inside `PalettedContainer`. Allocating `[u32; 4096]` per section unconditionally is forbidden.
3. **Explicit Release on Standby:** When evicting chunks, call `.shrink_to_fit()` only in batched idle maintenance windows to avoid allocator thrashing.
4. **Hard RSS Guardrail:** Always keep at least 200 MB headroom below container cgroup limit (6 GB) to prevent ungraceful `SIGKILL` (OOM).

## 2. Threading & Latency Invariants
1. **50ms Tick Budget (20 TPS):** The main simulation tick thread MUST NEVER execute:
   - Blocking file I/O (`.mca`, `plugin.yml`, logs)
   - Synchronous DNS or HTTP requests
   - Zlib compression/decompression of full chunks
   - `std::thread::sleep` inside async Tokio tasks
2. **Offload Heavy Work:** Use `tokio::task::spawn_blocking` for filesystem ops and `rayon` for CPU-bound chunk generation/compression.

## 3. Rust ↔ JVM (JNI) Boundary Invariants
1. **Single-Crossing-Per-Tick Batching:** Do NOT cross the JNI boundary inside per-block, per-chunk, or per-entity loops. Serialize events into the shared `DirectByteBuffer` and flush **once per tick**.
2. **Mandatory Local Frame Guards:** Any Rust function invoking Java methods in a loop MUST wrap iterations in `env.with_local_frame(capacity, || ...)`. Leaking local JNI references will crash the JVM with `OutOfMemoryError`.
3. **Strict `unsafe` Isolation:** All `unsafe` blocks are restricted to `crates/mc_jvm_bridge/`. Every `unsafe` block requires a `// SAFETY:` comment explaining pointer validity, lifetime, and thread ownership.
4. **Crash Isolation:** A throwing Java plugin must NEVER panic the Rust core. Always call `env.exception_check()` after JNI calls, print/log the stack trace via `tracing::error!`, and clear the exception (`env.exception_clear()`).

## 4. Network Security & Error Handling
1. **No Panics on Untrusted Input:** `.unwrap()`, `.expect()`, and unchecked slice indexing (`buf[i]`) are strictly **BANNED** inside `mc_protocol` and network handlers. Use `.get()`, `checked_add()`, and return `Result<T, ProtocolError>`.
2. **Packet Size Caps:** Reject any compressed/uncompressed packet larger than `2_097_152` bytes (2 MiB) immediately before allocation.
3. **Path Traversal Prevention:** Resolve all world/plugin paths against canonicalized `SERVER_DATA_DIR`. Reject `..` segments.