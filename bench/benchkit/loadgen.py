"""Protocol load generators used by the benchmark scenarios.

All generators are pure Python stdlib and speak Minecraft 1.21.4 protocol 769
over loopback. They are intentionally symmetric: the same client code drives
HybridMC-RS and Purpur.
"""

from __future__ import annotations

import errno
import socket
import struct
import threading
import time
from collections import Counter

from .mcproto import BotSession, McConnection, ProtocolError, handshake_payload, status_cycle
from .stats import summarize


def _summarize_ms(values: list[float]) -> dict:
    return summarize(values)


def _errors(errors: Counter) -> list[dict]:
    return [{"error": key, "count": count} for key, count in errors.most_common()]


def _short_err(exc: BaseException) -> str:
    name = exc.__class__.__name__
    text = str(exc).strip().splitlines()[0] if str(exc).strip() else name
    return f"{name}: {text[:140]}"


def status_latency(
    host: str, port: int, duration_s: float, timeout: float = 5.0
) -> dict:
    """Sequential (1 client) status/ping latency baseline."""
    deadline = time.monotonic() + duration_s
    connects: list[float] = []
    statuses: list[float] = []
    pings: list[float] = []
    cycles: list[float] = []
    errors: Counter = Counter()
    status_snapshot: dict | None = None
    started = time.monotonic()
    while time.monotonic() < deadline:
        try:
            result = status_cycle(host, port, timeout=timeout, ping=True, parse_json=False)
            connects.append(result.connect_ms)
            statuses.append(result.status_ms)
            if result.ping_ms is not None:
                pings.append(result.ping_ms)
            cycles.append(result.cycle_ms)
        except (OSError, ProtocolError, ConnectionError) as exc:
            errors[_short_err(exc)] += 1
            if time.monotonic() >= deadline:
                break
    elapsed = max(time.monotonic() - started, 1e-9)
    if status_snapshot is None and not errors and cycles:
        try:
            probe = status_cycle(host, port, timeout=timeout, ping=True, parse_json=True)
            status_snapshot = probe.status
        except (OSError, ProtocolError, ConnectionError):
            pass
    ops = len(cycles)
    return {
        "workers": 1,
        "duration_secs": round(elapsed, 3),
        "ops": ops,
        "ops_per_sec": ops / elapsed,
        "error_count": sum(errors.values()),
        "errors": _errors(errors),
        "cycle_ms": _summarize_ms(cycles),
        "connect_ms": _summarize_ms(connects),
        "status_ms": _summarize_ms(statuses),
        "ping_ms": _summarize_ms(pings),
        "status_snapshot": status_snapshot,
    }


def status_throughput(
    host: str, port: int, workers: int, duration_s: float, timeout: float = 5.0
) -> dict:
    """Concurrent status ping flood: full connect -> status -> ping -> close cycles."""
    workers = max(1, workers)
    start_event = threading.Event()
    per_worker: list[dict] = [{} for _ in range(workers)]

    def run_worker(index: int) -> None:
        connects: list[float] = []
        statuses: list[float] = []
        pings: list[float] = []
        cycles: list[float] = []
        errors: Counter = Counter()
        start_event.wait()
        deadline = time.monotonic() + duration_s
        while time.monotonic() < deadline:
            try:
                result = status_cycle(host, port, timeout=timeout, ping=True, parse_json=False)
                connects.append(result.connect_ms)
                statuses.append(result.status_ms)
                if result.ping_ms is not None:
                    pings.append(result.ping_ms)
                cycles.append(result.cycle_ms)
            except (OSError, ProtocolError, ConnectionError) as exc:
                errors[_short_err(exc)] += 1
        per_worker[index] = {
            "connects": connects,
            "statuses": statuses,
            "pings": pings,
            "cycles": cycles,
            "errors": errors,
        }

    threads = [threading.Thread(target=run_worker, args=(i,), daemon=True) for i in range(workers)]
    for thread in threads:
        thread.start()
    started = time.monotonic()
    start_event.set()
    for thread in threads:
        thread.join()
    elapsed = max(time.monotonic() - started, 1e-9)

    connects: list[float] = []
    statuses: list[float] = []
    pings: list[float] = []
    cycles: list[float] = []
    errors: Counter = Counter()
    for shard in per_worker:
        connects.extend(shard.get("connects", []))
        statuses.extend(shard.get("statuses", []))
        pings.extend(shard.get("pings", []))
        cycles.extend(shard.get("cycles", []))
        errors.update(shard.get("errors", Counter()))
    ops = len(cycles)
    return {
        "workers": workers,
        "duration_secs": round(elapsed, 3),
        "ops": ops,
        "ops_per_sec": ops / elapsed,
        "error_count": sum(errors.values()),
        "errors": _errors(errors),
        "cycle_ms": _summarize_ms(cycles),
        "connect_ms": _summarize_ms(connects),
        "status_ms": _summarize_ms(statuses),
        "ping_ms": _summarize_ms(pings),
    }


def _churn_worker(
    index: int,
    host: str,
    port: int,
    duration_s: float,
    timeout: float,
    start_event: threading.Event,
    output: list[dict],
) -> None:
    connects: list[float] = []
    responses: list[float] = []
    errors: Counter = Counter()
    resource_errors = 0
    start_event.wait()
    deadline = time.monotonic() + duration_s
    handshake = handshake_payload(host, port, 1)
    while time.monotonic() < deadline:
        started = time.perf_counter()
        conn: McConnection | None = None
        try:
            conn = McConnection(host, port, timeout=timeout)
            # Close with RST (SO_LINGER=0) after the response so rapid churn
            # does not exhaust the client's ephemeral ports via TIME_WAIT;
            # otherwise the generator, not the server, becomes the bottleneck
            # (EADDRNOTAVAIL) after ~15k connect/close cycles.
            try:
                conn.sock.setsockopt(
                    socket.SOL_SOCKET, socket.SO_LINGER, struct.pack("ii", 1, 0)
                )
            except OSError:
                pass
            connected = time.perf_counter()
            conn.send_packet(0x00, handshake)
            conn.send_packet(0x00)
            packet_id, _payload = conn.read_packet()
            answered = time.perf_counter()
            if packet_id != 0x00:
                raise ProtocolError(f"unexpected status packet 0x{packet_id:02x}")
            connects.append((connected - started) * 1000.0)
            responses.append((answered - connected) * 1000.0)
        except OSError as exc:
            if exc.errno == errno.EADDRNOTAVAIL:
                resource_errors += 1
                time.sleep(0.01)
            else:
                errors[_short_err(exc)] += 1
        except (ProtocolError, ConnectionError) as exc:
            errors[_short_err(exc)] += 1
        finally:
            if conn is not None:
                conn.close()
    output[index] = {
        "connects": connects,
        "responses": responses,
        "errors": errors,
        "resource_errors": resource_errors,
    }


def connection_churn(
    host: str, port: int, workers: int, duration_s: float, timeout: float = 5.0
) -> dict:
    """Rapid connect -> status -> close churn, followed by a recovery probe."""
    workers = max(1, workers)
    start_event = threading.Event()
    per_worker: list[dict] = [{} for _ in range(workers)]
    threads = [
        threading.Thread(
            target=_churn_worker,
            args=(i, host, port, duration_s, timeout, start_event, per_worker),
            daemon=True,
        )
        for i in range(workers)
    ]
    for thread in threads:
        thread.start()
    started = time.monotonic()
    start_event.set()
    for thread in threads:
        thread.join()
    elapsed = max(time.monotonic() - started, 1e-9)

    connects: list[float] = []
    responses: list[float] = []
    errors: Counter = Counter()
    resource_errors = 0
    for shard in per_worker:
        connects.extend(shard.get("connects", []))
        responses.extend(shard.get("responses", []))
        errors.update(shard.get("errors", Counter()))
        resource_errors += int(shard.get("resource_errors", 0))
    ops = len(connects)
    # Recovery probe: 10 sequential status cycles after the churn.
    probe_cycles: list[float] = []
    probe_statuses: list[float] = []
    probe_errors = 0
    for _ in range(10):
        for attempt in range(3):
            try:
                probe = status_cycle(host, port, timeout=timeout, ping=True, parse_json=False)
                probe_cycles.append(probe.cycle_ms)
                probe_statuses.append(probe.status_ms)
                break
            except (ProtocolError, ConnectionError) as exc:
                probe_errors += 1
                errors[f"probe/{_short_err(exc)}"] += 1
                break
            except OSError as exc:
                if exc.errno == errno.EADDRNOTAVAIL and attempt < 2:
                    time.sleep(0.25)
                    continue
                probe_errors += 1
                errors[f"probe/{_short_err(exc)}"] += 1
                break
    return {
        "workers": workers,
        "duration_secs": round(elapsed, 3),
        "ops": ops,
        "ops_per_sec": ops / elapsed,
        "error_count": sum(errors.values()),
        "client_resource_errors": resource_errors,
        "errors": _errors(errors),
        "connect_ms": _summarize_ms(connects),
        "response_ms": _summarize_ms(responses),
        "post_churn_cycles": len(probe_cycles),
        "post_churn_probe_errors": probe_errors,
        "post_churn_cycle_ms": _summarize_ms(probe_cycles),
        "post_churn_status_ms": _summarize_ms(probe_statuses),
    }


class LoginController:
    """Spawns `players` concurrent offline-mode bots that join and hold in play."""

    def __init__(
        self,
        host: str,
        port: int,
        players: int,
        timeout: float = 60.0,
        name_prefix: str = "Bench",
    ) -> None:
        self.host = host
        self.port = port
        self.players = players
        self.timeout = timeout
        self.name_prefix = name_prefix
        self._start = threading.Event()
        self._release = threading.Event()
        self._threads: list[threading.Thread] = []
        self.bots: list[BotSession | None] = [None] * players
        self.results: list = []
        self._results_lock = threading.Lock()
        self.join_started = 0.0
        self.join_finished = 0.0

    def _run_bot(self, index: int) -> None:
        username = f"{self.name_prefix}{index:02d}"[:16]
        self._start.wait()
        bot = BotSession(self.host, self.port, username, timeout=self.timeout)
        self.bots[index] = bot
        result = bot.login_to_play()
        if result.ok:
            bot.start_pump()
        with self._results_lock:
            self.results.append(result)
        self._release.wait()
        bot.close()

    def start(self) -> None:
        self.join_started = time.perf_counter()
        for index in range(self.players):
            thread = threading.Thread(
                target=self._run_bot, args=(index,), name=f"login-bot-{index}", daemon=True
            )
            self._threads.append(thread)
            thread.start()
        self._start.set()

    def wait_for_logins(self, timeout_s: float) -> tuple[float, bool]:
        """Wait until every bot succeeded/failed or timeout; returns (secs, all_done)."""
        deadline = self.join_started + timeout_s
        while time.perf_counter() < deadline:
            with self._results_lock:
                done = len(self.results)
            if done >= self.players:
                self.join_finished = time.perf_counter()
                return self.join_finished - self.join_started, True
            time.sleep(0.02)
        self.join_finished = time.perf_counter()
        return timeout_s, False

    def snapshot_progress(self) -> dict:
        with self._results_lock:
            results = list(self.results)
        ok = sum(1 for r in results if r.ok)
        return {"finished": len(results), "ok": ok, "failed": len(results) - ok}

    def release(self) -> float:
        """Close all bots and wait for their threads; returns close duration."""
        started = time.perf_counter()
        self._release.set()
        for thread in self._threads:
            thread.join(timeout=3.0)
        return time.perf_counter() - started


def summarize_bot_results(results: list, players: int, join_elapsed: float) -> dict:
    """Aggregate BotResult timings into the login/hold load section."""
    succeeded = [r for r in results if r.ok]
    failed = [r for r in results if not r.ok]
    errors: Counter = Counter()
    for r in failed:
        errors[(r.error or "unknown error")[:140]] += 1
    missing = max(players - len(results), 0)
    if missing:
        errors["still in login at timeout"] += missing
    login_ms = [r.login_ms for r in succeeded if r.login_ms is not None]
    config_ms = [r.config_ms for r in succeeded if r.config_ms is not None]
    play_ms = [r.play_ms for r in succeeded if r.play_ms is not None]
    failed_total = players - len(succeeded)
    all_joined = len(succeeded) == players and players > 0
    return {
        "players": players,
        "succeeded": len(succeeded),
        "failed": failed_total,
        "success_rate": (len(succeeded) / players) if players else 0.0,
        "all_joined": all_joined,
        "time_to_all_play_secs": join_elapsed if all_joined else None,
        "login_throughput_per_sec": (len(succeeded) / join_elapsed) if join_elapsed > 0 else 0.0,
        "login_ms": _summarize_ms(login_ms),
        "config_ms": _summarize_ms(config_ms),
        "total_to_play_ms": _summarize_ms(play_ms),
        "errors": _errors(errors),
    }
