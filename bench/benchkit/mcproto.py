"""Minimal Minecraft Java Edition 1.21.4 (protocol 769) client primitives.

Only the packets needed by the benchmark are implemented:

* status: handshake -> status request -> status response -> ping -> pong
* offline login: login start -> set compression -> login success ->
  login acknowledged -> configuration (known packs / finish) -> play
* play: keep-alive responses and disconnect detection

Framing, compression (zlib threshold) and VarInts follow the same wire format
as `mc_protocol::frame` in the Rust workspace, so the same client can talk to
HybridMC-RS, Purpur, Paper or vanilla servers.
"""

from __future__ import annotations

import hashlib
import json
import socket
import struct
import threading
import time
import zlib
from dataclasses import dataclass, field

PROTOCOL_VERSION = 769
GAME_VERSION = "1.21.4"
MAX_PACKET_SIZE = 2_097_152
ZLIB_LEVEL = 4

# Login clientbound
LOGIN_DISCONNECT = 0x00
LOGIN_ENCRYPTION_REQUEST = 0x01
LOGIN_SUCCESS = 0x02
LOGIN_SET_COMPRESSION = 0x03
LOGIN_PLUGIN_REQUEST = 0x04
LOGIN_COOKIE_REQUEST = 0x05

# Configuration clientbound
CFG_COOKIE_REQUEST = 0x00
CFG_DISCONNECT = 0x02
CFG_FINISH_CONFIGURATION = 0x03
CFG_KEEP_ALIVE = 0x04
CFG_PING = 0x05
CFG_ADD_RESOURCE_PACK = 0x09
CFG_TRANSFER = 0x0B
CFG_SELECT_KNOWN_PACKS = 0x0E

# Configuration serverbound
CFG_SB_COOKIE_RESPONSE = 0x01
CFG_SB_FINISH_CONFIGURATION = 0x03
CFG_SB_KEEP_ALIVE = 0x04
CFG_SB_PONG = 0x05
CFG_SB_RESOURCE_PACK_RESPONSE = 0x06
CFG_SB_SELECT_KNOWN_PACKS = 0x07

# Play
PLAY_CLIENTBOUND_KEEP_ALIVE = 0x27
PLAY_CLIENTBOUND_DISCONNECT = 0x1D
PLAY_SERVERBOUND_KEEP_ALIVE = 0x1A


class ProtocolError(RuntimeError):
    pass


def encode_varint(value: int) -> bytes:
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


def decode_varint(data: bytes, offset: int = 0) -> tuple[int, int]:
    value = 0
    for index in range(5):
        if offset + index >= len(data):
            raise ProtocolError("truncated VarInt")
        byte = data[offset + index]
        value |= (byte & 0x7F) << (7 * index)
        if not byte & 0x80:
            return value, offset + index + 1
    raise ProtocolError("VarInt too wide")


def encode_string(text: str) -> bytes:
    raw = text.encode("utf-8")
    return encode_varint(len(raw)) + raw


def decode_string(data: bytes, offset: int = 0, max_len: int = 32767) -> tuple[str, int]:
    length, offset = decode_varint(data, offset)
    if length < 0 or length > max_len * 4:
        raise ProtocolError(f"invalid string length {length}")
    end = offset + length
    if end > len(data):
        raise ProtocolError("truncated string")
    return data[offset:end].decode("utf-8", "replace"), end


def offline_uuid_bytes(username: str) -> bytes:
    digest = bytearray(hashlib.md5(f"OfflinePlayer:{username}".encode()).digest())
    digest[6] = (digest[6] & 0x0F) | 0x30
    digest[8] = (digest[8] & 0x3F) | 0x80
    return bytes(digest)


class McConnection:
    """Blocking socket with Minecraft frame/VarInt handling."""

    def __init__(self, host: str, port: int, timeout: float = 5.0) -> None:
        self.sock = socket.create_connection((host, port), timeout=timeout)
        self.sock.setsockopt(socket.IPPROTO_TCP, socket.TCP_NODELAY, 1)
        self.sock.settimeout(timeout)
        self._buf = bytearray()
        self.compression_threshold: int | None = None
        self.packets_received = 0
        self.bytes_received = 0

    def close(self) -> None:
        try:
            self.sock.close()
        except OSError:
            pass

    def settimeout(self, timeout: float | None) -> None:
        self.sock.settimeout(timeout)

    def _fill(self, need: int) -> None:
        while len(self._buf) < need:
            chunk = self.sock.recv(max(4096, need - len(self._buf)))
            if not chunk:
                raise ConnectionError("connection closed by server")
            self._buf.extend(chunk)
            self.bytes_received += len(chunk)

    def _read_exact(self, size: int) -> bytes:
        self._fill(size)
        out = bytes(self._buf[:size])
        del self._buf[:size]
        return out

    def _read_varint_socket(self, max_bytes: int = 5) -> int:
        value = 0
        for index in range(max_bytes):
            self._fill(1)
            byte = self._buf[0]
            del self._buf[0]
            value |= (byte & 0x7F) << (7 * index)
            if not byte & 0x80:
                return value
        raise ProtocolError("VarInt too wide")

    def send_packet(self, packet_id: int, payload: bytes = b"") -> None:
        body = encode_varint(packet_id) + payload
        if self.compression_threshold is None:
            frame = encode_varint(len(body)) + body
        else:
            if len(body) >= self.compression_threshold:
                inner = encode_varint(len(body)) + zlib.compress(body, ZLIB_LEVEL)
            else:
                inner = b"\x00" + body
            if len(inner) > MAX_PACKET_SIZE:
                raise ProtocolError("outbound packet too large")
            frame = encode_varint(len(inner)) + inner
        self.sock.sendall(frame)

    def read_packet(
        self, skip_compressed_larger_than: int | None = None, skip_compressed: bool = False
    ) -> tuple[int | None, bytes]:
        """Read one packet body.

        With `skip_compressed_larger_than=N`, compressed packets whose declared
        uncompressed size exceeds N are discarded without inflating them
        (returns `(None, b"")`). This keeps idle bots cheap in play state while
        still decoding small packets such as keep-alive.
        """
        length = self._read_varint_socket(3)
        if length <= 0 or length > MAX_PACKET_SIZE:
            raise ProtocolError(f"invalid frame length {length}")
        frame = self._read_exact(length)
        if self.compression_threshold is not None:
            raw_len, offset = decode_varint(frame, 0)
            if raw_len == 0:
                body = frame[offset:]
            else:
                if skip_compressed or (
                    skip_compressed_larger_than is not None
                    and raw_len > skip_compressed_larger_than
                ):
                    return None, b""
                compressed = frame[offset:]
                try:
                    body = zlib.decompress(compressed)
                except zlib.error as exc:
                    raise ProtocolError(f"zlib error: {exc}") from exc
                if len(body) != raw_len:
                    raise ProtocolError(
                        f"uncompressed length mismatch: declared {raw_len}, got {len(body)}"
                    )
        else:
            body = frame
        if not body:
            raise ProtocolError("empty packet body")
        packet_id, offset = decode_varint(body, 0)
        self.packets_received += 1
        return packet_id, body[offset:]


@dataclass
class StatusResult:
    connect_ms: float
    status_ms: float
    ping_ms: float | None
    cycle_ms: float
    status: dict | None = None


def status_request_bytes(host: str, port: int) -> bytes:
    payload = (
        encode_varint(PROTOCOL_VERSION)
        + encode_string(host)
        + struct.pack(">H", port)
        + encode_varint(1)
    )
    return payload


def handshake_payload(host: str, port: int, next_state: int) -> bytes:
    return (
        encode_varint(PROTOCOL_VERSION)
        + encode_string(host)
        + struct.pack(">H", port)
        + encode_varint(next_state)
    )


def status_cycle(
    host: str,
    port: int,
    timeout: float = 5.0,
    ping: bool = True,
    parse_json: bool = True,
) -> StatusResult:
    """Full server-list ping cycle on a fresh TCP connection."""
    started = time.perf_counter()
    conn = McConnection(host, port, timeout=timeout)
    try:
        connected = time.perf_counter()
        conn.send_packet(0x00, handshake_payload(host, port, 1))
        requested = time.perf_counter()
        conn.send_packet(0x00)
        packet_id, payload = conn.read_packet()
        answered = time.perf_counter()
        if packet_id != 0x00:
            raise ProtocolError(f"expected status response 0x00, got 0x{packet_id:02x}")
        status_doc: dict | None = None
        if parse_json:
            json_len, offset = decode_varint(payload, 0)
            raw = payload[offset : offset + json_len]
            if len(raw) != json_len:
                raise ProtocolError("truncated status JSON")
            status_doc = json.loads(raw.decode("utf-8"))
        status_ms = (answered - requested) * 1000.0
        ping_ms: float | None = None
        if ping:
            sent_ping = time.perf_counter()
            stamp = 0x1234_5678_9ABC_DEF0
            conn.send_packet(0x01, struct.pack(">q", stamp))
            pong_id, pong = conn.read_packet()
            pong_at = time.perf_counter()
            if pong_id != 0x01:
                raise ProtocolError(f"expected pong 0x01, got 0x{pong_id:02x}")
            if len(pong) < 8 or struct.unpack(">q", pong[:8])[0] != stamp:
                raise ProtocolError("ping/pong payload mismatch")
            ping_ms = (pong_at - sent_ping) * 1000.0
        finished = time.perf_counter()
        return StatusResult(
            connect_ms=(connected - started) * 1000.0,
            status_ms=status_ms,
            ping_ms=ping_ms,
            cycle_ms=(finished - started) * 1000.0,
            status=status_doc,
        )
    finally:
        conn.close()


@dataclass
class BotResult:
    username: str
    ok: bool = False
    error: str | None = None
    login_ms: float | None = None
    config_ms: float | None = None
    play_ms: float | None = None
    keepalive_replies: int = 0
    disconnect_reason: str | None = None
    packets_at_play: int = 0
    bytes_at_play: int = 0


class BotSession:
    """One offline-mode client that reaches play state and answers keep-alives."""

    def __init__(
        self,
        host: str,
        port: int,
        username: str,
        timeout: float = 20.0,
        protocol: int = PROTOCOL_VERSION,
    ) -> None:
        self.host = host
        self.port = port
        self.username = username
        self.timeout = timeout
        self.protocol = protocol
        self.conn: McConnection | None = None
        self.result = BotResult(username=username)
        self._pump_thread: threading.Thread | None = None
        self._closed = threading.Event()
        self._connected = False

    def close(self) -> None:
        self._closed.set()
        if self.conn is not None:
            self.conn.close()
        if self._pump_thread is not None and self._pump_thread.is_alive():
            self._pump_thread.join(timeout=2.0)
            self._pump_thread = None
        self._connected = False

    def login_to_play(self) -> BotResult:
        started = time.perf_counter()
        try:
            conn = McConnection(self.host, self.port, timeout=self.timeout)
            self.conn = conn
            conn.send_packet(0x00, handshake_payload(self.host, self.port, 2))
            conn.send_packet(
                0x00,
                encode_string(self.username) + offline_uuid_bytes(self.username),
            )
            deadline = started + self.timeout
            # --- Login state ---
            while True:
                if time.perf_counter() > deadline:
                    raise ProtocolError("login timed out")
                packet_id, payload = conn.read_packet()
                if packet_id == LOGIN_SET_COMPRESSION:
                    threshold, _ = decode_varint(payload, 0)
                    conn.compression_threshold = threshold
                elif packet_id == LOGIN_SUCCESS:
                    self.result.login_ms = (time.perf_counter() - started) * 1000.0
                    conn.send_packet(0x03)  # Login Acknowledged
                    break
                elif packet_id == LOGIN_DISCONNECT:
                    raise ProtocolError(f"login disconnect: {_describe_text(payload)}")
                elif packet_id == LOGIN_ENCRYPTION_REQUEST:
                    raise ProtocolError("server is in online-mode (encryption requested)")
                elif packet_id == LOGIN_PLUGIN_REQUEST:
                    message_id, offset = decode_varint(payload, 0)
                    conn.send_packet(0x02, encode_varint(message_id) + b"\x00")
                elif packet_id == LOGIN_COOKIE_REQUEST:
                    conn.send_packet(0x04, payload + b"\x00")
                else:
                    raise ProtocolError(f"unexpected login packet 0x{packet_id:02x}")
            # --- Configuration state ---
            while True:
                if time.perf_counter() > deadline:
                    raise ProtocolError("configuration timed out")
                packet_id, payload = conn.read_packet()
                if packet_id == CFG_FINISH_CONFIGURATION:
                    conn.send_packet(CFG_SB_FINISH_CONFIGURATION)
                    break
                elif packet_id == CFG_SELECT_KNOWN_PACKS:
                    conn.send_packet(CFG_SB_SELECT_KNOWN_PACKS, encode_varint(0))
                elif packet_id == CFG_KEEP_ALIVE:
                    conn.send_packet(CFG_SB_KEEP_ALIVE, payload)
                elif packet_id == CFG_PING:
                    conn.send_packet(CFG_SB_PONG, payload)
                elif packet_id == CFG_COOKIE_REQUEST:
                    conn.send_packet(CFG_SB_COOKIE_RESPONSE, payload + b"\x00")
                elif packet_id == CFG_ADD_RESOURCE_PACK:
                    pack_id = payload[:16]
                    conn.send_packet(CFG_SB_RESOURCE_PACK_RESPONSE, pack_id + encode_varint(3))
                elif packet_id == CFG_DISCONNECT:
                    raise ProtocolError(f"configuration disconnect: {_describe_text(payload)}")
                elif packet_id == CFG_TRANSFER:
                    raise ProtocolError("server requested transfer during configuration")
                # registry_data, tags, feature flags, custom payload, links: ignore
            now = time.perf_counter()
            self.result.config_ms = (now - started) * 1000.0
            self.result.play_ms = self.result.config_ms
            self.result.packets_at_play = conn.packets_received
            self.result.bytes_at_play = conn.bytes_received
            self.result.ok = True
            self._connected = True
            return self.result
        except (OSError, ProtocolError, ConnectionError) as exc:
            err = self.result.error or exc
            self.result.ok = False
            self.result.error = _short_error(err)
            self.close()
            return self.result

    def start_pump(self) -> None:
        """Answer keep-alives (and notice disconnects) while the bot idles."""
        if not self._connected or self._pump_thread is not None:
            return
        assert self.conn is not None
        self.conn.settimeout(None)
        self._pump_thread = threading.Thread(target=self._pump, name=f"bot-{self.username}", daemon=True)
        self._pump_thread.start()

    def _pump(self) -> None:
        conn = self.conn
        if conn is None:
            return
        try:
            while not self._closed.is_set():
                # Large compressed play packets (chunks, light) are skipped
                # without inflating them; small packets (keep-alive) are parsed.
                packet_id, payload = conn.read_packet(skip_compressed_larger_than=2048)
                if packet_id is None:
                    continue
                if packet_id == PLAY_CLIENTBOUND_KEEP_ALIVE:
                    conn.send_packet(PLAY_SERVERBOUND_KEEP_ALIVE, payload)
                    self.result.keepalive_replies += 1
                elif packet_id == PLAY_CLIENTBOUND_DISCONNECT:
                    self.result.disconnect_reason = _describe_text(payload)
                    break
        except (OSError, ConnectionError, ProtocolError, zlib.error):
            pass
        finally:
            self._connected = False


def _describe_text(payload: bytes) -> str:
    """Best-effort decode of a disconnect payload (NBT or JSON text)."""
    try:
        text = payload.decode("utf-8", "replace")
        return text[:240]
    except Exception:  # pragma: no cover - defensive
        return repr(payload[:80])


def _short_error(exc: BaseException | str) -> str:
    text = str(exc) or exc.__class__.__name__
    return f"{exc.__class__.__name__ if isinstance(exc, BaseException) else 'Error'}: {text[:200]}"


def parse_status_snapshot(status: dict) -> dict:
    """Extract the comparable fields from a status response."""
    version = status.get("version") or {}
    players = status.get("players") or {}
    description = status.get("description")
    motd = description.get("text") if isinstance(description, dict) else str(description)
    return {
        "version_name": version.get("name"),
        "protocol": version.get("protocol"),
        "players_max": players.get("max"),
        "players_online": players.get("online"),
        "motd": motd,
    }
