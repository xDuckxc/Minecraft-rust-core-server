"""Minimal Source RCON client (stdlib only) for querying Purpur/Paper metrics."""

from __future__ import annotations

import re
import socket
import struct

_COLOR_CODE = re.compile(r"\u00a7[0-9a-fk-orA-FK-OR]")


class RconError(RuntimeError):
    pass


class RconClient:
    """One short-lived RCON connection. Use as a context manager."""

    def __init__(self, host: str, port: int, password: str, timeout: float = 4.0) -> None:
        self.host = host
        self.port = port
        self.timeout = timeout
        self._sock: socket.socket | None = None
        self._next_id = 1
        self._connect(password)

    def __enter__(self) -> "RconClient":
        return self

    def __exit__(self, *_exc: object) -> None:
        self.close()

    def close(self) -> None:
        if self._sock is not None:
            try:
                self._sock.close()
            except OSError:
                pass
            self._sock = None

    def _connect(self, password: str) -> None:
        sock = socket.create_connection((self.host, self.port), timeout=self.timeout)
        sock.settimeout(self.timeout)
        self._sock = sock
        request_id = self._send(3, password)
        _resp_id, _typ, body = self._recv()
        if body:
            raise RconError(f"RCON authentication failed: {body!r}")
        # Some servers reply with an extra empty SERVERDATA_AUTH_RESPONSE; the
        # request id mismatch is the failure signal, not the body.
        if _resp_id == -1:
            raise RconError("RCON authentication rejected")
        self._next_id = max(self._next_id, request_id + 1)

    def _send(self, packet_type: int, body: str) -> int:
        if self._sock is None:
            raise RconError("RCON connection is closed")
        request_id = self._next_id
        self._next_id += 1
        payload = struct.pack("<ii", request_id, packet_type) + body.encode("utf-8") + b"\x00\x00"
        self._sock.sendall(struct.pack("<i", len(payload)) + payload)
        return request_id

    def _recv_exact(self, size: int) -> bytes:
        assert self._sock is not None
        out = bytearray()
        while len(out) < size:
            chunk = self._sock.recv(size - len(out))
            if not chunk:
                raise RconError("RCON connection closed")
            out.extend(chunk)
        return bytes(out)

    def _recv(self) -> tuple[int, int, str]:
        (length,) = struct.unpack("<i", self._recv_exact(4))
        if length < 10 or length > 4 * 1024 * 1024:
            raise RconError(f"invalid RCON packet length {length}")
        data = self._recv_exact(length)
        resp_id, packet_type = struct.unpack("<ii", data[:8])
        body = data[8:-2].decode("utf-8", "replace")
        return resp_id, packet_type, body

    def command(self, command: str) -> str:
        """Run a server console command and return the raw response body."""
        request_id = self._send(2, command)
        resp_id, _typ, body = self._recv()
        if resp_id != request_id:
            raise RconError(f"RCON response id mismatch for {command!r}: {resp_id}")
        return body


def strip_colors(text: str) -> str:
    return _COLOR_CODE.sub("", text)
