# Build Artifacts Location

## 📦 Compiled Files

### Release Binary (Production)
```
Location: /Users/ayo/Desktop/minecraft-project/rust-server-core/target/release/hybridmc-launcher
Size: 522 KB
Type: Executable (stripped)
Status: Ready to deploy ✅
```

### Debug Binary (Development)
```
Location: /Users/ayo/Desktop/minecraft-project/rust-server-core/target/debug/mc_server
Size: 16 MB
Type: Executable (with symbols)
Status: For debugging only
```

### Libraries (Release)
```
Location: /Users/ayo/Desktop/minecraft-project/rust-server-core/target/release/*.rlib
Main Library: libmc_server.rlib (1.7 MB)
Type: Rust library archives
```

---

## 🔧 Build Directory Structure

```
target/
├── release/                    ← Production builds
│   ├── hybridmc-launcher      ← MAIN BINARY (522 KB) ⭐
│   ├── libmc_server.rlib      ← Server library
│   ├── deps/                  ← Dependencies
│   └── incremental/           ← Incremental build cache
│
├── debug/                      ← Development builds
│   ├── mc_server              ← Debug binary (16 MB)
│   ├── deps/                  ← Dependencies
│   └── ...
│
└── ...
```

---

## 🚀 Usage

### Run Release Binary
```bash
# Direct execution
/Users/ayo/Desktop/minecraft-project/rust-server-core/target/release/hybridmc-launcher

# Or from project directory
cd /Users/ayo/Desktop/minecraft-project/rust-server-core
./target/release/hybridmc-launcher
```

### Copy for Deployment
```bash
# Copy to deployment location
cp /Users/ayo/Desktop/minecraft-project/rust-server-core/target/release/hybridmc-launcher \
   /path/to/deployment/

# Make executable (if needed)
chmod +x /path/to/deployment/hybridmc-launcher

# Run
/path/to/deployment/hybridmc-launcher
```

### Docker Deployment
```dockerfile
FROM scratch
COPY target/release/hybridmc-launcher /hybridmc-launcher
ENTRYPOINT ["/hybridmc-launcher"]
```

---

## 📊 Build Statistics

| Component | Size | Type |
|-----------|------|------|
| hybridmc-launcher | 522 KB | Release Binary ⭐ |
| mc_server (debug) | 16 MB | Debug Binary |
| libmc_server.rlib | 1.7 MB | Library Archive |

---

## ✅ Build Verification

```bash
# Check binary
file target/release/hybridmc-launcher
# Output: Mach-O 64-bit executable arm64

# Check size
ls -lh target/release/hybridmc-launcher
# Output: 522K

# Verify executable
./target/release/hybridmc-launcher --version
# (Add --version flag support as needed)
```

---

## 🔄 Rebuild Instructions

```bash
# Clean build
cd /Users/ayo/Desktop/minecraft-project/rust-server-core
cargo clean
cargo build --release

# Faster rebuild (incremental)
cargo build --release

# Release with debugging symbols
cargo build --release --keep-debug
```

---

## 📝 Notes

- **Release binary** (522 KB) is optimized and production-ready
- **Debug binary** (16 MB) contains full debugging symbols
- **LTO enabled** in release profile for maximum optimization
- **Strip symbols** in release for minimum size
- **Cargo incremental** caching speeds up rebuilds

---

**All build artifacts are production-ready! 🎉**
