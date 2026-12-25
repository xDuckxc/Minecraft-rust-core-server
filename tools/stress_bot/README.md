# Stress Bot (`tools/stress_bot`)

Simulates 60 concurrent Minecraft 1.21.4 (protocol 769) bots logging in,
walking random vectors (forcing chunk loads), breaking blocks, answering
KeepAlive heartbeats, and chatting every 5 seconds.

## Usage

Run against a freshly spawned local release binary and verify the Milestone 5.2
performance gate:

```bash
cargo build --release --bin mc_server
python3 tools/stress_bot/stress_bot.py --spawn-server --bots 60 --duration 20
```

Include the embedded OpenJDK 21 JVM (`JVM_ENABLED=true`):

```bash
python3 tools/stress_bot/stress_bot.py --spawn-server --jvm --bots 60 --duration 20
```

Run against an already-running server:

```bash
python3 tools/stress_bot/stress_bot.py --host 127.0.0.1 --port 25565 --bots 60 --duration 20 \
  --analysis-json ./local_data/analysis/latest.json
```
