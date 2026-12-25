#!/usr/bin/env python3
"""Local end-to-end smoke test for the HybridMC-RS release binary.

This test never contacts Railway or any external service. It starts a local
server with a temporary data directory, verifies the Minecraft status/ping
protocol and analysis report, then sends SIGTERM for graceful shutdown.
"""

from __future__ import annotations

import json
import os
import signal
import socket
import struct
import subprocess
import sys
import tempfile
import time
from pathlib import Path


ROOT = Path(__file__).resolve().parents[1]
BINARY = Path(os.environ.get("HYBRIDMC_BINARY", ROOT / "target/debug/mc_server"))
TIMEOUT_SECS = 10


def varint(value: int) -> bytes:
    out = bytearray()
    while True:
        part = value & 0x7F
        value >>= 7
        out.append(part | 0x80 if value else part)
        if not value:
            return bytes(out)


def recv_exact(sock: socket.socket, size: int) -> bytes:
    out = bytearray()
    while len(out) < size:
        part = sock.recv(size - len(out))
        if not part:
            raise RuntimeError("server closed the TCP connection unexpectedly")
        out.extend(part)
    return bytes(out)


def read_varint(data: bytes, offset: int = 0) -> tuple[int, int]:
    value = 0
    for index in range(5):
        byte = data[offset + index]
        value |= (byte & 0x7F) << (7 * index)
        if not byte & 0x80:
            return value, offset + index + 1
    raise RuntimeError("VarInt is too wide")


def recv_frame(sock: socket.socket) -> bytes:
    prefix = bytearray()
    while len(prefix) < 3:
        prefix.extend(recv_exact(sock, 1))
        if not prefix[-1] & 0x80:
            length, _ = read_varint(bytes(prefix))
            return recv_exact(sock, length)
    raise RuntimeError("frame length VarInt is too wide")


def free_loopback_port() -> int:
    with socket.socket(socket.AF_INET, socket.SOCK_STREAM) as sock:
        sock.bind(("127.0.0.1", 0))
        return int(sock.getsockname()[1])


def await_listening(port: int, process: subprocess.Popen[str]) -> None:
    deadline = time.monotonic() + TIMEOUT_SECS
    while time.monotonic() < deadline:
        if process.poll() is not None:
            raise RuntimeError(f"server exited early with code {process.returncode}")
        try:
            with socket.create_connection(("127.0.0.1", port), timeout=0.2):
                return
        except OSError:
            time.sleep(0.05)
    raise RuntimeError("server did not listen before timeout")


def status_and_ping(port: int) -> None:
    with socket.create_connection(("127.0.0.1", port), timeout=TIMEOUT_SECS) as sock:
        host = b"127.0.0.1"
        handshake = varint(0) + varint(769) + varint(len(host)) + host + struct.pack(
            ">H", port
        ) + varint(1)
        sock.sendall(varint(len(handshake)) + handshake)
        sock.sendall(varint(1) + varint(0))
        body = recv_frame(sock)
        packet_id, offset = read_varint(body)
        if packet_id != 0:
            raise RuntimeError(f"expected status response packet 0, got {packet_id}")
        json_length, offset = read_varint(body, offset)
        status = json.loads(body[offset : offset + json_length])
        if status["version"]["protocol"] != 769:
            raise RuntimeError(f"unexpected protocol: {status['version']}")
        if status["description"]["text"] != "HybridMC-RS local system test":
            raise RuntimeError(f"unexpected MOTD: {status['description']}")

        timestamp = 123456789
        ping = varint(1) + struct.pack(">q", timestamp)
        sock.sendall(varint(len(ping)) + ping)
        pong = recv_frame(sock)
        packet_id, offset = read_varint(pong)
        if packet_id != 1 or struct.unpack(">q", pong[offset : offset + 8])[0] != timestamp:
            raise RuntimeError("Ping/Pong did not round-trip")


def await_report(path: Path) -> dict[str, object]:
    deadline = time.monotonic() + TIMEOUT_SECS
    while time.monotonic() < deadline:
        if path.is_file():
            report = json.loads(path.read_text(encoding="utf-8"))
            if report.get("schema_version") == 1 and report["traffic"]["packets_in_total"] >= 2:
                return report
        time.sleep(0.05)
    raise RuntimeError(f"analysis report was not written at {path}")


def main() -> int:
    if not BINARY.is_file():
        print(f"missing server binary: {BINARY}; run `cargo build -p mc_server` first", file=sys.stderr)
        return 2

    try:
        port = free_loopback_port()
    except OSError as err:
        print(f"cannot bind a local TCP port for the system test: {err}", file=sys.stderr)
        return 2
    with tempfile.TemporaryDirectory(prefix="hybridmc-system-test-") as temp_dir:
        data_dir = Path(temp_dir)
        env = os.environ | {
            "SERVER_HOST": "127.0.0.1",
            "SERVER_PORT": str(port),
            "SERVER_DATA_DIR": str(data_dir),
            "MOTD": "HybridMC-RS local system test",
            "ANALYSIS_ENABLED": "true",
            "ANALYSIS_INTERVAL_SECS": "1",
            "RUST_LOG": "warn",
        }
        process = subprocess.Popen([str(BINARY)], cwd=ROOT, env=env, text=True)
        try:
            await_listening(port, process)
            status_and_ping(port)
            report = await_report(data_dir / "analysis/latest.json")
            process.send_signal(signal.SIGTERM)
            process.wait(timeout=TIMEOUT_SECS)
            if process.returncode != 0:
                raise RuntimeError(f"server shutdown failed with code {process.returncode}")
        except Exception:
            process.kill()
            process.wait(timeout=TIMEOUT_SECS)
            raise

    print(
        "local system test passed: status/ping, analysis report, graceful SIGTERM "
        f"(packets_in={report['traffic']['packets_in_total']})"
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
