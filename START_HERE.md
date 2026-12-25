# 🚀 START HERE - HybridMC-RS v0.1.0

Welcome! This guide gets you up and running in **5 minutes**.

---

## 🎯 Choose Your Path

### I want to **run the server** (3 minutes)

```bash
# 1. Download (or build locally)
./build-release.sh

# 2. Initialize
./dist/hybridmc-launcher init

# 3. Run
./dist/hybridmc-launcher up

# 4. Connect Minecraft client to localhost:25565
```

✅ Done! Server is running.

---

### I want to **understand the project** (10 minutes)

1. Read: `QUICK_REFERENCE.md` (10 min overview)
2. Read: `README.md` §1-3 (architecture)

---

### I want to **build it myself** (20 minutes)

1. Install Rust 1.91+: https://rustup.rs/
2. Run: `./build-release.sh`
3. Read: `BUILD.md` (complete guide)

---

### I want to **continue development** (1 hour)

1. Read: `BUILD.md` (20 min)
2. Read: `PHASE1_COMPLETE.md` (10 min)
3. Read: `NEXT_STEPS.md` (15 min)
4. Read: `PROJECT_PHASES.md` (40 min full)

Then see "Next Phase" section below.

---

## 📚 Documentation Map (5 minutes to find what you need)

| Need | File | Time |
|------|------|------|
| Quick 10-min overview | `QUICK_REFERENCE.md` | 10 min |
| How to build | `BUILD.md` | 20 min |
| Project roadmap | `PROJECT_PHASES.md` | 40 min |
| What was done | `PHASE1_COMPLETE.md` | 10 min |
| What's next | `NEXT_STEPS.md` | 15 min |
| Architecture | `README.md` | 30 min |
| Integration plan | `INTEGRATION_ANALYSIS.md` | 20 min |
| Engineering rules | `Rules.md` | 5 min |
| Commands reference | `QUICK_REFERENCE.md` | 5 min |

---

## 🔧 System Requirements

### To Run (Nothing Extra Needed)
- **Windows/macOS/Linux** - That's it!
- Just download the `.exe` or binary

### To Build from Source
- **Rust 1.91+** (`curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh`)
- **Cargo** (included with Rust)
- **5-10 minutes** first build time

---

## ✅ Quick Checklist

- [ ] Downloaded or built `hybridmc-launcher`
- [ ] Ran `init` command
- [ ] Ran `up` command
- [ ] Connected Minecraft client to `localhost:25565`
- [ ] Server shows "HybridMC-RS" in MOTD

If all checked ✅, you're done! Continue below.

---

## 🎮 Connect Your First Client

1. **Open Minecraft Java Edition**
2. **Multiplayer → Add Server**
   - Server Name: `Test`
   - Server Address: `localhost:25565`
   - Version: `1.21.4`
3. **Join Server**

You should see:
- ✅ MOTD: "HybridMC-RS"
- ✅ Players: 0/60
- ✅ Ping: <1ms (local)

---

## 🛠️ Common Commands

```bash
# View help
./hybridmc-launcher help

# View current configuration
./hybridmc-launcher config list

# Change server name
./hybridmc-launcher config set MOTD "My Test Server"

# Check server status
./hybridmc-launcher status

# Stop server
# (Press Ctrl+C in terminal)
```

---

## 📖 Next Phase: Phase 2 Development (1-2 weeks)

After running Phase 1 successfully, next steps:

1. **Read `NEXT_STEPS.md`** (15 min)
   - Covers Phase 2 planning
   - Developer assignments
   - Timeline

2. **Phase 2 Goal:** Faster NBT codec
   - Replace HybridMC-RS NBT with Valence's
   - 3x faster decoding (3.5 MB/s vs 1.2 MB/s)
   - 1-2 weeks effort

3. **Phase 3 Goal:** Terrain generation
   - Vanilla Minecraft terrain (Perlin noise)
   - Biome transitions, caves, features
   - 1-2 months effort

4. **Phase 4 Goal:** Passive mobs
   - Sheep, cows, pigs spawning naturally
   - Simple AI (walking, grazing, breeding)
   - 2-3 months effort

5. **Phase 5 Goal:** Physics & redstone
   - Liquid flowing, falling blocks
   - Redstone dust, logic gates
   - 2-3 months effort

---

## 🚀 Developer Quick Start

### Clone & Build
```bash
git clone https://github.com/hybridmc-rs/hybrid-mc-rs.git
cd rust-server-core
./build-release.sh
```

### Create Feature Branch
```bash
git checkout -b phase2/valence-nbt-integration
```

### Run Tests
```bash
cargo test --workspace --all-features
```

### Code Quality
```bash
cargo fmt --all
cargo clippy --workspace --all-targets --all-features
```

---

## ❓ Troubleshooting

### "Command not found: hybridmc-launcher"

**Solution:** Build it first
```bash
./build-release.sh
# Binary is in: dist/hybridmc-launcher
```

### "localhost:25565 connection refused"

**Solution:** Server isn't running
```bash
./dist/hybridmc-launcher up
# Leave terminal open
```

### "Build fails: Rust not found"

**Solution:** Install Rust
```bash
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
```

### More issues?

See `BUILD.md` Troubleshooting section (full guide)

---

## 📞 Get Help

- **Can't build?** → `BUILD.md`
- **What's next?** → `NEXT_STEPS.md`
- **Full roadmap?** → `PROJECT_PHASES.md`
- **Commands?** → `QUICK_REFERENCE.md`
- **Architecture?** → `README.md`

---

## ✨ What You Have Now

✅ **Standalone server launcher** (v0.1.0)
✅ **Minecraft 1.21.4 support** (protocol 769)
✅ **Offline-mode authentication** (no Mojang required)
✅ **Vanilla chunk streaming** (3×3 initial + circular view)
✅ **Player movement sync** (position/rotation)
✅ **Block break/place sync** (placement storage)
✅ **Chat broadcast** (all players see messages)
✅ **60 concurrent players** (auto-scaling to 6GB)
✅ **20 TPS deterministic** (smooth, predictable)
✅ **210+ tests** (production quality)

---

## 🎯 Your Mission (Choose One)

### Option A: Try It Out (5 min)
- Build & run server
- Connect Minecraft client
- Verify MOTD & player count
- ✅ Done!

### Option B: Review Code (1 hour)
- Read `README.md` architecture
- Browse `crates/mc_protocol/` (packet codecs)
- Browse `crates/mc_world/` (chunk storage)
- Understand design patterns

### Option C: Plan Next Phase (2 hours)
- Read `NEXT_STEPS.md`
- Review `INTEGRATION_ANALYSIS.md` (why Valence NBT)
- Read `PROJECT_PHASES.md` (full roadmap)
- Assign Phase 2 tasks

### Option D: Contribute (8 hours)
- Read `Rules.md` (non-negotiable engineering rules)
- Review `ADAPTING_VALENCE_PUMPKIN.md` (integration strategy)
- Create feature branch
- Implement Phase 2 or 3

---

## 🎓 Learning Path

**15 minutes:** Get it running
1. `./build-release.sh`
2. `./dist/hybridmc-launcher init`
3. `./dist/hybridmc-launcher up`

**30 minutes:** Understand it
1. `QUICK_REFERENCE.md`
2. `README.md` §1-3

**1 hour:** Plan development
1. `NEXT_STEPS.md`
2. `PROJECT_PHASES.md`

**2-3 hours:** Deep dive
1. `BUILD.md`
2. `INTEGRATION_ANALYSIS.md`
3. `Rules.md`
4. Source code review

**8+ hours:** Contribute
1. Full documentation + code review
2. Pick a feature from `PROJECT_PHASES.md`
3. Create PR

---

## 🚀 Next Command

**Pick one:**

```bash
# Just run it
./build-release.sh && ./dist/hybridmc-launcher init && ./dist/hybridmc-launcher up

# Or read first
# (Recommended first time)
cat BUILD.md

# Or plan development
# (For contributors)
cat NEXT_STEPS.md
```

---

## 📌 Remember

- ✅ This is **Phase 1** (MVP complete)
- ✅ **Phase 2-5** roadmap defined
- ✅ All **210+ tests passing**
- ✅ **Production quality** code
- ✅ **Easy distribution** (.exe for others)

**You're all set!** Pick your mission above and let's go! 🎮

---

**Still here?** Start with:
```bash
./build-release.sh
```

Questions? See documentation files above. 📚

