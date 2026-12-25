"""Capability-aware comparison of benchmark runs.

Every metric has an explicit scenario/extractor and a direction (lower or
higher is better). Values are reduced per repeat with the median, compared
against the other target and grouped into dimensions. There is no invented
weighting: each dimension reports win/loss/tie counts over its metrics and a
dimension winner; the overall scorecard simply counts dimension wins.
"""

from __future__ import annotations

import math
from dataclasses import dataclass
from typing import Callable

from .stats import median
from .targets import capabilities_for

OURS = "hybridmc"
THEIRS = "purpur"

DIMENSIONS: list[dict] = [
    {
        "id": "startup",
        "title": "Startup & shutdown",
        "title_th": "การเริ่มต้น & ปิดเซิร์ฟเวอร์",
    },
    {
        "id": "idle",
        "title": "Idle footprint",
        "title_th": "การใช้งานทรัพยากรตอนว่าง (idle)",
    },
    {
        "id": "status_latency",
        "title": "Status ping latency (1 client)",
        "title_th": "ความหน่วง status ping (1 ไคลเอนต์)",
    },
    {
        "id": "status_throughput",
        "title": "Status throughput (concurrent clients)",
        "title_th": "ปริมาณ status ping (หลายไคลเอนต์พร้อมกัน)",
    },
    {
        "id": "connection_churn",
        "title": "Connection churn & recovery",
        "title_th": "การเชื่อมต่อเข้า-ออกถี่ ๆ & การฟื้นตัว",
    },
    {
        "id": "login_hold",
        "title": "Login capacity & held-player scaling",
        "title_th": "ความสามารถ login & การถือผู้เล่นออนไลน์ค้างไว้",
    },
]

FEATURE_LABELS: dict[str, tuple[str, str]] = {
    "status_ping": ("Server-list status ping/pong (MOTD)", "status ping/pong"),
    "offline_login": ("Offline-mode login → play (protocol 769)", "login offline → play"),
    "vanilla_client_join": (
        "Join with a real vanilla 1.21.4 client",
        "เข้าเกมด้วยไคลเอนต์ vanilla 1.21.4 จริง",
    ),
    "chunks_and_join_game": (
        "Registry data + Join Game + chunk streaming",
        "Registry data + Join Game + ส่ง chunk",
    ),
    "entity_block_simulation": (
        "World simulation (movement, blocks, entities, redstone)",
        "จำลองโลก (เคลื่อนที่, บล็อก, entity, redstone)",
    ),
    "bukkit_plugins": (
        "Bukkit/Spigot/Paper plugin API (embedded JVM)",
        "-plugin Bukkit/Spigot/Paper (embedded JVM)",
    ),
    "online_mode": ("Mojang online-mode authentication", "ยืนยันตัวตน online-mode"),
    "standby_hibernation": (
        "Zero-player standby hibernation (1 TPS)",
        "พักเซิร์ฟเวอร์เมื่อไม่มีผู้เล่น (1 TPS)",
    ),
    "rss_soft_throttling": (
        "RSS-driven view-distance throttling + LRU eviction",
        "ลด view-distance ตาม RSS + LRU eviction",
    ),
}


def path_get(obj: object, *keys: str) -> float | None:
    current = obj
    for key in keys:
        if not isinstance(current, dict):
            return None
        current = current.get(key)
    if isinstance(current, bool):
        return 1.0 if current else 0.0
    if isinstance(current, (int, float)) and not (math.isnan(current) or math.isinf(current)):
        return float(current)
    return None


@dataclass
class MetricSpec:
    dimension: str
    key: str
    label: str
    unit: str
    direction: str  # "lower" | "higher"
    scenario: str | None = None
    extract: Callable[[dict], float | None] | None = None
    derived: Callable[[list[dict]], list[float]] | None = None
    tolerance_pct: float = 2.0
    display: str = "number"  # number | ratio | integer

    def values(self, target_runs: list[dict]) -> list[float]:
        if self.derived is not None:
            raw = self.derived(target_runs)
        else:
            assert self.extract is not None
            raw = [
                self.extract(run["result"])
                for run in target_runs
                if run.get("scenario") == self.scenario
            ]
        out: list[float] = []
        for value in raw:
            if value is None:
                continue
            if isinstance(value, bool) or not isinstance(value, (int, float)):
                continue
            value = float(value)
            if math.isnan(value) or math.isinf(value):
                continue
            out.append(value)
        return out


def _startup_values(which: str) -> Callable[[list[dict]], list[float]]:
    def extract(target_runs: list[dict]) -> list[float]:
        ready = [
            float(run["result"]["startup"]["ready_secs"])
            for run in target_runs
            if isinstance(run.get("result"), dict)
            and isinstance(run["result"].get("startup"), dict)
            and run["result"]["startup"].get("ready_secs") is not None
        ]
        if not ready:
            return []
        if which == "cold":
            return [ready[0]]
        return ready[1:]

    return extract


def _cpu_per_1k(r: dict) -> float | None:
    cpu = path_get(r, "external", "cpu_fraction")
    ops = path_get(r, "load", "ops_per_sec")
    if cpu is None or not ops:
        return None
    return cpu * 1_000_000.0 / ops


def _churn_error_rate(r: dict) -> float | None:
    errors = path_get(r, "load", "error_count")
    ops = path_get(r, "load", "ops") or 0.0
    if errors is None:
        return None
    total = ops + errors
    return (errors / total) if total > 0 else 0.0


def build_metrics(cfg) -> list[MetricSpec]:
    metrics: list[MetricSpec] = []

    # --- startup & shutdown -------------------------------------------------
    metrics += [
        MetricSpec(
            "startup",
            "cold_ready_secs",
            "Cold start → ready (fresh world dir)",
            "s",
            "lower",
            derived=_startup_values("cold"),
        ),
        MetricSpec(
            "startup",
            "warm_ready_secs",
            "Warm start → ready",
            "s",
            "lower",
            derived=_startup_values("warm"),
        ),
        MetricSpec(
            "startup",
            "shutdown_secs",
            "Graceful shutdown after SIGTERM (idle)",
            "s",
            "lower",
            scenario="idle",
            extract=lambda r: path_get(r, "shutdown", "shutdown_secs"),
        ),
        MetricSpec(
            "startup",
            "shutdown_forced",
            "Forced kill after shutdown timeout",
            "count",
            "lower",
            scenario="idle",
            extract=lambda r: path_get(r, "shutdown", "forced"),
            display="integer",
            tolerance_pct=0.0,
        ),
    ]

    # --- idle ---------------------------------------------------------------
    metrics += [
        MetricSpec(
            "idle",
            "idle_rss_avg_mb",
            "Idle RSS average",
            "MB",
            "lower",
            scenario="idle",
            extract=lambda r: path_get(r, "external", "rss_avg_mb"),
        ),
        MetricSpec(
            "idle",
            "idle_rss_peak_mb",
            "Idle RSS peak",
            "MB",
            "lower",
            scenario="idle",
            extract=lambda r: path_get(r, "external", "rss_peak_mb"),
        ),
        MetricSpec(
            "idle",
            "idle_cpu_cores",
            "Idle CPU usage (fraction of one core)",
            "cores",
            "lower",
            scenario="idle",
            extract=lambda r: path_get(r, "external", "cpu_fraction"),
        ),
        MetricSpec(
            "idle",
            "idle_mspt_avg",
            "Idle MSPT average",
            "ms",
            "lower",
            scenario="idle",
            extract=lambda r: path_get(r, "internal", "tick_mspt_avg"),
        ),
        MetricSpec(
            "idle",
            "idle_mspt_max",
            "Idle MSPT max (server window)",
            "ms",
            "lower",
            scenario="idle",
            extract=lambda r: path_get(r, "internal", "tick_mspt_max"),
        ),
    ]

    # --- status latency (1 client) -----------------------------------------
    metrics += [
        MetricSpec(
            "status_latency",
            "lat_connect_p50_ms",
            "TCP connect latency P50",
            "ms",
            "lower",
            scenario="status_latency",
            extract=lambda r: path_get(r, "load", "connect_ms", "p50"),
        ),
        MetricSpec(
            "status_latency",
            "lat_status_p50_ms",
            "Status response latency P50",
            "ms",
            "lower",
            scenario="status_latency",
            extract=lambda r: path_get(r, "load", "status_ms", "p50"),
        ),
        MetricSpec(
            "status_latency",
            "lat_status_p95_ms",
            "Status response latency P95",
            "ms",
            "lower",
            scenario="status_latency",
            extract=lambda r: path_get(r, "load", "status_ms", "p95"),
        ),
        MetricSpec(
            "status_latency",
            "lat_status_p99_ms",
            "Status response latency P99",
            "ms",
            "lower",
            scenario="status_latency",
            extract=lambda r: path_get(r, "load", "status_ms", "p99"),
        ),
        MetricSpec(
            "status_latency",
            "lat_ping_p50_ms",
            "Ping/pong round-trip P50",
            "ms",
            "lower",
            scenario="status_latency",
            extract=lambda r: path_get(r, "load", "ping_ms", "p50"),
        ),
        MetricSpec(
            "status_latency",
            "lat_ping_p99_ms",
            "Ping/pong round-trip P99",
            "ms",
            "lower",
            scenario="status_latency",
            extract=lambda r: path_get(r, "load", "ping_ms", "p99"),
        ),
        MetricSpec(
            "status_latency",
            "lat_cycle_p50_ms",
            "Full connect→status→ping→close cycle P50",
            "ms",
            "lower",
            scenario="status_latency",
            extract=lambda r: path_get(r, "load", "cycle_ms", "p50"),
        ),
        MetricSpec(
            "status_latency",
            "lat_cycle_p99_ms",
            "Full connect→status→ping→close cycle P99",
            "ms",
            "lower",
            scenario="status_latency",
            extract=lambda r: path_get(r, "load", "cycle_ms", "p99"),
        ),
    ]

    # --- status throughput --------------------------------------------------
    metrics += [
        MetricSpec(
            "status_throughput",
            "tp_ops_per_sec",
            "Full status ping cycles per second",
            "ops/s",
            "higher",
            scenario="status_throughput",
            extract=lambda r: path_get(r, "load", "ops_per_sec"),
        ),
        MetricSpec(
            "status_throughput",
            "tp_status_p99_ms",
            "Status response latency P99 under load",
            "ms",
            "lower",
            scenario="status_throughput",
            extract=lambda r: path_get(r, "load", "status_ms", "p99"),
        ),
        MetricSpec(
            "status_throughput",
            "tp_cycle_p99_ms",
            "Full ping cycle P99 under load",
            "ms",
            "lower",
            scenario="status_throughput",
            extract=lambda r: path_get(r, "load", "cycle_ms", "p99"),
        ),
        MetricSpec(
            "status_throughput",
            "tp_errors",
            "Failed / dropped cycles",
            "count",
            "lower",
            scenario="status_throughput",
            extract=lambda r: path_get(r, "load", "error_count"),
            display="integer",
            tolerance_pct=0.0,
        ),
        MetricSpec(
            "status_throughput",
            "tp_cpu_ms_per_1k",
            "Server CPU per 1,000 ping cycles",
            "ms CPU",
            "lower",
            scenario="status_throughput",
            extract=_cpu_per_1k,
        ),
    ]

    # --- connection churn ---------------------------------------------------
    metrics += [
        MetricSpec(
            "connection_churn",
            "churn_ops_per_sec",
            "Connect→status→close cycles per second",
            "ops/s",
            "higher",
            scenario="connection_churn",
            extract=lambda r: path_get(r, "load", "ops_per_sec"),
        ),
        MetricSpec(
            "connection_churn",
            "churn_error_rate",
            "Churn + probe error rate",
            "%",
            "lower",
            scenario="connection_churn",
            extract=_churn_error_rate,
            display="ratio",
            tolerance_pct=0.0,
        ),
        MetricSpec(
            "connection_churn",
            "churn_connect_p50_ms",
            "TCP connect latency P50 under churn",
            "ms",
            "lower",
            scenario="connection_churn",
            extract=lambda r: path_get(r, "load", "connect_ms", "p50"),
        ),
        MetricSpec(
            "connection_churn",
            "churn_response_p99_ms",
            "Status response latency P99 under churn",
            "ms",
            "lower",
            scenario="connection_churn",
            extract=lambda r: path_get(r, "load", "response_ms", "p99"),
        ),
        MetricSpec(
            "connection_churn",
            "churn_post_probe_p99_ms",
            "Post-churn recovery probe P99",
            "ms",
            "lower",
            scenario="connection_churn",
            extract=lambda r: path_get(r, "load", "post_churn_cycle_ms", "p99"),
        ),
    ]

    # --- login / held players (one metric set per configured player count) --
    for scenario in cfg.scenarios:
        if scenario.kind != "login_hold":
            continue
        p = scenario.players
        name = scenario.name
        prefix = f"{p} players: "
        metrics += [
            MetricSpec(
                "login_hold",
                f"login_{p}p_success_rate",
                prefix + "login→play success rate",
                "%",
                "higher",
                scenario=name,
                extract=lambda r: path_get(r, "load", "success_rate"),
                display="ratio",
                tolerance_pct=1.0,
            ),
            MetricSpec(
                "login_hold",
                f"login_{p}p_total_p50_ms",
                prefix + "login→play latency P50",
                "ms",
                "lower",
                scenario=name,
                extract=lambda r: path_get(r, "load", "total_to_play_ms", "p50"),
            ),
            MetricSpec(
                "login_hold",
                f"login_{p}p_total_p95_ms",
                prefix + "login→play latency P95",
                "ms",
                "lower",
                scenario=name,
                extract=lambda r: path_get(r, "load", "total_to_play_ms", "p95"),
            ),
            MetricSpec(
                "login_hold",
                f"login_{p}p_time_all_play",
                prefix + "time until all bots are in play",
                "s",
                "lower",
                scenario=name,
                extract=lambda r: path_get(r, "load", "time_to_all_play_secs"),
            ),
            MetricSpec(
                "login_hold",
                f"login_{p}p_hold_rss_avg",
                prefix + "RSS average during hold",
                "MB",
                "lower",
                scenario=name,
                extract=lambda r: path_get(r, "load", "hold_segment", "rss_avg_mb"),
            ),
            MetricSpec(
                "login_hold",
                f"login_{p}p_hold_rss_peak",
                prefix + "RSS peak during hold",
                "MB",
                "lower",
                scenario=name,
                extract=lambda r: path_get(r, "load", "hold_segment", "rss_peak_mb"),
            ),
            MetricSpec(
                "login_hold",
                f"login_{p}p_rss_per_player",
                prefix + "RSS growth per player",
                "MB/player",
                "lower",
                scenario=name,
                extract=lambda r: path_get(r, "load", "rss_growth_per_player_mb"),
            ),
            MetricSpec(
                "login_hold",
                f"login_{p}p_hold_cpu",
                prefix + "CPU during hold",
                "cores",
                "lower",
                scenario=name,
                extract=lambda r: path_get(r, "load", "hold_segment", "cpu_fraction"),
            ),
            MetricSpec(
                "login_hold",
                f"login_{p}p_cooldown_rss",
                prefix + "RSS after all bots disconnect + cooldown",
                "MB",
                "lower",
                scenario=name,
                extract=lambda r: path_get(r, "load", "rss_after_cooldown_mb"),
            ),
            MetricSpec(
                "login_hold",
                f"login_{p}p_cooldown_retained",
                prefix + "memory growth retained after cooldown",
                "ratio",
                "lower",
                scenario=name,
                extract=lambda r: path_get(r, "load", "cooldown_growth_retained_ratio"),
                display="ratio",
            ),
            MetricSpec(
                "login_hold",
                f"login_{p}p_mspt_avg",
                prefix + "MSPT average during hold",
                "ms",
                "lower",
                scenario=name,
                extract=lambda r: path_get(r, "internal", "tick_mspt_avg"),
            ),
            MetricSpec(
                "login_hold",
                f"login_{p}p_mspt_max",
                prefix + "MSPT max (server window) during hold",
                "ms",
                "lower",
                scenario=name,
                extract=lambda r: path_get(r, "internal", "tick_mspt_max"),
            ),
            MetricSpec(
                "login_hold",
                f"login_{p}p_tps",
                prefix + "ticks per second during hold",
                "hz",
                "higher",
                scenario=name,
                extract=lambda r: path_get(r, "internal", "tps"),
            ),
        ]
    return metrics


def _target_stats(values: list[float]) -> dict | None:
    if not values:
        return None
    ordered = sorted(values)
    return {
        "median": median(ordered),
        "min": ordered[0],
        "max": ordered[-1],
        "n": len(ordered),
        "samples": ordered,
    }


def _decide(ours: float, theirs: float, direction: str, tolerance_pct: float) -> tuple[str, float | None]:
    if theirs == 0:
        diff_pct = 0.0 if ours == 0 else None
    else:
        diff_pct = (ours - theirs) / abs(theirs) * 100.0
    if ours == theirs:
        return "tie", diff_pct
    if diff_pct is not None and abs(diff_pct) <= tolerance_pct:
        return "tie", diff_pct
    if direction == "lower":
        return ("hybridmc" if ours < theirs else "purpur"), diff_pct
    return ("hybridmc" if ours > theirs else "purpur"), diff_pct


def capability_matrix(target_keys: list[str]) -> list[dict]:
    rows: list[dict] = []
    for feature, (label_en, label_th) in FEATURE_LABELS.items():
        row = {"feature": feature, "label": label_en, "label_th": label_th, "support": {}}
        for key in target_keys:
            caps = capabilities_for(key)
            row["support"][key] = bool(caps.get(feature, False))
        rows.append(row)
    return rows


def build_comparison(
    runs: list[dict],
    cfg,
    target_keys: list[str],
) -> dict:
    """Compare the first two targets (hybridmc vs purpur) metric by metric."""
    if len(target_keys) < 2 or OURS not in target_keys or THEIRS not in target_keys:
        return {
            "available": False,
            "reason": "comparison requires both targets: hybridmc and purpur",
            "targets": target_keys,
            "dimensions": [],
            "scorecard": {},
            "capabilities": capability_matrix(target_keys),
        }

    by_target = {
        key: [run for run in runs if run["target"] == key] for key in (OURS, THEIRS)
    }
    metrics = build_metrics(cfg)
    dims_by_id: dict[str, dict] = {
        dim["id"]: {
            "id": dim["id"],
            "title": dim["title"],
            "title_th": dim["title_th"],
            "metrics": [],
            "wins": {OURS: 0, THEIRS: 0},
            "ties": 0,
        }
        for dim in DIMENSIONS
    }

    for metric in metrics:
        ours_values = metric.values(by_target[OURS])
        theirs_values = metric.values(by_target[THEIRS])
        ours_stats = _target_stats(ours_values)
        theirs_stats = _target_stats(theirs_values)
        entry = {
            "key": metric.key,
            "label": metric.label,
            "unit": metric.unit,
            "direction": metric.direction,
            "display": metric.display,
            "scenario": metric.scenario,
            "values": {OURS: ours_stats, THEIRS: theirs_stats},
            "diff_pct": None,
            "winner": "insufficient_data",
        }
        if ours_stats is not None and theirs_stats is not None:
            winner, diff_pct = _decide(
                float(ours_stats["median"]),
                float(theirs_stats["median"]),
                metric.direction,
                metric.tolerance_pct,
            )
            entry["diff_pct"] = diff_pct
            entry["winner"] = winner
            dim = dims_by_id[metric.dimension]
            if winner == "tie":
                dim["ties"] += 1
            else:
                dim["wins"][winner] += 1
        dims_by_id[metric.dimension]["metrics"].append(entry)

    dimensions: list[dict] = []
    scorecard = {
        OURS: {"dimensions_won": 0, "metrics_won": 0},
        THEIRS: {"dimensions_won": 0, "metrics_won": 0},
        "dimensions_tied": 0,
        "dimensions_insufficient": 0,
        "metrics_tied": 0,
    }
    for dim_meta in DIMENSIONS:
        dim = dims_by_id[dim_meta["id"]]
        ours_wins = dim["wins"][OURS]
        theirs_wins = dim["wins"][THEIRS]
        compared = [
            m for m in dim["metrics"] if m["winner"] in (OURS, THEIRS, "tie")
        ]
        if not compared:
            dim["winner"] = "insufficient_data"
            scorecard["dimensions_insufficient"] += 1
        elif ours_wins > theirs_wins:
            dim["winner"] = OURS
            scorecard[OURS]["dimensions_won"] += 1
        elif theirs_wins > ours_wins:
            dim["winner"] = THEIRS
            scorecard[THEIRS]["dimensions_won"] += 1
        else:
            dim["winner"] = "tie"
            scorecard["dimensions_tied"] += 1
        scorecard[OURS]["metrics_won"] += ours_wins
        scorecard[THEIRS]["metrics_won"] += theirs_wins
        scorecard["metrics_tied"] += dim["ties"]
        dim["compared_metrics"] = len(compared)
        dim["insufficient_metrics"] = len(dim["metrics"]) - len(compared)
        dimensions.append(dim)

    return {
        "available": True,
        "targets": [OURS, THEIRS],
        "dimensions": dimensions,
        "scorecard": scorecard,
        "capabilities": capability_matrix([OURS, THEIRS]),
    }
