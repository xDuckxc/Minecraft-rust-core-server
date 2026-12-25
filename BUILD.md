# Build & Deployment Guide

## System Requirements

- **Rust:** 1.91 or later
- **Cargo:** Latest stable
- **OS:** Linux, macOS, or Windows
- **RAM:** 2GB minimum (4GB+ recommended)
- **Disk:** 500MB free

## Build Instructions

### Development Build

```bash
git clone https://github.com/xDuckxc/Minecraft-rust-core-server.git
cd rust-server-core

# Build debug version
cargo build

# Run tests
cargo test --workspace

# Output: 341/341 tests passing
```

**Build Time:** ~30-60 seconds (depends on hardware)

### Release Build

```bash
# Build optimized release
cargo build --release

# Output: target/release/hybridmc-launcher
```

**Build Time:** <1s (after first build)  
**Binary Size:** ~8-15MB (stripped)

### Specific Crate Build

```bash
# Build only world generation
cargo build -p mc_world

# Build only server
cargo build -p mc_server --bin hybridmc-launcher

# Build only plugin patcher
cargo build -p mc_plugin_patcher
```

## Testing

### Run All Tests

```bash
cargo test --workspace

# Expected output:
# test result: ok. 341 passed; 0 failed
```

### Run Specific Test Suite

```bash
# Terrain tests only
cargo test -p mc_world terrain::

# Protocol tests only
cargo test -p mc_protocol

# Plugin patcher tests
cargo test -p mc_plugin_patcher
```

### Test with Output

```bash
# Show println! output
cargo test --workspace -- --nocapture

# Run test and show time
cargo test --workspace -- --test-threads=1 --nocapture
```

### Code Quality Checks

```bash
# Check formatting
cargo fmt --check

# Run linter
cargo clippy --all

# Fix formatting
cargo fmt

# Fix common clippy issues
cargo clippy --all --fix --allow-dirty
```

## Optimization Flags

### Profile: Release

Located in `Cargo.toml`:

```toml
[profile.release]
lto = "thin"              # Link-time optimization
codegen-units = 1        # Single codegen unit for optimization
panic = "abort"          # Abort on panic (smaller binary)

[profile.release.package."*"]
opt-level = 3            # Maximum optimization
```

**Result:** Fast, small binaries suitable for production

## Deployment

### Docker (Recommended)

```dockerfile
FROM rust:1.91 as builder
WORKDIR /app
COPY . .
RUN cargo build --release

FROM debian:bookworm-slim
COPY --from=builder /app/target/release/hybridmc-launcher /usr/local/bin/
EXPOSE 25565
CMD ["hybridmc-launcher"]
```

### Binary Deployment

```bash
# Build release
cargo build --release

# Copy binary
cp target/release/hybridmc-launcher /path/to/deployment/

# Make executable
chmod +x /path/to/deployment/hybridmc-launcher

# Run
./hybridmc-launcher
```

### Server Configuration

Create `server.properties`:

```properties
# HybridMC-RS Configuration
server.port=25565
server.motd=§5HybridMC§r - Pure Rust Minecraft Server
difficulty=2
max-players=100
view-distance=10
pvp=true
```

## Performance Tuning

### Compile-Time Optimizations

```bash
# Fast build with optimizations
cargo build -C opt-level=2

# Maximum optimization (slower compile)
cargo build -C opt-level=3

# Profile-guided optimization (requires nightly)
rustup install nightly
cargo +nightly build -Z pgo
```

### Runtime Tuning

```bash
# Increase thread pool size
export RAYON_NUM_THREADS=8

# Enable debug assertions
export RUST_BACKTRACE=1

# Run with optimizations
RUST_LOG=info ./hybridmc-launcher
```

## Troubleshooting

### Build Fails: "Cannot find crate"

```bash
# Update dependencies
cargo update

# Clean and rebuild
cargo clean
cargo build
```

### Tests Timeout

```bash
# Increase timeout
cargo test --workspace -- --test-threads=1

# Or set environment variable
RUST_TEST_TIME_UNIT=10000 cargo test
```

### Out of Memory During Build

```bash
# Reduce parallel jobs
cargo build -j 2

# Or use single job
cargo build -j 1
```

### Clippy Warnings

```bash
# Show all warnings
cargo clippy --all -- -W clippy::all

# Apply automatic fixes
cargo clippy --all --fix
```

## Cross-Compilation

### Linux to Windows

```bash
rustup target add x86_64-pc-windows-gnu
cargo build --release --target x86_64-pc-windows-gnu
```

### Linux to macOS

```bash
rustup target add x86_64-apple-darwin
cargo build --release --target x86_64-apple-darwin
```

### Linux to ARM64

```bash
rustup target add aarch64-unknown-linux-gnu
cargo build --release --target aarch64-unknown-linux-gnu
```

## Benchmarking

### Run with Timing

```bash
# Time the build
time cargo build --release

# Time the tests
time cargo test --workspace

# Measure binary size
ls -lh target/release/hybridmc-launcher
strip target/release/hybridmc-launcher
ls -lh target/release/hybridmc-launcher  # Smaller after strip
```

### Profile Runtime

```bash
# Generate flamegraph (requires cargo-flamegraph)
cargo install flamegraph
cargo flamegraph --release

# View: flamegraph.svg
```

## Continuous Integration

### GitHub Actions Example

```yaml
name: Build & Test

on: [push, pull_request]

jobs:
  build:
    runs-on: ubuntu-latest
    steps:
      - uses: actions/checkout@v2
      - uses: actions-rs/toolchain@v1
        with:
          toolchain: stable
      - run: cargo build --release
      - run: cargo test --workspace
      - run: cargo clippy --all
```

## Release Checklist

Before releasing:

- [ ] All 341 tests passing
- [ ] No clippy warnings
- [ ] Code formatted with `cargo fmt`
- [ ] Updated CHANGELOG.md
- [ ] Updated version in Cargo.toml
- [ ] Git tag created: `v2.0.0`
- [ ] Release notes written
- [ ] Binary tested on target platform
- [ ] Documentation updated

## Support

For build issues:

1. Check Rust version: `rustc --version` (need 1.91+)
2. Update toolchain: `rustup update`
3. Clean build: `cargo clean && cargo build`
4. Check dependencies: `cargo tree`
5. Report issue with full output

---

**Build & deployment guide for HybridMC-RS v2.0.0**
