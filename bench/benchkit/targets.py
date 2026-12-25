"""Server-target adapters: HybridMC-RS and Purpur behind one launch interface.

Each adapter knows how to prepare files, launch the server, detect readiness and
read internal telemetry (HybridMC-RS: `analysis/latest.json`; Purpur: RCON
`mspt` / `tps` / `list`). Both emit the same normalized internal metric keys so
the comparison layer never branches on target names.
"""

from __future__ import annotations

import hashlib
import json
import os
import re
import secrets
import shutil
import socket
import subprocess
import time
import urllib.request
from dataclasses import dataclass, field
from pathlib import Path

from .mcproto import (
    ProtocolError,
    parse_status_snapshot,
    status_cycle,
)
from .rcon import RconClient, RconError, strip_colors
from .sampler import read_process_sample

PURPUR_DOWNLOAD_URL = "https://api.purpurmc.org/v2/purpur/{version}/latest/download"

_TAG_RE = re.compile(r"\x1b\[[0-9;]*m")
_TRIPLET_RE = re.compile(r"(\d+(?:\.\d+)?)\s*/\s*(\d+(?:\.\d+)?)\s*/\s*(\d+(?:\.\d+)?)")

CAPABILITIES = {
    "hybridmc": {
        "status_ping": True,
        "offline_login": True,
        "vanilla_client_join": False,
        "chunks_and_join_game": False,
        "entity_block_simulation": False,
        "bukkit_plugins": False,
        "online_mode": False,
        "standby_hibernation": True,
        "rss_soft_throttling": True,
    },
    "purpur": {
        "status_ping": True,
        "offline_login": True,
        "vanilla_client_join": True,
        "chunks_and_join_game": True,
        "entity_block_simulation": True,
        "bukkit_plugins": True,
        "online_mode": True,
        "standby_hibernation": False,
        "rss_soft_throttling": False,
    },
}


def capabilities_for(key: str) -> dict:
    return dict(CAPABILITIES.get(key, {}))


# --------------------------------------------------------------------------- #
# shared helpers
# --------------------------------------------------------------------------- #


def wait_tcp(host: str, port: int, proc: subprocess.Popen, timeout: float) -> float:
    """Wait until the process accepts TCP connections; returns seconds elapsed."""
    started = time.perf_counter()
    deadline = started + timeout
    while time.perf_counter() < deadline:
        if proc.poll() is not None:
            raise RuntimeError(f"server exited early with code {proc.returncode}")
        try:
            with socket.create_connection((host, port), timeout=0.25):
                return time.perf_counter() - started
        except OSError:
            time.sleep(0.02)
    raise TimeoutError(f"server did not listen on {host}:{port} within {timeout:.0f}s")


def read_text_or_empty(path: Path) -> str:
    try:
        return path.read_text(encoding="utf-8", errors="replace")
    except OSError:
        return ""


def log_size(path: Path) -> int:
    try:
        return path.stat().st_size
    except OSError:
        return 0


def read_log_after(path: Path, offset: int) -> str:
    try:
        with path.open("rb") as handle:
            handle.seek(offset)
            return handle.read().decode("utf-8", "replace")
    except OSError:
        return ""


def log_line_timestamp() -> str:
    return time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime())


@dataclass
class Launch:
    target: str
    cmd: list[str]
    cwd: Path
    env: dict[str, str] | None
    log_path: Path
    port: int
    rcon_port: int | None = None
    rcon_password: str | None = None
    data_dir: Path | None = None
    properties: dict = field(default_factory=dict)
    log_offset: int = 0


@dataclass
class RunSettings:
    host: str = "127.0.0.1"
    view_distance: int = 8
    max_players: int = 60
    compression_threshold: int = 256
    startup_timeout: float = 120.0
    warmup_seconds: float = 3.0
    purpur_jvm_args: list[str] = field(default_factory=lambda: ["-Xms512M", "-Xmx2G"])
    java: str = "java"
    hybrid_extra_env: dict[str, str] = field(default_factory=dict)


class BaseTarget:
    key = "base"
    label = "base"

    def capabilities(self) -> dict:
        return capabilities_for(self.key)

    def build_launch(
        self, shared_dir: Path, port: int, rcon_port: int, log_path: Path, settings: RunSettings
    ) -> Launch:
        raise NotImplementedError

    def wait_ready(self, launch: Launch, proc: subprocess.Popen, t_spawn: float, tcp_secs: float, settings: RunSettings) -> dict:
        raise NotImplementedError

    def warmup(self, launch: Launch) -> None:
        pass

    def snapshot(
        self, launch: Launch, settings: RunSettings, previous: dict | None = None, wait_fresh: bool = False
    ) -> dict:
        raise NotImplementedError

    def analyze_log(self, appended_text: str) -> dict:
        return {}

    def info(self) -> dict:
        return {"key": self.key, "label": self.label, "capabilities": self.capabilities()}


# --------------------------------------------------------------------------- #
# HybridMC-RS (Rust binary, JSON analysis report)
# --------------------------------------------------------------------------- #


class HybridTarget(BaseTarget):
    key = "hybridmc"
    label = "HybridMC-RS"

    def __init__(self, binary: Path) -> None:
        self.binary = binary

    def info(self) -> dict:
        data = super().info()
        data.update(
            {
                "binary": str(self.binary),
                "binary_size_bytes": self.binary.stat().st_size if self.binary.is_file() else None,
                "binary_mtime": time.strftime(
                    "%Y-%m-%dT%H:%M:%SZ", time.gmtime(self.binary.stat().st_mtime)
                )
                if self.binary.is_file()
                else None,
            }
        )
        return data

    def build_launch(self, shared_dir, port, rcon_port, log_path, settings) -> Launch:
        workdir = shared_dir / "hybridmc"
        data_dir = workdir / "data"
        data_dir.mkdir(parents=True, exist_ok=True)
        env = os.environ.copy()
        env.update(
            {
                "SERVER_HOST": settings.host,
                "SERVER_PORT": str(port),
                "SERVER_DATA_DIR": str(data_dir),
                "MOTD": "HybridMC-RS benchmark",
                "MAX_PLAYERS": str(settings.max_players),
                "MAX_CONNECTIONS": str(max(settings.max_players, 128)),
                "COMPRESSION_THRESHOLD": str(settings.compression_threshold),
                "VIEW_DISTANCE": str(settings.view_distance),
                "STANDBY_IDLE_SECS": "3600",  # keep 20 TPS so idle is apples-to-apples
                "ANALYSIS_ENABLED": "true",
                "ANALYSIS_INTERVAL_SECS": "1",
                "RSS_SAMPLE_INTERVAL_SECS": "1",
                "RUST_LOG": "info",
            }
        )
        env.update(settings.hybrid_extra_env)
        properties = {
            "SERVER_PORT": port,
            "MAX_PLAYERS": settings.max_players,
            "VIEW_DISTANCE": settings.view_distance,
            "COMPRESSION_THRESHOLD": settings.compression_threshold,
            "STANDBY_IDLE_SECS": 3600,
            "ANALYSIS_INTERVAL_SECS": 1,
            "RSS_SAMPLE_INTERVAL_SECS": 1,
        }
        return Launch(
            target=self.key,
            cmd=[str(self.binary)],
            cwd=workdir,
            env=env,
            log_path=log_path,
            port=port,
            data_dir=data_dir,
            properties=properties,
        )

    def wait_ready(self, launch, proc, t_spawn, tcp_secs, settings) -> dict:
        # A successful status/ping round trip proves the session loop is live.
        deadline = t_spawn + settings.startup_timeout
        last_error: str | None = None
        while time.perf_counter() < deadline:
            if proc.poll() is not None:
                raise RuntimeError(f"server exited early with code {proc.returncode}")
            try:
                result = status_cycle(
                    settings.host, launch.port, timeout=2.0, ping=True, parse_json=True
                )
                if result.status:
                    return {
                        "tcp_secs": round(tcp_secs, 4),
                        "ready_secs": round(time.perf_counter() - t_spawn, 4),
                        "done_log_secs": None,
                        "rcon_secs": None,
                        "status": parse_status_snapshot(result.status),
                    }
            except (OSError, ProtocolError, ConnectionError, ValueError) as exc:
                last_error = str(exc)
                time.sleep(0.05)
        raise TimeoutError(f"HybridMC-RS did not answer status within timeout: {last_error}")

    def _report_path(self, launch: Launch) -> Path:
        assert launch.data_dir is not None
        return launch.data_dir / "analysis" / "latest.json"

    def warmup(self, launch: Launch) -> None:
        deadline = time.perf_counter() + 6.0
        path = self._report_path(launch)
        while time.perf_counter() < deadline:
            if path.is_file():
                try:
                    json.loads(path.read_text(encoding="utf-8"))
                    return
                except (OSError, ValueError):
                    pass
            time.sleep(0.05)

    def analyze_log(self, appended_text: str) -> dict:
        clean = _TAG_RE.sub("", appended_text)
        error_lines = sum(
            1 for line in clean.splitlines() if " ERROR " in line or "panicked at" in line
        )
        return {"error_log_lines": error_lines}

    def snapshot(self, launch, settings, previous=None, wait_fresh=False) -> dict:
        path = self._report_path(launch)
        if wait_fresh:
            threshold_ns = time.time_ns() - 50_000_000  # allow tiny clock skew
            deadline = time.perf_counter() + 3.5
            while time.perf_counter() < deadline:
                try:
                    if path.stat().st_mtime_ns >= threshold_ns:
                        break
                except OSError:
                    pass
                time.sleep(0.05)
        report = None
        deadline = time.perf_counter() + 2.0
        while time.perf_counter() < deadline:
            try:
                report = json.loads(path.read_text(encoding="utf-8"))
                break
            except (OSError, ValueError):
                time.sleep(0.05)
        if report is None:
            return {"norm": {}, "raw": {}, "error": "analysis/latest.json unavailable"}
        prev_raw = (previous or {}).get("raw") if previous else None
        norm = normalize_hybrid_report(report, prev_raw)
        return {"norm": norm, "raw": report}


def _delta(current, previous, key, default=0):
    if not isinstance(current, dict) or key not in current:
        return 0
    cur = current.get(key)
    if cur is None:
        return 0
    if not isinstance(previous, dict) or key not in previous or previous.get(key) is None:
        return 0
    return cur - previous[key]


def normalize_hybrid_report(report: dict, previous: dict | None) -> dict:
    ticks = report.get("ticks") or {}
    traffic = report.get("traffic") or {}
    memory = report.get("memory") or {}
    prev = previous or {}
    d_uptime = 0.0
    if prev.get("uptime_secs") is not None and report.get("uptime_secs") is not None:
        d_uptime = max(float(report["uptime_secs"]) - float(prev["uptime_secs"]), 0.0)
    d_ticks_count = _delta(ticks, prev.get("ticks") or {}, "total_ticks")
    tps = (d_ticks_count / d_uptime) if d_uptime > 0.05 else ticks.get("observed_rate_hz")

    def rate(section_name: str, key: str) -> float | None:
        section = report.get(section_name) or {}
        prev_section = prev.get(section_name) or {}
        if d_uptime <= 0.05:
            return None
        return _delta(section, prev_section, key) / d_uptime

    return {
        "source": "hybridmc:analysis/latest.json",
        "tick_mspt_avg": ticks.get("mspt_mean"),
        "tick_mspt_min": ticks.get("mspt_min"),
        "tick_mspt_p50": ticks.get("mspt_p50"),
        "tick_mspt_p95": ticks.get("mspt_p95"),
        "tick_mspt_p99": ticks.get("mspt_p99"),
        "tick_mspt_max": ticks.get("mspt_max"),
        "tick_window_samples": ticks.get("window_samples"),
        "tick_overrun_ratio": ticks.get("overrun_ratio"),
        "tick_overruns_in_window": ticks.get("overruns_in_window"),
        "tick_overruns_delta": _delta(ticks, prev.get("ticks") or {}, "overruns_total"),
        "tick_samples_dropped_delta": _delta(ticks, prev.get("ticks") or {}, "samples_dropped_total"),
        "tps": tps,
        "players_online": traffic.get("online_players"),
        "max_online_players": traffic.get("max_online_players"),
        "connections_active": traffic.get("connections_active"),
        "connections_accepted_delta": _delta(traffic, prev.get("traffic") or {}, "connections_accepted_total"),
        "connections_rejected_delta": _delta(traffic, prev.get("traffic") or {}, "connections_rejected_total"),
        "packets_in_per_sec": rate("traffic", "packets_in_total"),
        "packets_out_per_sec": rate("traffic", "packets_out_total"),
        "bytes_in_per_sec": rate("traffic", "bytes_in_total"),
        "bytes_out_per_sec": rate("traffic", "bytes_out_total"),
        "slow_consumer_drops_delta": _delta(traffic, prev.get("traffic") or {}, "slow_consumer_drops_total"),
        "protocol_errors_delta": _delta(traffic, prev.get("traffic") or {}, "protocol_errors_total"),
        "server_rss_mb": memory.get("rss_mb"),
        "server_peak_rss_mb": memory.get("peak_rss_mb"),
        "health": report.get("health"),
        "warnings": report.get("warnings") or [],
    }


# --------------------------------------------------------------------------- #
# Purpur (Java jar, RCON telemetry)
# --------------------------------------------------------------------------- #


def ensure_purpur_jar(cache_dir: Path, version: str, allow_download: bool = True) -> Path:
    cache_dir.mkdir(parents=True, exist_ok=True)
    path = cache_dir / f"purpur-{version}.jar"
    if path.is_file() and path.stat().st_size > 1_000_000:
        return path
    if not allow_download:
        raise FileNotFoundError(f"Purpur jar not found at {path} and downloads are disabled")
    url = PURPUR_DOWNLOAD_URL.format(version=version)
    partial = path.with_suffix(".jar.part")
    try:
        urllib.request.urlretrieve(url, partial)
    except Exception:
        if partial.exists():
            partial.unlink(missing_ok=True)
        raise
    partial.replace(path)
    return path


def parse_purpur_mspt(text: str) -> dict:
    clean = strip_colors(text)
    labels: list[str] = []
    header = re.search(r"from last ([^:]+):", clean)
    if header:
        labels = [part.strip() for part in header.group(1).split(",")]
    triplets = _TRIPLET_RE.findall(clean)
    result: dict = {"raw": clean.strip()}
    for index, (avg, minimum, maximum) in enumerate(triplets):
        label = labels[index] if index < len(labels) else f"w{index + 1}"
        key = label.replace(" ", "")
        result[f"avg_{key}"] = float(avg)
        result[f"min_{key}"] = float(minimum)
        result[f"max_{key}"] = float(maximum)
    return result


def parse_purpur_tps(text: str) -> dict:
    clean = strip_colors(text)
    result: dict = {"raw": clean.strip()}
    match = re.search(r"TPS from last ([^:]+):\s*([0-9.,\s]+)", clean)
    if not match:
        return result
    labels = [part.strip() for part in match.group(1).split(",")]
    values: list[float] = []
    for token in match.group(2).split(","):
        token = token.strip()
        if not token:
            continue
        try:
            values.append(float(token))
        except ValueError:
            pass
    for label, value in zip(labels, values):
        result[label.replace(" ", "")] = value
    return result


def parse_purpur_list(text: str) -> dict:
    clean = strip_colors(text)
    match = re.search(r"There are (\d+) of a max(?: of)? (\d+) players online", clean)
    if not match:
        return {"raw": clean.strip()}
    return {"online": int(match.group(1)), "max": int(match.group(2)), "raw": clean.strip()}


class PurpurTarget(BaseTarget):
    key = "purpur"
    label = "Purpur"

    def __init__(self, jar_path: Path, version: str = "1.21.4") -> None:
        self.jar_path = jar_path
        self.version = version

    def info(self) -> dict:
        data = super().info()
        sha = None
        size = None
        if self.jar_path.is_file():
            size = self.jar_path.stat().st_size
            digest = hashlib.sha256()
            with self.jar_path.open("rb") as handle:
                for block in iter(lambda: handle.read(1024 * 1024), b""):
                    digest.update(block)
            sha = digest.hexdigest()[:16]
        data.update(
            {
                "jar": str(self.jar_path),
                "jar_size_bytes": size,
                "jar_sha256_prefix": sha,
                "minecraft_version": self.version,
            }
        )
        return data

    def build_launch(self, shared_dir, port, rcon_port, log_path, settings) -> Launch:
        workdir = shared_dir / "purpur"
        workdir.mkdir(parents=True, exist_ok=True)
        (workdir / "eula.txt").write_text("eula=true\n", encoding="utf-8")
        password = secrets.token_hex(8)
        properties = {
            "server-ip": settings.host,
            "server-port": str(port),
            "online-mode": "false",
            "enable-rcon": "true",
            "rcon.port": str(rcon_port),
            "rcon.password": password,
            "level-type": "minecraft\\:flat",
            "generate-structures": "false",
            "spawn-protection": "0",
            "view-distance": str(settings.view_distance),
            "simulation-distance": str(settings.view_distance),
            "max-players": str(settings.max_players),
            "network-compression-threshold": str(settings.compression_threshold),
            "difficulty": "peaceful",
            "spawn-monsters": "false",
            "spawn-animals": "false",
            "spawn-npcs": "false",
            "allow-nether": "false",
            "motd": "Purpur benchmark",
            "sync-chunk-writes": "false",
            "enable-status": "true",
        }
        lines = [f"{key}={value}" for key, value in properties.items()]
        (workdir / "server.properties").write_text("\n".join(lines) + "\n", encoding="utf-8")
        # Paper bundles spark, whose async-profiler native library crashes (SIGSEGV)
        # during shutdown on newer JVMs (observed on Java 26). It is not used by
        # this benchmark, so disable it; Paper merges the remaining defaults itself.
        config_dir = workdir / "config"
        config_dir.mkdir(parents=True, exist_ok=True)
        global_cfg = config_dir / "paper-global.yml"
        if not global_cfg.is_file():
            global_cfg.write_text("_version: 29\nspark:\n  enabled: false\n", encoding="utf-8")
        else:
            text = global_cfg.read_text(encoding="utf-8")
            patched = re.sub(
                r"(?m)^(spark:\n(?:[ \t].*\n)*?[ \t]+enabled:)[ \t]*true[ \t]*$",
                r"\1 false",
                text,
            )
            if patched != text:
                global_cfg.write_text(patched, encoding="utf-8")
        cmd = [settings.java, *settings.purpur_jvm_args, "-jar", str(self.jar_path), "--nogui"]
        return Launch(
            target=self.key,
            cmd=cmd,
            cwd=workdir,
            env=None,
            log_path=log_path,
            port=port,
            rcon_port=rcon_port,
            rcon_password=password,
            data_dir=workdir,
            properties=properties,
        )

    def _log_has_done(self, launch: Launch) -> bool:
        text = read_text_or_empty(launch.log_path)
        return "Done (" in text and "For help, type" in text

    def wait_ready(self, launch, proc, t_spawn, tcp_secs, settings) -> dict:
        deadline = t_spawn + settings.startup_timeout
        done_secs: float | None = None
        while time.perf_counter() < deadline:
            if proc.poll() is not None:
                tail = read_text_or_empty(launch.log_path)[-800:]
                raise RuntimeError(f"Purpur exited early with code {proc.returncode}: {tail}")
            if self._log_has_done(launch):
                done_secs = time.perf_counter() - t_spawn
                break
            time.sleep(0.05)
        if done_secs is None:
            raise TimeoutError("Purpur did not log 'Done (...)' within startup timeout")
        # RCON may take a few tries right after Done.
        rcon_secs: float | None = None
        rcon_deadline = min(deadline, t_spawn + done_secs + 15.0)
        while time.perf_counter() < rcon_deadline:
            if proc.poll() is not None:
                raise RuntimeError(f"Purpur exited during RCON wait with code {proc.returncode}")
            try:
                with RconClient(settings.host, launch.rcon_port, launch.rcon_password, timeout=2.0) as rcon:
                    rcon.command("list")
                rcon_secs = time.perf_counter() - t_spawn
                break
            except (OSError, RconError, TimeoutError):
                time.sleep(0.1)
        if rcon_secs is None:
            raise TimeoutError("Purpur RCON did not become ready")
        return {
            "tcp_secs": round(tcp_secs, 4),
            "ready_secs": round(max(tcp_secs, done_secs, rcon_secs), 4),
            "done_log_secs": round(done_secs, 4),
            "rcon_secs": round(rcon_secs, 4),
        }

    def warmup(self, launch: Launch) -> None:
        # Let the first ticks settle; caller also sleeps warmup_seconds.
        pass

    def _rcon_queries(self, launch: Launch, settings: RunSettings) -> dict:
        raw: dict = {}
        try:
            with RconClient(settings.host, launch.rcon_port, launch.rcon_password, timeout=4.0) as rcon:
                mspt_text = rcon.command("mspt")
                tps_text = rcon.command("tps")
                list_text = rcon.command("list")
        except (OSError, RconError, TimeoutError) as exc:
            return {"norm": {}, "raw": raw, "error": f"RCON failed: {exc}"}
        mspt = parse_purpur_mspt(mspt_text)
        tps = parse_purpur_tps(tps_text)
        players = parse_purpur_list(list_text)
        raw = {"mspt": mspt, "tps": tps, "list": players}
        first_window = None
        first_tps_window = None
        for key in mspt:
            if key.startswith("avg_"):
                first_window = key[len("avg_") :]
                break
        for key in tps:
            if key not in ("raw",):
                first_tps_window = key
                break
        norm = {
            "source": "purpur:rcon(/mspt,/tps,/list)",
            "tick_mspt_avg": mspt.get(f"avg_{first_window}") if first_window else None,
            "tick_mspt_min": mspt.get(f"min_{first_window}") if first_window else None,
            "tick_mspt_max": mspt.get(f"max_{first_window}") if first_window else None,
            "tick_mspt_p50": None,
            "tick_mspt_p95": None,
            "tick_mspt_p99": None,
            "tps": tps.get(first_tps_window) if first_tps_window else None,
            "players_online": players.get("online"),
            "max_players": players.get("max"),
            "mspt_window": first_window,
            "tps_windows": {k: v for k, v in tps.items() if k != "raw"},
            "mspt_windows": {
                k.split("_", 1)[1]: {"avg": mspt.get(f"avg_{k.split('_', 1)[1]}"), "min": mspt.get(f"min_{k.split('_', 1)[1]}"), "max": mspt.get(f"max_{k.split('_', 1)[1]}")}
                for k in mspt
                if k.startswith("avg_")
            },
            "raw_text": {k: v.get("raw") for k, v in raw.items()},
        }
        return {"norm": norm, "raw": raw}

    def snapshot(self, launch, settings, previous=None, wait_fresh=False) -> dict:
        last = self._rcon_queries(launch, settings)
        for _ in range(2):
            if "error" not in last:
                break
            time.sleep(0.25)
            last = self._rcon_queries(launch, settings)
        return last

    def analyze_log(self, appended_text: str) -> dict:
        clean = _TAG_RE.sub("", appended_text)
        lag_lines = [line for line in clean.splitlines() if "Can't keep up!" in line]
        return {"lag_warning_count": len(lag_lines), "lag_examples": lag_lines[:3]}


# --------------------------------------------------------------------------- #
# registry / factory
# --------------------------------------------------------------------------- #


def make_targets(args, root: Path) -> dict[str, BaseTarget]:
    """Resolve requested target keys into adapter instances."""
    targets: dict[str, BaseTarget] = {}
    for key in args.targets:
        if key == "hybridmc":
            binary = Path(args.hybrid_binary) if args.hybrid_binary else root / "target" / "release" / "mc_server"
            if not binary.is_absolute():
                binary = (root / binary).resolve()
            if not binary.is_file():
                raise FileNotFoundError(
                    f"HybridMC-RS binary not found: {binary} (run `cargo build --release -p mc_server` or pass --hybrid-binary)"
                )
            targets[key] = HybridTarget(binary)
        elif key == "purpur":
            if args.purpur_jar:
                jar = Path(args.purpur_jar).expanduser().resolve()
                if not jar.is_file():
                    raise FileNotFoundError(f"Purpur jar not found: {jar}")
            else:
                jar = ensure_purpur_jar(
                    root / "bench" / ".cache",
                    args.purpur_version,
                    allow_download=not args.no_download,
                )
            targets[key] = PurpurTarget(jar, args.purpur_version)
        else:
            raise ValueError(f"unknown target: {key}")
    return targets
