"""Scaling, memory, internal-telemetry, relative-gap and capability charts."""

from __future__ import annotations

import math
from pathlib import Path

import numpy as np
import pandas as pd
import matplotlib.pyplot as plt
from matplotlib.patches import Patch

from .charts import _color, _short, draw_bars, draw_lines, save_fig
from .data import (
    OURS,
    THEIRS,
    TARGET_COLORS,
    TIE_COLOR,
    fmt_val,
    login_player_counts,
    login_runs,
    login_stats_by_player,
    run_values,
    stat_values,
    stats_for_scenario,
    stats_matrix_for,
)


def _empty(ax) -> None:
    ax.set_axis_off()


def fig_login_scaling(runs_df: pd.DataFrame, targets: list[str], out_dir: Path) -> Path | None:
    if not login_runs(runs_df).shape[0]:
        return None
    panels = [
        ("Login -> play latency P50", "load_total_to_play_ms_p50", "ms", True, "ms (log scale)"),
        ("Login -> play latency P95", "load_total_to_play_ms_p95", "ms", True, "ms (log scale)"),
        ("Time until all bots in play", "load_time_to_all_play_secs", "s", False, "seconds"),
        ("RSS average during hold", "load_hold_segment_rss_avg_mb", "MB", False, "MB"),
        ("RSS growth per player", "load_rss_growth_per_player_mb", "MB/player", False, "MB / player"),
        ("CPU during hold", "load_hold_segment_cpu_fraction", "cores", False, "cores (fraction of 1 core)"),
        ("MSPT average during hold", "int_mspt_avg", "ms", True, "ms (log scale)"),
        ("TPS during hold", "int_tps", "hz", False, "ticks / s"),
        ("RSS after disconnect + cooldown", "load_rss_after_cooldown_mb", "MB", False, "MB"),
    ]
    players = login_player_counts(runs_df)
    fig, axes = plt.subplots(3, 3, figsize=(14.6, 12.2))
    for idx, (title, column, unit, log, ylabel) in enumerate(panels):
        ax = axes[idx // 3][idx % 3]
        xs, by_x = login_stats_by_player(runs_df, column, targets)
        if not xs or all(all(v is None for v in bx.values()) for bx in by_x):
            _empty(ax)
            ax.set_title(title, loc="left")
            ax.text(0.5, 0.5, "no data", ha="center", va="center", color="#9CA3AF", transform=ax.transAxes)
            continue
        series = [
            {
                "name": _short(t),
                "color": _color(t),
                "values": [bx.get(t) for bx in by_x],
            }
            for t in targets
        ]
        draw_lines(
            ax,
            xs,
            series,
            unit,
            log=log,
            title=title,
            ylabel=ylabel,
            xlabel="Players",
            legend=(idx == 0),
            label_fontsize=7.6,
        )
    sub = login_runs(runs_df)
    success_parts = []
    for t in targets:
        vals = sub.loc[sub["target"] == t, "load_success_rate"]
        if len(vals):
            success_parts.append(f"{_short(t)} {vals.min() * 100:.0f}–{vals.max() * 100:.0f}%")
    fig.suptitle("Login capacity and held-player scaling — bots join concurrently, hold, then disconnect", x=0.02, ha="left", y=1.005, fontsize=14.5, fontweight="bold")
    subtitle = "Median across repeats (bands/error bars show min–max). Success rate: " + " · ".join(success_parts) if success_parts else ""
    fig.text(0.02, 0.962, subtitle + " · HybridMC-RS and Purpur login surfaces differ (see scope note).", fontsize=8.8, color="#4B5563")
    fig.tight_layout(rect=[0, 0, 1, 0.95])
    return save_fig(fig, out_dir, "fig07_login_scaling.png")


def fig_memory_lifecycle(runs_df: pd.DataFrame, targets: list[str], out_dir: Path) -> Path | None:
    players = login_player_counts(runs_df)
    if not players:
        return None
    sub = login_runs(runs_df)
    cats = ["Baseline", "Hold avg", "Hold peak", "Hold end", "After cooldown"]
    cols = [
        "load_baseline_rss_mb",
        "load_hold_segment_rss_avg_mb",
        "load_hold_segment_rss_peak_mb",
        "load_hold_end_rss_mb",
        "load_rss_after_cooldown_mb",
    ]
    n = len(players)
    ncols = 1 if n == 1 else 2
    nrows = math.ceil(n / ncols)
    fig, axes = plt.subplots(nrows, ncols, figsize=(12.6 if ncols == 1 else 15.0, 3.0 * nrows + 1.6), squeeze=False)
    for idx, p in enumerate(players):
        ax = axes[idx // ncols][idx % ncols]
        matrix = []
        for col in cols:
            row_stats = []
            for t in targets:
                vals = sub.loc[(sub["target"] == t) & (sub["players"] == p), col].tolist() if col in sub.columns else []
                row_stats.append(stat_values(vals))
            matrix.append(row_stats)
        series = [
            {
                "name": _short(t),
                "color": _color(t),
                "stats": [matrix[ci][ti] for ci in range(len(cols))],
            }
            for ti, t in enumerate(targets)
        ]
        draw_bars(
            ax,
            cats,
            series,
            "MB",
            title=f"{p} players held",
            ylabel="RSS (MB)",
            label_fontsize=6.9,
            legend=(idx == 0),
            legend_loc="upper left",
            show_points=True,
        )
    for idx in range(n, nrows * ncols):
        _empty(axes[idx // ncols][idx % ncols])
    handles = [Patch(facecolor=_color(t), label=_short(t)) for t in targets]
    fig.legend(handles=handles, loc="upper right", bbox_to_anchor=(0.985, 0.955), ncol=len(targets), fontsize=9.2, frameon=False)
    fig.suptitle("Memory lifecycle — baseline, hold, peak and after disconnect + cooldown", x=0.02, ha="left", y=1.025, fontsize=14.5, fontweight="bold")
    fig.text(0.02, 0.945, "RSS from the external OS sampler (median across repeats; dots = individual runs). HybridMC-RS has no JVM/chunks yet — not a like-for-like gameplay memory comparison.", fontsize=8.8, color="#4B5563")
    fig.tight_layout(rect=[0, 0, 1, 0.895])
    return save_fig(fig, out_dir, "fig08_memory_lifecycle.png")


def fig_internal_telemetry(runs_df: pd.DataFrame, targets: list[str], summary: dict, out_dir: Path) -> Path | None:
    work = runs_df[runs_df["ok"]] if not runs_df.empty else runs_df
    if work.empty:
        return None
    meta_order = [
        s.get("name")
        for s in ((summary.get("meta") or {}).get("benchmark") or {}).get("scenarios", [])
        if s.get("name")
    ]
    present = list(dict.fromkeys(work["scenario"].tolist()))
    scenarios = [s for s in meta_order if s in present] or present
    fig, axes = plt.subplots(1, 2, figsize=(14.6, 5.5))

    # Left: average MSPT by scenario for both targets
    matrix = []
    for sc in scenarios:
        row = []
        for t in targets:
            vals = work.loc[(work["target"] == t) & (work["scenario"] == sc), "int_mspt_avg"].tolist() if "int_mspt_avg" in work.columns else []
            row.append(stat_values(vals))
        matrix.append(row)
    series = [
        {"name": _short(t), "color": _color(t), "stats": [matrix[ci][ti] for ci in range(len(scenarios))]}
        for ti, t in enumerate(targets)
    ]
    draw_bars(
        axes[0],
        scenarios,
        series,
        "ms",
        title="MSPT average by scenario (median, log scale)",
        ylabel="ms (log scale)",
        log=True,
        rotate=14,
        label_fontsize=6.9,
        legend_loc="upper left",
    )

    # Right: HybridMC percentiles, or Purpur avg/min/max when HybridMC absent
    if OURS in targets:
        defs = [
            ("P50", "int_mspt_p50", "#93C5FD"),
            ("P95", "int_mspt_p95", "#60A5FA"),
            ("P99", "int_mspt_p99", "#2563EB"),
            ("Max", "int_mspt_max", "#1E3A8A"),
        ]
        title = "HybridMC-RS tick-time percentiles (median across repeats)"
        detail = "analysis/latest.json rolling tick window (up to 4096 samples)"
    else:
        defs = [
            ("Avg", "int_mspt_avg", "#FDBA74"),
            ("Min", "int_mspt_min", "#F97316"),
            ("Max", "int_mspt_max", "#9A3412"),
        ]
        title = "Purpur MSPT avg/min/max (median across repeats)"
        detail = "RCON /mspt 5-second window"
    series2 = []
    for name, col, color in defs:
        sts = []
        for sc in scenarios:
            vals = work.loc[work["scenario"] == sc, col].tolist() if col in work.columns else []
            sts.append(stat_values(vals))
        series2.append({"name": name, "color": color, "stats": sts})
    draw_bars(
        axes[1],
        scenarios,
        series2,
        "ms",
        title=title,
        ylabel="ms (log scale)",
        log=True,
        rotate=14,
        label_fontsize=6.6,
        legend=True,
        legend_loc="upper left",
        legend_ncol=2,
        show_points=False,
    )
    fig.suptitle("Internal tick telemetry — definitions differ between targets", x=0.02, ha="left", y=1.005, fontsize=14.5, fontweight="bold")
    fig.text(
        0.02,
        0.955,
        "Left: both targets (HybridMC-RS elapsed per tick vs Purpur RCON /mspt 5-second window). "
        "Right: HybridMC-RS rolling tick window (up to 4096 samples); percentiles are not available from Purpur /mspt.",
        fontsize=8.8,
        color="#4B5563",
    )
    fig.tight_layout(rect=[0, 0, 1, 0.91])
    return save_fig(fig, out_dir, "fig09_internal_telemetry.png")


def fig_relative_gap(metrics_df: pd.DataFrame, out_dir: Path) -> Path | None:
    if metrics_df.empty:
        return None
    m = metrics_df.dropna(subset=["advantage_log10"]).copy()
    if m.empty:
        return None
    items: list[tuple[str, object]] = []
    for _, dim_grp in m.groupby("dimension_order", sort=True):
        items.append(("header", str(dim_grp["dimension_title"].iloc[0])))
        for _, row in dim_grp.iterrows():
            items.append(("metric", row))
    n = len(items)
    fig_h = max(7.5, 0.255 * n + 2.1)
    fig, ax = plt.subplots(figsize=(15.5, fig_h))
    ys = list(range(n - 1, -1, -1))
    bar_rows = []
    label_rows = []
    header_rows = []
    for (kind, item), y in zip(items, ys):
        if kind == "header":
            header_rows.append((y, item))
        else:
            row = item
            gap = float(row["advantage_log10"])
            bar_rows.append((y, gap, row))
            label_rows.append((y, str(row["label"]).replace("→", "->")))
            winner = row["winner"]
            color = TARGET_COLORS[OURS] if winner == OURS else (TARGET_COLORS[THEIRS] if winner == THEIRS else TIE_COLOR)
            ax.barh([y], [gap], color=color, height=0.68, zorder=3)
    gaps = [g for _, g, _ in bar_rows]
    lo_data, hi_data = min(min(gaps), 0.0), max(max(gaps), 0.0)
    span = max(hi_data - lo_data, 0.6)
    has_neg = any(g < 0 for g in gaps)
    has_nonneg = any(g >= 0 for g in gaps)
    left_margin = span * 0.34 if has_neg else span * 0.02
    right_margin = span * 0.34 if has_nonneg else span * 0.02
    x_left = lo_data - left_margin
    x_right = hi_data + right_margin
    ax.set_xlim(x_left, x_right)
    ax.set_ylim(-0.8, n - 0.15)
    ax.axvspan(-math.log10(1.02), math.log10(1.02), color="#F3F4F6", zorder=0)
    ax.axvline(0.0, color="#374151", linewidth=1.0, zorder=2)
    for y, title in header_rows:
        ax.text(x_left + span * 0.012, y, title.upper(), fontsize=8.8, fontweight="bold", color="#111827", va="center", ha="left", zorder=5)
    # separators above each header except the first
    for y, _ in header_rows[1:]:
        ax.axhline(y + 0.52, color="#E5E7EB", linewidth=0.9, zorder=1)
    ax.set_yticks([y for y, _ in label_rows])
    ax.set_yticklabels([t for _, t in label_rows], fontsize=7.8)
    ax.tick_params(axis="y", length=0)
    ax.grid(axis="x", visible=True)
    ax.grid(axis="y", visible=False)
    x_pos_text = hi_data + span * 0.015
    x_neg_text = lo_data - span * 0.015
    for y, gap, row in bar_rows:
        text = f"{fmt_val(row['ours_median'], row['unit'], row['display'])} vs {fmt_val(row['theirs_median'], row['unit'], row['display'])}"
        if gap >= 0:
            ax.text(x_pos_text, y, text, va="center", ha="left", fontsize=7.2, color="#4B5563", zorder=6)
        else:
            # Negative bars occupy only the left side of the row; keep their
            # label in the clean column to the right of zero so it never
            # collides with the long y-axis tick labels.
            ax.text(span * 0.015, y, text, va="center", ha="left", fontsize=7.2, color="#4B5563", zorder=6)
    ticks_min = int(math.floor(lo_data))
    ticks_max = int(math.ceil(hi_data))
    ticks = list(range(ticks_min, ticks_max + 1))
    ax.set_xticks(ticks)
    ax.set_xticklabels([f"{t:+d}" if t != 0 else "0" for t in ticks])
    ax.set_xlabel("log10 relative gap  ( + = HybridMC-RS better · − = Purpur better · ±1 = 10× difference )")
    ax.set_title("Relative performance gap by metric (median of repeats)", loc="left", pad=30, fontsize=14.5)
    ax.text(
        0.0,
        1.012,
        "Bar = direction-adjusted log10(HybridMC-RS / Purpur). Labels show median: HybridMC-RS vs Purpur. Grey band = ±2% tie tolerance (0% for error counts).",
        transform=ax.transAxes,
        fontsize=8.3,
        color="#4B5563",
        va="bottom",
    )
    handles = [
        Patch(facecolor=TARGET_COLORS[OURS], label="HybridMC-RS better"),
        Patch(facecolor=TARGET_COLORS[THEIRS], label="Purpur better"),
        Patch(facecolor=TIE_COLOR, label="Tie"),
    ]
    ax.legend(handles=handles, loc="lower left", fontsize=8.2, frameon=True, facecolor="white", edgecolor="#E5E7EB", framealpha=0.95)
    fig.subplots_adjust(left=0.33, right=0.985, top=0.955, bottom=0.055)
    return save_fig(fig, out_dir, "fig10_relative_gap.png")


def fig_capability_matrix(summary: dict, targets: list[str], out_dir: Path) -> Path | None:
    comp = summary.get("comparison") or {}
    caps = comp.get("capabilities") or []
    if not caps:
        return None
    n = len(caps)
    fig_h = max(4.4, 0.5 * n + 2.2)
    fig, ax = plt.subplots(figsize=(11.6, fig_h))
    ax.set_axis_off()
    ax.set_xlim(0, 1)
    ax.set_ylim(-1.5, n + 1.4)
    col_feature, col_targets = 0.03, [0.62, 0.82]
    ax.text(col_feature, n + 0.55, "Feature", fontsize=10.5, fontweight="bold", va="center", ha="left", color="#111827")
    for ti, t in enumerate(targets[:2]):
        ax.text(col_targets[ti], n + 0.55, _short(t), fontsize=10.5, fontweight="bold", va="center", ha="center", color="#111827")
    for i, row in enumerate(caps):
        y = n - 1 - i
        if i % 2 == 0:
            ax.add_patch(plt.Rectangle((0.0, y - 0.45), 1.0, 0.9, facecolor="#F9FAFB", edgecolor="none", zorder=0))
        ax.text(col_feature, y, str(row.get("label", "")).replace("→", "->"), fontsize=9.2, va="center", ha="left", color="#111827")
        support = row.get("support") or {}
        for ti, t in enumerate(targets[:2]):
            ok = bool(support.get(t))
            x = col_targets[ti]
            face = "#DCFCE7" if ok else "#FEE2E2"
            edge = "#86EFAC" if ok else "#FCA5A5"
            text_color = "#166534" if ok else "#991B1B"
            ax.add_patch(plt.Rectangle((x - 0.078, y - 0.33), 0.156, 0.66, facecolor=face, edgecolor=edge, linewidth=0.8, zorder=2))
            ax.text(x, y, "YES" if ok else "NO", ha="center", va="center", fontsize=8.8, fontweight="bold", color=text_color, zorder=3)
    ax.set_title("Feature coverage — what can actually be measured today", loc="left", fontsize=14.5, fontweight="bold", pad=32)
    ax.text(
        0.0,
        n + 1.1,
        "Shared surface measured: status ping · offline login -> play · held sessions · connection churn. Gameplay (chunks, movement, entities, redstone, plugins) is NOT comparable yet.",
        fontsize=8.7,
        color="#4B5563",
        va="center",
    )
    ax.text(
        0.0,
        -1.2,
        "Source: bench/benchkit/targets.py CAPABILITIES. HybridMC-RS lacks vanilla join (Registry Data / Join Game / chunks), world simulation and embedded JVM/Bukkit.",
        fontsize=8.0,
        color="#6B7280",
        va="center",
    )
    fig.subplots_adjust(left=0.02, right=0.985, top=0.88, bottom=0.02)
    return save_fig(fig, out_dir, "fig11_capability_matrix.png")
