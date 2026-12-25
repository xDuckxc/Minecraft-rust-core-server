"""Load benchkit results into pandas DataFrames and compute aggregates."""

from __future__ import annotations

import json
import math
from pathlib import Path

import numpy as np
import pandas as pd

OURS = "hybridmc"
THEIRS = "purpur"
TARGET_ORDER = [OURS, THEIRS]
TARGET_LABELS = {
    OURS: "HybridMC-RS",
    THEIRS: "Purpur (Paper fork)",
}
TARGET_SHORT = {OURS: "HybridMC-RS", THEIRS: "Purpur"}
TARGET_COLORS = {OURS: "#2563EB", THEIRS: "#EA580C"}
TARGET_DARK = {OURS: "#1E3A8A", THEIRS: "#9A3412"}
TIE_COLOR = "#9CA3AF"

WINNER_TEXT = {
    OURS: "HybridMC-RS",
    THEIRS: "Purpur",
    "tie": "เสมอ / tie",
    "insufficient_data": "n/a",
}

STARTUP_MAP = {
    "tcp_secs": "startup_tcp_secs",
    "ready_secs": "startup_ready_secs",
    "done_log_secs": "startup_done_log_secs",
    "rcon_secs": "startup_rcon_secs",
}

EXTERNAL_MAP = {
    "wall_secs": "ext_wall_secs",
    "rss_first_mb": "ext_rss_first_mb",
    "rss_end_mb": "ext_rss_end_mb",
    "rss_avg_mb": "ext_rss_avg_mb",
    "rss_peak_mb": "ext_rss_peak_mb",
    "rss_min_mb": "ext_rss_min_mb",
    "rss_samples": "ext_rss_samples",
    "cpu_seconds": "ext_cpu_seconds",
    "cpu_fraction": "ext_cpu_fraction",
    "threads_max": "ext_threads_max",
}

INTERNAL_MAP = {
    "tick_mspt_avg": "int_mspt_avg",
    "tick_mspt_min": "int_mspt_min",
    "tick_mspt_p50": "int_mspt_p50",
    "tick_mspt_p95": "int_mspt_p95",
    "tick_mspt_p99": "int_mspt_p99",
    "tick_mspt_max": "int_mspt_max",
    "tps": "int_tps",
    "players_online": "int_players_online",
    "max_players": "int_max_players",
    "tick_window_samples": "int_tick_window_samples",
    "tick_overrun_ratio": "int_tick_overrun_ratio",
    "tick_overruns_in_window": "int_tick_overruns_in_window",
    "tick_overruns_delta": "int_tick_overruns_delta",
    "tick_samples_dropped_delta": "int_tick_samples_dropped_delta",
    "connections_active": "int_connections_active",
    "connections_accepted_delta": "int_connections_accepted_delta",
    "connections_rejected_delta": "int_connections_rejected_delta",
    "packets_in_per_sec": "int_packets_in_per_sec",
    "packets_out_per_sec": "int_packets_out_per_sec",
    "bytes_in_per_sec": "int_bytes_in_per_sec",
    "bytes_out_per_sec": "int_bytes_out_per_sec",
    "slow_consumer_drops_delta": "int_slow_consumer_drops_delta",
    "protocol_errors_delta": "int_protocol_errors_delta",
    "server_rss_mb": "int_server_rss_mb",
    "server_peak_rss_mb": "int_server_peak_rss_mb",
}

SHUTDOWN_MAP = {
    "shutdown_secs": "shutdown_secs",
    "exit_code": "shutdown_exit_code",
    "forced": "shutdown_forced",
    "already_exited": "shutdown_already_exited",
}

LOAD_SCALARS = [
    "ops",
    "ops_per_sec",
    "error_count",
    "client_resource_errors",
    "duration_secs",
    "workers",
    "client_cpu_fraction",
    "players",
    "succeeded",
    "failed",
    "success_rate",
    "all_joined",
    "time_to_all_play_secs",
    "login_throughput_per_sec",
    "join_wait_secs",
    "join_wait_ended_after_timeout",
    "measured_hold_secs",
    "release_secs",
    "cooldown_seconds",
    "baseline_rss_mb",
    "hold_end_rss_mb",
    "rss_after_cooldown_mb",
    "peak_rss_mb",
    "rss_growth_per_player_mb",
    "cooldown_growth_retained_ratio",
    "cooldown_retention_vs_peak_ratio",
    "post_churn_cycles",
    "post_churn_probe_errors",
]

LATENCY_KEYS = [
    "connect_ms",
    "status_ms",
    "ping_ms",
    "cycle_ms",
    "response_ms",
    "post_churn_cycle_ms",
    "post_churn_status_ms",
    "login_ms",
    "config_ms",
    "total_to_play_ms",
]
SUMMARY_STATS = ["count", "mean", "min", "p50", "p95", "p99", "max"]

SEGMENT_KEYS = ["join_segment", "hold_segment", "cooldown_segment", "total_segment"]
SEGMENT_FIELDS = [
    "wall_secs",
    "rss_first_mb",
    "rss_end_mb",
    "rss_avg_mb",
    "rss_peak_mb",
    "rss_min_mb",
    "rss_samples",
    "cpu_seconds",
    "cpu_fraction",
]


def load_summary(path: str | Path) -> tuple[Path, dict]:
    p = Path(path).expanduser().resolve()
    if p.is_dir():
        p = p / "summary.json"
    if not p.is_file():
        raise FileNotFoundError(f"summary.json not found: {p}")
    return p, json.loads(p.read_text(encoding="utf-8"))


def _num(value) -> float:
    if value is None:
        return np.nan
    if isinstance(value, bool):
        return 1.0 if value else 0.0
    if isinstance(value, (int, float)):
        f = float(value)
        return f if math.isfinite(f) else np.nan
    return np.nan


def flatten_runs(summary: dict) -> pd.DataFrame:
    """One row per benchmark run with every metric flattened into columns."""
    rows: list[dict] = []
    for run in summary.get("runs", []):
        res = run.get("result") or {}
        row: dict = {
            "repeat": run.get("repeat"),
            "target": run.get("target"),
            "scenario": run.get("scenario"),
            "kind": res.get("kind"),
            "players": res.get("players", 0),
            "ok": bool(res.get("ok")),
            "error": res.get("error"),
            "log_file": res.get("log_file"),
            "internal_error": res.get("internal_error"),
        }
        for src, dst in STARTUP_MAP.items():
            row[dst] = _num((res.get("startup") or {}).get(src))
        for src, dst in EXTERNAL_MAP.items():
            row[dst] = _num((res.get("external") or {}).get(src))
        for src, dst in INTERNAL_MAP.items():
            row[dst] = _num((res.get("internal") or {}).get(src))
        for src, dst in SHUTDOWN_MAP.items():
            row[dst] = _num((res.get("shutdown") or {}).get(src))
        log = res.get("log") or {}
        row["log_error_log_lines"] = _num(log.get("error_log_lines"))
        row["log_lag_warning_count"] = _num(log.get("lag_warning_count"))

        load = res.get("load") or {}
        for key in LOAD_SCALARS:
            row[f"load_{key}"] = _num(load.get(key))
        for key in LATENCY_KEYS:
            sub = load.get(key)
            if isinstance(sub, dict):
                for stat in SUMMARY_STATS:
                    row[f"load_{key}_{stat}"] = _num(sub.get(stat))
        for key in SEGMENT_KEYS:
            sub = load.get(key)
            if isinstance(sub, dict):
                for field in SEGMENT_FIELDS:
                    row[f"load_{key}_{field}"] = _num(sub.get(field))

        ops = row.get("load_ops")
        errs = row.get("load_error_count")
        if pd.notna(errs) and pd.notna(ops):
            row["churn_error_rate_pct"] = 100.0 * errs / (ops + errs) if (ops + errs) > 0 else 0.0
        ops_rate = row.get("load_ops_per_sec")
        cpu = row.get("ext_cpu_fraction")
        if pd.notna(ops_rate) and ops_rate > 0 and pd.notna(cpu):
            row["cpu_ms_per_1k_ops"] = cpu * 1_000_000.0 / ops_rate
        client_cpu = row.get("load_client_cpu_fraction")
        if pd.notna(client_cpu) and pd.notna(cpu) and cpu > 0:
            row["client_server_cpu_ratio"] = client_cpu / cpu
        rows.append(row)
    df = pd.DataFrame(rows)
    if not df.empty:
        df["ok"] = df["ok"].astype(bool)
    return df


def resolve_targets(summary: dict, runs_df: pd.DataFrame) -> list[str]:
    present = list(dict.fromkeys(runs_df["target"].dropna().tolist())) if not runs_df.empty else []
    ordered = [t for t in TARGET_ORDER if t in present]
    ordered += [t for t in present if t not in ordered]
    return ordered


def build_metrics_df(summary: dict) -> pd.DataFrame:
    comp = summary.get("comparison") or {}
    rows: list[dict] = []
    for dim_index, dim in enumerate(comp.get("dimensions", [])):
        for m in dim.get("metrics", []):
            ov = (m.get("values") or {}).get(OURS) or {}
            tv = (m.get("values") or {}).get(THEIRS) or {}
            ours_med = ov.get("median")
            theirs_med = tv.get("median")
            direction = m.get("direction", "lower")
            adv = np.nan
            if (
                ours_med is not None
                and theirs_med is not None
                and float(theirs_med) != 0
                and float(ours_med) > 0
                and float(theirs_med) > 0
            ):
                ratio = float(ours_med) / float(theirs_med)
                adv = math.log10(ratio) * (1.0 if direction == "higher" else -1.0)
            rows.append(
                {
                    "dimension_order": dim_index,
                    "dimension": dim.get("id"),
                    "dimension_title": dim.get("title"),
                    "dimension_title_th": dim.get("title_th"),
                    "key": m.get("key"),
                    "label": m.get("label"),
                    "unit": m.get("unit"),
                    "direction": direction,
                    "display": m.get("display", "number"),
                    "scenario": m.get("scenario"),
                    "ours_median": ours_med,
                    "ours_min": ov.get("min"),
                    "ours_max": ov.get("max"),
                    "ours_n": ov.get("n"),
                    "theirs_median": theirs_med,
                    "theirs_min": tv.get("min"),
                    "theirs_max": tv.get("max"),
                    "theirs_n": tv.get("n"),
                    "diff_pct": m.get("diff_pct"),
                    "winner": m.get("winner", "insufficient_data"),
                    "advantage_log10": adv,
                }
            )
    return pd.DataFrame(rows)


def build_dimension_df(summary: dict) -> pd.DataFrame:
    comp = summary.get("comparison") or {}
    rows = []
    for dim in comp.get("dimensions", []):
        rows.append(
            {
                "id": dim.get("id"),
                "title": dim.get("title"),
                "title_th": dim.get("title_th"),
                "winner": dim.get("winner"),
                "hybridmc_wins": (dim.get("wins") or {}).get(OURS, 0),
                "purpur_wins": (dim.get("wins") or {}).get(THEIRS, 0),
                "ties": dim.get("ties", 0),
                "compared_metrics": dim.get("compared_metrics", 0),
                "insufficient_metrics": dim.get("insufficient_metrics", 0),
            }
        )
    return pd.DataFrame(rows)


def build_capabilities_df(summary: dict) -> pd.DataFrame:
    comp = summary.get("comparison") or {}
    rows = []
    for row in comp.get("capabilities", []):
        support = row.get("support") or {}
        rows.append(
            {
                "feature": row.get("feature"),
                "label": row.get("label"),
                "label_th": row.get("label_th"),
                "hybridmc": bool(support.get(OURS)),
                "purpur": bool(support.get(THEIRS)),
            }
        )
    return pd.DataFrame(rows)


# --------------------------------------------------------------------------- #
# statistics helpers shared by charts & report
# --------------------------------------------------------------------------- #


def stat_values(values) -> dict | None:
    clean: list[float] = []
    for v in values:
        if v is None:
            continue
        try:
            f = float(v)
        except (TypeError, ValueError):
            continue
        if math.isfinite(f):
            clean.append(f)
    if not clean:
        return None
    return {
        "median": float(np.median(clean)),
        "mean": float(np.mean(clean)),
        "std": float(np.std(clean, ddof=1)) if len(clean) > 1 else 0.0,
        "min": float(min(clean)),
        "max": float(max(clean)),
        "n": len(clean),
        "points": clean,
    }


def run_values(runs_df: pd.DataFrame, scenario: str, column: str, target: str) -> list[float]:
    if runs_df.empty or column not in runs_df.columns:
        return []
    mask = (
        (runs_df["target"] == target)
        & (runs_df["scenario"] == scenario)
        & runs_df["ok"]
    )
    return [float(v) for v in runs_df.loc[mask, column].tolist() if pd.notna(v)]


def stats_for_scenario(runs_df: pd.DataFrame, scenario: str, column: str, targets: list[str]) -> dict:
    return {t: stat_values(run_values(runs_df, scenario, column, t)) for t in targets}


def stats_matrix_for(
    runs_df: pd.DataFrame,
    defs: list[tuple[str, str, str]],
    targets: list[str],
) -> tuple[list[str], list[list[dict | None]]]:
    """defs: [(label, scenario, column)] -> categories and [category][target] stats."""
    categories: list[str] = []
    matrix: list[list[dict | None]] = []
    for label, scenario, column in defs:
        categories.append(label)
        by_target = stats_for_scenario(runs_df, scenario, column, targets)
        matrix.append([by_target.get(t) for t in targets])
    return categories, matrix


def startup_cold_warm(runs_df: pd.DataFrame, targets: list[str]) -> dict:
    """First successful ready_secs per target (in execution order) = cold, rest = warm."""
    out: dict = {}
    for t in targets:
        sub = runs_df[
            (runs_df["target"] == t) & runs_df["startup_ready_secs"].notna()
        ]
        vals = sub["startup_ready_secs"].astype(float).tolist()
        out[t] = {
            "cold": stat_values(vals[:1]),
            "warm": stat_values(vals[1:]),
        }
    return out


def login_runs(runs_df: pd.DataFrame, target: str | None = None) -> pd.DataFrame:
    if runs_df.empty:
        return runs_df
    mask = (runs_df["kind"] == "login_hold") & runs_df["ok"]
    if target is not None:
        mask &= runs_df["target"] == target
    return runs_df.loc[mask].copy()


def login_player_counts(runs_df: pd.DataFrame) -> list[int]:
    sub = login_runs(runs_df)
    if sub.empty:
        return []
    return sorted({int(p) for p in sub["players"].dropna().tolist()})


def login_stats_for(
    runs_df: pd.DataFrame, column: str, players: int, targets: list[str]
) -> dict:
    sub = login_runs(runs_df)
    out: dict = {}
    for t in targets:
        if column not in sub.columns:
            out[t] = None
            continue
        vals = sub.loc[(sub["target"] == t) & (sub["players"] == players), column].tolist()
        out[t] = stat_values(vals)
    return out


def login_stats_by_player(
    runs_df: pd.DataFrame, column: str, targets: list[str]
) -> tuple[list[int], list[dict]]:
    players = login_player_counts(runs_df)
    by_x = [login_stats_for(runs_df, column, p, targets) for p in players]
    return players, by_x


def build_login_scaling_df(runs_df: pd.DataFrame) -> pd.DataFrame:
    sub = login_runs(runs_df)
    if sub.empty:
        return pd.DataFrame()
    cols = {
        "success_rate": "load_success_rate",
        "time_to_all_play_secs": "load_time_to_all_play_secs",
        "login_p50_ms": "load_total_to_play_ms_p50",
        "login_p95_ms": "load_total_to_play_ms_p95",
        "login_throughput_per_sec": "load_login_throughput_per_sec",
        "baseline_rss_mb": "load_baseline_rss_mb",
        "hold_rss_avg_mb": "load_hold_segment_rss_avg_mb",
        "hold_rss_peak_mb": "load_hold_segment_rss_peak_mb",
        "hold_end_rss_mb": "load_hold_end_rss_mb",
        "rss_after_cooldown_mb": "load_rss_after_cooldown_mb",
        "rss_growth_per_player_mb": "load_rss_growth_per_player_mb",
        "cooldown_retained_ratio": "load_cooldown_growth_retained_ratio",
        "hold_cpu_fraction": "load_hold_segment_cpu_fraction",
        "mspt_avg": "int_mspt_avg",
        "mspt_max": "int_mspt_max",
        "tps": "int_tps",
    }
    records = []
    for (players, target), grp in sub.groupby(["players", "target"], sort=False):
        rec = {"players": int(players), "target": target, "n": len(grp)}
        for name, col in cols.items():
            rec[name] = float(grp[col].median()) if col in grp.columns and grp[col].notna().any() else np.nan
        records.append(rec)
    df = pd.DataFrame(records)
    if not df.empty:
        df["target_order"] = df["target"].map({t: i for i, t in enumerate(TARGET_ORDER)}).fillna(9)
        df = df.sort_values(["players", "target_order"]).drop(columns="target_order").reset_index(drop=True)
    return df


def build_telemetry_df(runs_df: pd.DataFrame) -> pd.DataFrame:
    if runs_df.empty:
        return pd.DataFrame()
    sub = runs_df[runs_df["ok"]].copy()
    cols = {
        "rss_avg_mb": "ext_rss_avg_mb",
        "cpu_fraction": "ext_cpu_fraction",
        "mspt_avg": "int_mspt_avg",
        "mspt_min": "int_mspt_min",
        "mspt_p50": "int_mspt_p50",
        "mspt_p95": "int_mspt_p95",
        "mspt_p99": "int_mspt_p99",
        "mspt_max": "int_mspt_max",
        "tps": "int_tps",
        "players_online": "int_players_online",
        "tick_overruns_delta": "int_tick_overruns_delta",
        "protocol_errors_delta": "int_protocol_errors_delta",
        "slow_consumer_drops_delta": "int_slow_consumer_drops_delta",
        "packets_in_per_sec": "int_packets_in_per_sec",
        "packets_out_per_sec": "int_packets_out_per_sec",
        "log_error_lines": "log_error_log_lines",
        "log_lag_warnings": "log_lag_warning_count",
    }
    records = []
    for (target, scenario), grp in sub.groupby(["target", "scenario"], sort=False):
        rec = {"target": target, "scenario": scenario, "n": len(grp)}
        for name, col in cols.items():
            rec[name] = float(grp[col].median()) if col in grp.columns and grp[col].notna().any() else np.nan
        records.append(rec)
    return pd.DataFrame(records)


def linear_fit(xs: list[float], ys: list[float]) -> dict | None:
    pairs = [(x, y) for x, y in zip(xs, ys) if x is not None and y is not None and math.isfinite(float(x)) and math.isfinite(float(y))]
    if len(pairs) < 2:
        return None
    x = np.array([p[0] for p in pairs], dtype=float)
    y = np.array([p[1] for p in pairs], dtype=float)
    slope, intercept = np.polyfit(x, y, 1)
    pred = slope * x + intercept
    ss_res = float(np.sum((y - pred) ** 2))
    ss_tot = float(np.sum((y - np.mean(y)) ** 2))
    r2 = 1.0 - ss_res / ss_tot if ss_tot > 1e-12 else (1.0 if ss_res < 1e-12 else 0.0)
    return {
        "slope": float(slope),
        "intercept": float(intercept),
        "r2": float(r2),
        "n": len(pairs),
    }


def fmt_val(value, unit: str, display: str = "number") -> str:
    if value is None:
        return "n/a"
    try:
        v = float(value)
    except (TypeError, ValueError):
        return str(value)
    if not math.isfinite(v):
        return "n/a"
    if display == "ratio":
        return f"{v * 100:.2f}%"
    if unit == "%":
        return f"{v:.2f}%"
    if display == "integer" or unit == "count":
        return f"{v:,.0f}"
    if unit == "s":
        return f"{v:.3f} s" if abs(v) < 10 else f"{v:.2f} s"
    if unit == "ms":
        a = abs(v)
        if a == 0:
            return "0 ms"
        if a < 0.01:
            return f"{v:.4f} ms"
        if a < 10:
            return f"{v:.3f} ms"
        return f"{v:.1f} ms"
    if unit == "ms CPU":
        return f"{v:.2f} ms CPU"
    if unit == "MB":
        return f"{v:,.1f} MB" if abs(v) < 1000 else f"{v:,.0f} MB"
    if unit == "MB/player":
        return f"{v:.2f} MB/player"
    if unit == "ops/s":
        return f"{v:,.0f} ops/s"
    if unit == "cores":
        return f"{v:.3f} cores"
    if unit == "hz":
        return f"{v:.2f} Hz"
    return f"{v:,.3f} {unit}".strip()


def fmt_num_only(value, unit: str, display: str = "number") -> str:
    """Compact number without unit, for bar labels where axis carries the unit."""
    if value is None:
        return ""
    try:
        v = float(value)
    except (TypeError, ValueError):
        return str(value)
    if not math.isfinite(v):
        return ""
    if display == "ratio":
        return f"{v * 100:.1f}%"
    if unit == "%":
        return f"{v:.2f}%"
    if display == "integer" or unit == "count":
        return f"{v:,.0f}"
    a = abs(v)
    if a == 0:
        return "0"
    if a >= 1000:
        return f"{v:,.0f}"
    if a >= 100:
        return f"{v:.1f}"
    if a >= 10:
        return f"{v:.2f}".rstrip("0").rstrip(".")
    if a >= 1:
        return f"{v:.3f}".rstrip("0").rstrip(".")
    if a >= 0.01:
        return f"{v:.4f}".rstrip("0").rstrip(".")
    return f"{v:.5f}".rstrip("0").rstrip(".")


def fmt_diff(diff_pct) -> str:
    if diff_pct is None:
        return "n/a"
    try:
        d = float(diff_pct)
    except (TypeError, ValueError):
        return "n/a"
    if not math.isfinite(d):
        return "n/a"
    if abs(d) < 0.05:
        return "0.0%"
    return f"{d:+.1f}%"


def md_table(headers: list[str], rows: list[list[str]]) -> str:
    def esc(text: str) -> str:
        return str(text).replace("|", "\\|").replace("\n", "<br>")

    lines = ["| " + " | ".join(esc(h) for h in headers) + " |"]
    lines.append("| " + " | ".join(["---"] * len(headers)) + " |")
    for row in rows:
        lines.append("| " + " | ".join(esc(c) for c in row) + " |")
    return "\n".join(lines)
