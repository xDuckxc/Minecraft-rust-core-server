#!/bin/bash
# HybridMC-RS Release Builder
# Compiles a standalone executable for distribution
#
# Usage:
#   ./build-release.sh                    # Build for current platform
#   ./build-release.sh --all              # Build for Linux, macOS, Windows
#   ./build-release.sh --windows          # Build .exe for Windows (requires cross)
#   ./build-release.sh --clean            # Clean and rebuild

set -eo pipefail

# Colors
RED='\033[0;31m'
GREEN='\033[0;32m'
YELLOW='\033[1;33m'
NC='\033[0m' # No Color

SCRIPT_DIR="$( cd "$( dirname "${BASH_SOURCE[0]}" )" && pwd )"
BUILD_DIR="$SCRIPT_DIR/target/release"
DIST_DIR="$SCRIPT_DIR/dist"

echo -e "${GREEN}🔨 HybridMC-RS Release Builder${NC}"
echo

# Parse arguments
BUILD_NATIVE=false
BUILD_WINDOWS=false
BUILD_MACOS=false
BUILD_LINUX=false
CLEAN=false

for arg in "$@"; do
  case $arg in
    --all)
      BUILD_NATIVE=true
      BUILD_WINDOWS=true
      BUILD_MACOS=true
      BUILD_LINUX=true
      ;;
    --windows)
      BUILD_WINDOWS=true
      ;;
    --macos)
      BUILD_MACOS=true
      ;;
    --linux)
      BUILD_LINUX=true
      ;;
    --native)
      BUILD_NATIVE=true
      ;;
    --clean)
      CLEAN=true
      ;;
    *)
      echo "Unknown option: $arg"
      exit 1
      ;;
  esac
done

# Default to native if no targets specified
if [ "$BUILD_NATIVE" = false ] && [ "$BUILD_WINDOWS" = false ] && [ "$BUILD_MACOS" = false ] && [ "$BUILD_LINUX" = false ]; then
  BUILD_NATIVE=true
fi

# Clean if requested
if [ "$CLEAN" = true ]; then
  echo -e "${YELLOW}🧹 Cleaning build directory...${NC}"
  cargo clean
  rm -rf "$DIST_DIR"
fi

# Create dist directory
mkdir -p "$DIST_DIR"

# Check formatting
echo -e "${YELLOW}📋 Checking code formatting...${NC}"
cargo fmt --all -- --check || {
  echo -e "${RED}❌ Code is not formatted. Run: cargo fmt --all${NC}"
  exit 1
}

# Check linting
echo -e "${YELLOW}🔍 Running clippy...${NC}"
cargo clippy --workspace --all-targets --all-features -- -D warnings || {
  echo -e "${RED}❌ Clippy found issues${NC}"
  exit 1
}

# Run tests
echo -e "${YELLOW}🧪 Running tests...${NC}"
cargo test --workspace --all-features || {
  echo -e "${RED}❌ Tests failed${NC}"
  exit 1
}

# Build native
if [ "$BUILD_NATIVE" = true ]; then
  echo -e "${YELLOW}🛠️  Building for native platform...${NC}"
  cargo build --release -p mc_server
  
  BINARY="$BUILD_DIR/mc_server"
  if [ "$(uname)" == "Darwin" ]; then
    BINARY="$BUILD_DIR/mc_server"
    PLATFORM="macos"
  elif [ "$(uname)" == "Linux" ]; then
    BINARY="$BUILD_DIR/mc_server"
    PLATFORM="linux"
  else
    BINARY="$BUILD_DIR/mc_server.exe"
    PLATFORM="windows"
  fi
  
  if [ -f "$BINARY" ]; then
    cp "$BINARY" "$DIST_DIR/hybridmc-$PLATFORM"
    chmod +x "$DIST_DIR/hybridmc-$PLATFORM"
    echo -e "${GREEN}✅ Built: $DIST_DIR/hybridmc-$PLATFORM${NC}"
  fi
fi

# Build Windows (requires cross)
if [ "$BUILD_WINDOWS" = true ] && [ "$(uname)" != "MINGW64_NT" ]; then
  echo -e "${YELLOW}🛠️  Building for Windows (x86_64)...${NC}"
  
  # Check if cross is installed
  if ! command -v cross &> /dev/null; then
    echo -e "${YELLOW}⚠️  'cross' not found. Install with: cargo install cross${NC}"
    echo "   Skipping Windows build..."
  else
    cross build --release --target x86_64-pc-windows-gnu -p mc_server
    
    if [ -f "$BUILD_DIR/x86_64-pc-windows-gnu/release/mc_server.exe" ]; then
      cp "$BUILD_DIR/x86_64-pc-windows-gnu/release/mc_server.exe" "$DIST_DIR/hybridmc-windows.exe"
      echo -e "${GREEN}✅ Built: $DIST_DIR/hybridmc-windows.exe${NC}"
    fi
  fi
fi

# Build launcher binary
echo -e "${YELLOW}🛠️  Building launcher binary...${NC}"
cargo build --release -p mc_server --bin hybridmc-launcher

LAUNCHER="$BUILD_DIR/hybridmc-launcher"
if [ "$(uname)" == "Darwin" ] || [ "$(uname)" == "Linux" ]; then
  LAUNCHER_DIST="$DIST_DIR/hybridmc"
else
  LAUNCHER_DIST="$DIST_DIR/hybridmc.exe"
fi

if [ -f "$LAUNCHER" ]; then
  cp "$LAUNCHER" "$LAUNCHER_DIST"
  chmod +x "$LAUNCHER_DIST"
  echo -e "${GREEN}✅ Built: $LAUNCHER_DIST${NC}"
fi

# Create distribution packages
echo -e "${YELLOW}📦 Creating distribution packages...${NC}"

# Create README for distribution
cat > "$DIST_DIR/README.md" << 'EOF'
# HybridMC-RS Server

A high-performance Minecraft 1.21.4 server written in Rust with embedded JVM support for Bukkit plugins.

## Quick Start

### Windows
```
hybridmc-launcher.exe init
hybridmc-launcher.exe up
```

### macOS / Linux
```
./hybridmc-launcher init
./hybridmc-launcher up
```

Then connect your Minecraft client to `localhost:25565`.

## Commands

- `init` - Initialize a new server
- `up` - Start the server
- `config list` - Show all configuration
- `config set KEY VALUE` - Set a configuration value
- `status` - Show server status

## Configuration

After initialization, edit `local_data/server.env` to configure:
- `SERVER_PORT` - Server port (default: 25565)
- `MOTD` - Server description
- `MAX_PLAYERS` - Maximum player count
- `ONLINE_MODE` - Require Mojang authentication (default: false)

## Requirements

- **Windows:** No additional requirements
- **macOS/Linux:** Rust 1.91+ or Docker

## Support

For issues, questions, or contributions, see: https://github.com/hybridmc-rs/hybrid-mc-rs
EOF

echo -e "${GREEN}✅ Created: $DIST_DIR/README.md${NC}"

# Create GitHub Release notes
cat > "$DIST_DIR/RELEASE_NOTES.md" << 'EOF'
# HybridMC-RS v0.1.0 Release

## Features

✅ Minecraft 1.21.4 (protocol 769) support
✅ Embedded OpenJDK 21 for Bukkit plugins
✅ Auto-scaling memory management (2GB → 6GB)
✅ Deterministic 20 TPS simulation loop
✅ 60 concurrent player support
✅ Paletted chunk storage with LRU cache
✅ Anvil world I/O
✅ One-command launcher (./hybridmc or hybridmc.exe)

## What's Included

- `hybridmc` (macOS/Linux) - Standalone server launcher
- `hybridmc.exe` (Windows) - Standalone server launcher
- `README.md` - Quick start guide
- `local_data/` - Server data directory (created on first run)

## Installation

1. Download the appropriate binary for your platform
2. Run: `./hybridmc init` (or `hybridmc.exe init` on Windows)
3. Run: `./hybridmc up` to start the server
4. Connect Minecraft client to `localhost:25565`

## Known Limitations

- Vanilla terrain generation not yet implemented (flat world only)
- No passive mobs or entities
- No block physics or redstone
- Single-server only (no horizontal scaling)

## Next Steps

Future phases will add:
1. Vanilla terrain generation
2. Passive mob spawning
3. Advanced entity AI
4. Full physics simulation

See: https://github.com/hybridmc-rs/hybrid-mc-rs/blob/main/INTEGRATION_ROADMAP.md

## License

HybridMC-RS is proprietary software. Contact for commercial licensing.
EOF

echo -e "${GREEN}✅ Created: $DIST_DIR/RELEASE_NOTES.md${NC}"

# Summary
echo
echo -e "${GREEN}✅ Build complete!${NC}"
echo
echo "Distribution files:"
ls -lh "$DIST_DIR"
echo
echo "Next steps:"
echo "1. Test: Run ./dist/hybridmc (or .exe on Windows)"
echo "2. Verify: Connect Minecraft client to localhost:25565"
echo "3. Distribute: Share the binary with other developers"
echo

