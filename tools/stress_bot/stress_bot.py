#!/usr/bin/env python3
"""HybridMC-RS 60-bot load test and performance gate runner (Milestones 5.1 / 5.2).

Simulates concurrent Minecraft 1.21.4 (protocol 769) bots that:
  - Complete offline login -> configuration -> play
  - Answer KeepAlive packets
  - Walk random vectors (forcing chunk loads across the world)
  - Send chat messages every 5 seconds
  - Periodically break/place blocks

When --spawn-server is passed, launches a local `mc_server` process with a
temporary data directory, evaluates the performance gate from
`analysis/latest.json` and post-disconnect RSS, and shuts down cleanly.
"""

from __future__ import annotations

import argparse
import asyncio
import json
import math
import os
import random
import signal
import socket
import struct
import subprocess
import sys
import tempfile
import time
import zlib
from dataclasses import dataclass, field
from pathlib import Path

PROTOCOL_VERSION = 769
ROOT = Path(__file__).resolve().parents[2]
DEFAULT_BINARY = ROOT / "target/release/mc_server"

# Login packets
LOGIN_SET_COMPRESSION = 0x03
LOGIN_SUCCESS = 0x02

# Configuration packets
CFG_FINISH = 0x03
CFG_ADD_RESOURCE_PACK = 0x09

# Play packets (protocol 769)
PLAY_CB_BLOCK_UPDATE = 0x09
PLAY_CB_DISCONNECT = 0x1D
PLAY_CB_KEEP_ALIVE = 0x27
PLAY_CB_SYSTEM_CHAT = 0x73

PLAY_SB_CHAT = 0x07
PLAY_SB_KEEP_ALIVE = 0x1A
PLAY_SB_MOVE_POS_ROT = 0x1D
PLAY_SB_PLAYER_ACTION = 0x28


def varint(value: int) -> bytes:
    if value < 0:
        value &= 0xFFFFFFFF
    out = bytearray()
    while True:
        part = value & 0x7F
        value >>= 7
        if value:
            out.append(part | 0x80)
        else:
            out.append(part)
            return bytes(out)


def read_varint_buf(data: bytes, offset: int = 0) -> tuple[int, int]:
    value = 0
    for index in range(5):
        if offset + index >= len(data):
            raise ValueError("truncated VarInt")
        byte = data[offset + index]
        value |= (byte & 0x7F) << (7 * index)
        if not (byte & 0x80):
            return value, offset + index + 1
    raise ValueError("VarInt too wide")


def encode_string(text: str) -> bytes:
    raw = text.encode("utf-8")
    return varint(len(raw)) + raw


def encode_block_pos(x: int, y: int, z: int) -> int:
    return ((x & 0x3FFFFFF) << 38) | ((z & 0x3FFFFFF) << 12) | (y & 0xFFF)


def encode_frame(body: bytes, threshold: int | None) -> bytes:
    if threshold is None:
        return varint(len(body)) + body
    if len(body) >= threshold:
        compressed = zlib.compress(body, level=4)
        payload = varint(len(body)) + compressed
    else:
        payload = varint(0) + body
    return varint(len(payload)) + payload


async def read_varint_stream(reader: asyncio.StreamReader) -> int:
    value = 0
    for index in range(5):
        byte = (await reader.readexactly(1))[0]
        value |= (byte & 0x7F) << (7 * index)
        if not (byte & 0x80):
            return value
    raise ValueError("stream VarInt too wide")


async def read_packet(
    reader: asyncio.StreamReader, threshold: int | None
) -> tuple[int, bytes]:
    frame_len = await read_varint_stream(reader)
    raw = await reader.readexactly(frame_len)
    if threshold is None:
        body = raw
    else:
        uncompressed_len, offset = read_varint_buf(raw, 0)
        rest = raw[offset:]
        if uncompressed_len == 0:
            body = rest
        else:
            body = zlib.decompress(rest)
    packet_id, offset = read_varint_buf(body, 0)
    return packet_id, body[offset:]


@dataclass
class StressStats:
    bots_connected: int = 0
    bots_failed: int = 0
    moves_sent: int = 0
    chats_sent: int = 0
    blocks_sent: int = 0
    packets_received: int = 0
    keepalives_answered: int = 0
    disconnects: int = 0
    errors: list[str] = field(default_factory=list)


async def run_bot(
    bot_id: int,
    host: str,
    port: int,
    duration: float,
    chat_interval: float,
    move_interval: float,
    start_barrier: asyncio.Event,
    stop_event: asyncio.Event,
    stats: StressStats,
) -> None:
    rng = random.Random(1000 + bot_id)
    username = f"Bot_{bot_id:03d}"
    threshold: int | None = None
    writer: asyncio.StreamWriter | None = None
    try:
        reader, writer = await asyncio.wait_for(
            asyncio.open_connection(host, port), timeout=10.0
        )
        sock = writer.get_extra_info("socket")
        if sock is not None:
            sock.setsockopt(socket.IPPROTO_TCP, socket.TCP_NODELAY, 1)

        # 1. Handshake (intent = Login = 2)
        hs = (
            varint(0)
            + varint(PROTOCOL_VERSION)
            + encode_string(host)
            + struct.pack(">H", port)
            + varint(2)
        )
        writer.write(encode_frame(hs, None))
        # 2. Login Start
        uuid_bytes = (bot_id + 1).to_bytes(16, "big")
        writer.write(encode_frame(varint(0) + encode_string(username) + uuid_bytes, None))
        await writer.drain()

        # 3. Login response loop -> Configuration -> Play
        in_config = False
        while True:
            pid, payload = await asyncio.wait_for(
                read_packet(reader, threshold), timeout=10.0
            )
            stats.packets_received += 1
            if not in_config:
                if pid == LOGIN_SET_COMPRESSION:
                    new_threshold, _ = read_varint_buf(payload, 0)
                    threshold = new_threshold if new_threshold >= 0 else None
                elif pid == LOGIN_SUCCESS:
                    writer.write(encode_frame(varint(0x03), threshold))
                    await writer.drain()
                    in_config = True
                elif pid == 0x00:
                    raise RuntimeError("login disconnected by server")
            else:
                if pid == CFG_ADD_RESOURCE_PACK:
                    continue
                if pid == CFG_FINISH:
                    writer.write(encode_frame(varint(CFG_FINISH), threshold))
                    await writer.drain()
                    break

        stats.bots_connected += 1
        await start_barrier.wait()

        x = float(rng.randint(-8, 8))
        y = 64.0
        z = float(rng.randint(-8, 8))
        angle = rng.uniform(0.0, math.tau)
        speed = 0.65

        async def receiver_loop() -> None:
            while not stop_event.is_set():
                try:
                    pid, payload = await asyncio.wait_for(
                        read_packet(reader, threshold), timeout=0.5
                    )
                except asyncio.TimeoutError:
                    continue
                except (asyncio.IncompleteReadError, ConnectionResetError):
                    if not stop_event.is_set():
                        stats.disconnects += 1
                    return
                stats.packets_received += 1
                if pid == PLAY_CB_KEEP_ALIVE:
                    ka_id = payload[:8]
                    writer.write(encode_frame(varint(PLAY_SB_KEEP_ALIVE) + ka_id, threshold))
                    await writer.drain()
                    stats.keepalives_answered += 1
                elif pid == PLAY_CB_DISCONNECT:
                    stats.disconnects += 1
                    return

        async def sender_loop() -> None:
            nonlocal x, z, angle
            end_time = time.monotonic() + duration
            next_chat = time.monotonic() + rng.uniform(0.5, chat_interval)
            next_move = time.monotonic()
            step = 0
            while not stop_event.is_set() and time.monotonic() < end_time:
                now = time.monotonic()
                if now >= next_move:
                    angle += rng.uniform(-0.35, 0.35)
                    x += math.cos(angle) * speed
                    z += math.sin(angle) * speed
                    yaw = math.degrees(angle) % 360.0
                    pkt = (
                        varint(PLAY_SB_MOVE_POS_ROT)
                        + struct.pack(">dddffB", x, y, z, yaw, 0.0, 1)
                    )
                    writer.write(encode_frame(pkt, threshold))
                    stats.moves_sent += 1
                    step += 1
                    if step % 20 == 0:
                        pos = encode_block_pos(int(x), 63, int(z))
                        act = (
                            varint(PLAY_SB_PLAYER_ACTION)
                            + varint(2)
                            + struct.pack(">Q", pos)
                            + bytes([1])
                            + varint(step)
                        )
                        writer.write(encode_frame(act, threshold))
                        stats.blocks_sent += 1
                    next_move = now + move_interval
                if now >= next_chat:
                    msg = f"ping from {username} step={step}"
                    writer.write(encode_frame(varint(PLAY_SB_CHAT) + encode_string(msg), threshold))
                    stats.chats_sent += 1
                    next_chat = now + chat_interval
                await writer.drain()
                await asyncio.sleep(0.05)

        recv_task = asyncio.create_task(receiver_loop())
        await sender_loop()
        recv_task.cancel()
    except Exception as exc:  # noqa: BLE001
        stats.bots_failed += 1
        if len(stats.errors) < 10:
            stats.errors.append(f"{username}: {exc}")
    finally:
        if writer is not None:
            writer.close()
            try:
                await writer.wait_closed()
            except OSError:
                pass


def free_port() -> int:
    with socket.socket(socket.AF_INET, socket.SOCK_STREAM) as sock:
        sock.bind(("127.0.0.1", 0))
        return int(sock.getsockname()[1])


def process_rss_mb(pid: int) -> float | None:
    try:
        out = subprocess.check_output(
            ["ps", "-o", "rss=", "-p", str(pid)], text=True, stderr=subprocess.DEVNULL
        ).strip()
        return float(out) / 1024.0 if out else None
    except (subprocess.SubprocessError, ValueError):
        return None


def wait_for_port(host: str, port: int, proc: subprocess.Popen[str] | None, timeout: float = 15.0) -> None:
    deadline = time.monotonic() + timeout
    while time.monotonic() < deadline:
        if proc is not None and proc.poll() is not None:
            raise RuntimeError(f"server exited early with code {proc.returncode}")
        try:
            with socket.create_connection((host, port), timeout=0.2):
                return
        except OSError:
            time.sleep(0.05)
    raise RuntimeError("server did not start listening before timeout")


async def run_stress(args: argparse.Namespace) -> int:
    proc: subprocess.Popen[str] | None = None
    temp_dir: tempfile.TemporaryDirectory[str] | None = None
    analysis_path: Path | None = Path(args.analysis_json) if args.analysis_json else None
    host = args.host
    port = args.port

    try:
        if args.spawn_server:
            temp_dir = tempfile.TemporaryDirectory(prefix="hybridmc-stress-")
            data_dir = Path(temp_dir.name)
            port = free_port()
            host = "127.0.0.1"
            analysis_path = data_dir / "analysis" / "latest.json"
            env = os.environ.copy()
            env.update(
                {
                    "SERVER_HOST": host,
                    "SERVER_PORT": str(port),
                    "SERVER_DATA_DIR": str(data_dir),
                    "ONLINE_MODE": "false",
                    "MAX_PLAYERS": str(max(60, args.bots)),
                    "MAX_CONNECTIONS": str(max(128, args.bots + 32)),
                    "ANALYSIS_ENABLED": "true",
                    "ANALYSIS_INTERVAL_SECS": "2",
                    "RSS_SAMPLE_INTERVAL_SECS": "2",
                    "STANDBY_IDLE_SECS": "5",
                    "RUST_LOG": "warn",
                }
            )
            if args.jvm:
                env["JVM_ENABLED"] = "true"
                env["SHIM_JAR_PATH"] = str(ROOT / "java_shim/build/libs/bukkit-shim.jar")
                env["JAVA_HOME"] = env.get(
                    "JAVA_HOME",
                    "/opt/homebrew/opt/openjdk@21/libexec/openjdk.jdk/Contents/Home",
                )
            proc = subprocess.Popen(
                [str(args.binary)],
                env=env,
                stdout=subprocess.PIPE,
                stderr=subprocess.STDOUT,
                text=True,
            )
            wait_for_port(host, port, proc)

        stats = StressStats()
        start_barrier = asyncio.Event()
        stop_event = asyncio.Event()

        tasks = [
            asyncio.create_task(
                run_bot(
                    bot_id=i,
                    host=host,
                    port=port,
                    duration=args.duration,
                    chat_interval=args.chat_interval,
                    move_interval=args.move_interval,
                    start_barrier=start_barrier,
                    stop_event=stop_event,
                    stats=stats,
                )
            )
            for i in range(args.bots)
        ]

        # Wait for all bots to finish login (up to 15s) then release walking/chat together.
        deadline = time.monotonic() + 15.0
        while stats.bots_connected + stats.bots_failed < args.bots and time.monotonic() < deadline:
            await asyncio.sleep(0.05)
        start_barrier.set()

        peak_rss_mb = 0.0
        while any(not t.done() for t in tasks):
            if proc is not None:
                rss = process_rss_mb(proc.pid)
                if rss is not None:
                    peak_rss_mb = max(peak_rss_mb, rss)
            await asyncio.sleep(0.5)

        stop_event.set()
        await asyncio.gather(*tasks, return_exceptions=True)

        # Wait briefly for analysis report and standby shrink.
        post_rss_mb: float | None = None
        if proc is not None:
            await asyncio.sleep(args.post_wait)
            post_rss_mb = process_rss_mb(proc.pid)

        report: dict | None = None
        if analysis_path and analysis_path.is_file():
            report = json.loads(analysis_path.read_text(encoding="utf-8"))

        print(f"=== Stress Bot Summary ({args.bots} bots, {args.duration:.1f}s) ===")
        print(f"  connected:          {stats.bots_connected}/{args.bots} (failed={stats.bots_failed})")
        print(f"  moves_sent:         {stats.moves_sent}")
        print(f"  chats_sent:         {stats.chats_sent}")
        print(f"  block_actions_sent: {stats.blocks_sent}")
        print(f"  packets_received:   {stats.packets_received}")
        print(f"  keepalives_ok:      {stats.keepalives_answered}")
        print(f"  mid_run_disconnects:{stats.disconnects}")
        if stats.errors:
            print(f"  sample_errors:      {stats.errors[:5]}")

        gate_ok = stats.bots_connected == args.bots and stats.disconnects == 0
        if report is not None:
            ticks = report.get("ticks", {})
            mem = report.get("memory", {})
            mean_ms = float(ticks.get("mspt_mean", 0.0))
            p99_ms = float(ticks.get("mspt_p99", 0.0))
            rep_peak_mb = float(mem.get("peak_rss_mb") or 0.0)
            if rep_peak_mb == 0.0 and mem.get("peak_rss_bytes"):
                rep_peak_mb = float(mem["peak_rss_bytes"]) / (1024.0 * 1024.0)
            peak_rss_mb = max(peak_rss_mb, rep_peak_mb)
            print("=== Performance Gate (Milestone 5.2) ===")
            print(f"  Mean MSPT:          {mean_ms:.3f} ms  (gate < 20.0 ms) -> {'PASS' if mean_ms < 20.0 else 'FAIL'}")
            print(f"  P99 MSPT:           {p99_ms:.3f} ms  (gate < 45.0 ms) -> {'PASS' if p99_ms < 45.0 else 'FAIL'}")
            print(f"  Peak RSS:           {peak_rss_mb:.1f} MiB (gate <= 5800 MiB) -> {'PASS' if peak_rss_mb <= 5800.0 else 'FAIL'}")
            if post_rss_mb is not None:
                print(f"  Post-dc RSS:        {post_rss_mb:.1f} MiB (gate <= 2100 MiB) -> {'PASS' if post_rss_mb <= 2100.0 else 'FAIL'}")
                gate_ok = gate_ok and post_rss_mb <= 2100.0
            gate_ok = gate_ok and mean_ms < 20.0 and p99_ms < 45.0 and peak_rss_mb <= 5800.0
            if args.report_out:
                Path(args.report_out).write_text(
                    json.dumps(
                        {
                            "bots": args.bots,
                            "duration_secs": args.duration,
                            "stats": stats.__dict__,
                            "analysis": report,
                            "peak_rss_mb": round(peak_rss_mb, 2),
                            "post_disconnect_rss_mb": round(post_rss_mb, 2)
                            if post_rss_mb is not None
                            else None,
                            "gate_passed": gate_ok,
                        },
                        indent=2,
                    ),
                    encoding="utf-8",
                )
        else:
            print("  (no analysis JSON found; run with --spawn-server or --analysis-json)")

        return 0 if gate_ok else 1
    finally:
        if proc is not None and proc.poll() is None:
            proc.send_signal(signal.SIGTERM)
            try:
                proc.wait(timeout=10)
            except subprocess.TimeoutExpired:
                proc.kill()
        if temp_dir is not None:
            temp_dir.cleanup()


def parse_args() -> argparse.Namespace:
    parser = argparse.ArgumentParser(description="HybridMC-RS 60-bot stress test")
    parser.add_argument("--host", default="127.0.0.1")
    parser.add_argument("--port", type=int, default=25565)
    parser.add_argument("--bots", type=int, default=60)
    parser.add_argument("--duration", type=float, default=20.0)
    parser.add_argument("--chat-interval", type=float, default=5.0)
    parser.add_argument("--move-interval", type=float, default=0.1)
    parser.add_argument("--post-wait", type=float, default=6.0)
    parser.add_argument("--spawn-server", action="store_true")
    parser.add_argument("--jvm", action="store_true", help="Enable embedded JVM during --spawn-server")
    parser.add_argument("--binary", type=Path, default=DEFAULT_BINARY)
    parser.add_argument("--analysis-json", default=None)
    parser.add_argument("--report-out", default=None)
    return parser.parse_args()


if __name__ == "__main__":
    raise SystemExit(asyncio.run(run_stress(parse_args())))
