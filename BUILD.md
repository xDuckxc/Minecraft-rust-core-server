# Building HybridMC-RS for Distribution

This guide explains how to build standalone executables (`.exe` on Windows, binary on macOS/Linux) that developers can run without needing Rust or Docker.

---

## 🎯 Quick Build (Any Platform)

### macOS / Linux
```bash
./build-release.sh
# Output: dist/hybridmc
```

### Windows (PowerShell / CMD)
```batch
build-release.bat
# Output: dist\hybridmc-launcher.exe
```

---

## 📋 System Requirements

### For Building
- **Rust 1.91+** (`curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh`)
- **Cargo** (included with Rust)
- **Git** (for version control)

### For Running the Built Binary
- **No requirements!** The `.exe`/binary is standalone

---

## 🏗️ Build Process

### Step 1: Verify Code Quality
```bash
cargo fmt --all -- --check         # Check formatting
cargo clippy --workspace --all-targets --all-features -- -D warnings
cargo test --workspace --all-features   # Run all tests
```

### Step 2: Build Release Binary
```bash
# Build the main server
cargo build --release -p mc_server

# Build the launcher (all-in-one binary)
cargo build --release -p mc_server --bin hybridmc-launcher
```

### Step 3: Distribute
```bash
# Binary is in target/release/
# Copy to distribution folder
cp target/release/mc_server dist/
cp target/release/hybridmc-launcher dist/
```

---

## 📦 What Gets Built

### 1. **mc_server** (Main server binary)
- Full Minecraft 1.21.4 server
- Requires Cargo.toml & crates in same directory
- **For developers only** (not for distribution)

### 2. **hybridmc-launcher** (Standalone launcher)
- All-in-one executable
- Self-contained (no external dependencies)
- Handles initialization, configuration, startup
- **For distribution to other developers**

---

## 🚀 Using the Standalone Binary

### First Run (Initialize)
```bash
# macOS/Linux
./dist/hybridmc-launcher init

# Windows
dist\hybridmc-launcher.exe init
```

This creates:
- `local_data/server.env` - Configuration
- `local_data/world/` - World storage
- `local_data/plugins/` - Plugin directory

### Start Server
```bash
# macOS/Linux
./dist/hybridmc-launcher up

# Windows
dist\hybridmc-launcher.exe up
```

Server binds on `0.0.0.0:25565`

Connect Minecraft client to: `localhost:25565`

---

## ⚙️ Advanced Build Options

### Clean Build
```bash
# macOS/Linux
./build-release.sh --clean

# Windows
build-release.bat --clean
```

### Build for Windows (from macOS/Linux)
Requires `cross` crate:
```bash
cargo install cross
./build-release.sh --windows
# Output: dist/hybridmc-windows.exe
```

### Build All Platforms
```bash
./build-release.sh --all
# Outputs for: Linux, macOS, Windows
```

---

## 📄 Build Output Structure

After running build script:
```
dist/
├── hybridmc                      # macOS/Linux standalone
├── hybridmc.exe                  # Windows standalone
├── hybridmc-launcher             # macOS/Linux launcher
├── hybridmc-launcher.exe         # Windows launcher
├── README.md                     # Quick start guide
└── RELEASE_NOTES.md              # What's new
```

---

## 🔍 Troubleshooting

### "Cargo not found"
Install Rust: `curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh`

### "Build fails on tests"
Run individual test suites to debug:
```bash
cargo test -p mc_protocol          # Protocol tests
cargo test -p mc_world             # World tests
cargo test -p mc_server --lib      # Server tests
```

### "Permission denied" (on macOS/Linux)
Make scripts executable:
```bash
chmod +x build-release.sh
chmod +x ./dist/hybridmc
```

### Windows: "command not recognized"
Ensure you're in PowerShell or CMD in the project root directory.

---

## 🎁 Distribution Checklist

Before distributing, verify:

- [ ] All tests pass: `cargo test --workspace --all-features`
- [ ] Code is formatted: `cargo fmt --all`
- [ ] No clippy warnings: `cargo clippy --workspace --all-targets --all-features`
- [ ] Binary runs: `./dist/hybridmc-launcher init && ./dist/hybridmc-launcher --help`
- [ ] README is included in `dist/`
- [ ] Version number is correct in launcher code

---

## 🔗 Build Artifacts

| Artifact | Purpose | Size | Distribution |
|----------|---------|------|---|
| `hybridmc-launcher` | Standalone server launcher | ~25-50 MB | ✅ Yes (primary) |
| `mc_server` | Server core (requires Cargo) | ~40-60 MB | ❌ No (dev only) |
| `README.md` | Quick start guide | 2 KB | ✅ Yes |
| `RELEASE_NOTES.md` | Changelog | 5 KB | ✅ Yes |

---

## 📈 Performance Expectations

**Build Time (Release)**
- First build: 3-5 minutes (dependency compilation)
- Incremental: 30-60 seconds
- Full clean rebuild: 3-5 minutes

**Binary Size**
- `hybridmc-launcher`: 25-50 MB (depending on platform)
- Compression: 8-15 MB (with `gzip` or `.zip`)

**Runtime Memory** (on startup)
- Standalone launcher: ~50 MB
- Server core: ~100-150 MB
- Scales to 2 GB standby → 6 GB peak (60 players)

---

## 🛠️ Customization

### Change Binary Name
Edit `crates/mc_server/Cargo.toml`:
```toml
[[bin]]
name = "my-custom-name"
path = "src/bin_launcher.rs"
```

### Add Custom Commands
Edit `crates/mc_server/src/bin_launcher.rs`:
- Add new match arm in `main()`
- Implement corresponding `cmd_*()` function

### Embed Configuration
Modify `cmd_init()` to create custom default `server.env`

---

## 📝 Build Configuration

### For Minimal Binary Size
```bash
cargo build --release -p mc_server \
  --bin hybridmc-launcher \
  -Z build-std=std,panic_abort \
  -Z unstable-options
```

### For Maximum Performance
```bash
cargo build --release -p mc_server \
  --bin hybridmc-launcher \
  -C target-cpu=native \
  -C link-arg=-fuse-ld=lld
```

(Requires `lld` linker on Linux)

---

## 🚀 CI/CD Integration

### GitHub Actions
```yaml
name: Build Release

on:
  push:
    tags:
      - 'v*'

jobs:
  build:
    runs-on: ${{ matrix.os }}
    strategy:
      matrix:
        os: [ubuntu-latest, macos-latest, windows-latest]
    steps:
      - uses: actions/checkout@v3
      - uses: actions-rs/toolchain@v1
        with:
          toolchain: 1.91
      - name: Build
        run: |
          if [ "$RUNNER_OS" == "Windows" ]; then
            build-release.bat
          else
            ./build-release.sh
          fi
      - name: Upload artifacts
        uses: actions/upload-artifact@v3
        with:
          name: hybridmc-${{ matrix.os }}
          path: dist/
```

---

## ✅ Testing the Build

```bash
# 1. Build
./build-release.sh

# 2. Initialize
./dist/hybridmc-launcher init

# 3. Verify config was created
cat local_data/server.env

# 4. Test help
./dist/hybridmc-launcher --help

# 5. Test config commands
./dist/hybridmc-launcher config list
./dist/hybridmc-launcher config set MOTD "Test Server"

# 6. Run server (Ctrl+C to stop)
./dist/hybridmc-launcher up

# 7. In another terminal, test status/ping
python3 -c "
import socket
import struct
sock = socket.socket()
sock.connect(('localhost', 25565))
sock.send(b'\x00') # ping packet
data = sock.recv(1024)
print('Server responded:', len(data), 'bytes')
sock.close()
"
```

---

## 📚 Next Steps

After building:

1. **Test locally:** Run `./dist/hybridmc-launcher up`
2. **Share binary:** Give `dist/hybridmc-launcher` to other developers
3. **Add features:** See `INTEGRATION_ROADMAP.md` for planned features
4. **Contribute:** Submit improvements back to the project

---

## 📞 Support

For issues with building:
- Check this guide first
- Run `cargo --version` and `rustc --version`
- Review `README.md` and `Rules.md` for context
- See `INTEGRATION_ROADMAP.md` for future development

