"""Core matplotlib charts (styling, primitives, startup/idle/status/churn)."""

from __future__ import annotations

import textwrap
from pathlib import Path

import numpy as np
import pandas as pd
import matplotlib

matplotlib.use("Agg")
import matplotlib.font_manager as fm  # noqa: E402
import matplotlib.pyplot as plt  # noqa: E402
from matplotlib.patches import Patch  # noqa: E402

from .data import (  # noqa: E402
    OURS,
    THEIRS,
    TARGET_COLORS,
    TARGET_DARK,
    TARGET_SHORT,
    TIE_COLOR,
    WINNER_TEXT,
    fmt_num_only,
    fmt_val,
    run_values,
    stat_values,
    startup_cold_warm,
    stats_for_scenario,
    stats_matrix_for,
)


def setup_style() -> None:
    names = {f.name for f in fm.fontManager.ttflist}
    family = next((n for n in ("Helvetica Neue", "Arial", "DejaVu Sans") if n in names), "DejaVu Sans")
    plt.rcParams.update(
        {
            "figure.dpi": 110,
            "savefig.dpi": 160,
            "font.family": family,
            "font.size": 10.0,
            "axes.titlesize": 12.0,
            "axes.titleweight": "bold",
            "axes.titlecolor": "#111827",
            "axes.labelsize": 9.8,
            "axes.labelcolor": "#374151",
            "axes.spines.top": False,
            "axes.spines.right": False,
            "axes.spines.left": True,
            "axes.spines.bottom": True,
            "axes.edgecolor": "#D1D5DB",
            "axes.grid": True,
            "axes.axisbelow": True,
            "grid.color": "#E5E7EB",
            "grid.linewidth": 0.7,
            "xtick.color": "#4B5563",
            "ytick.color": "#4B5563",
            "xtick.labelsize": 9.0,
            "ytick.labelsize": 9.0,
            "legend.frameon": False,
            "figure.facecolor": "white",
            "axes.facecolor": "white",
            "savefig.bbox": "tight",
            "savefig.pad_inches": 0.25,
        }
    )


def save_fig(fig, out_dir: Path, name: str) -> Path:
    path = out_dir / name
    fig.savefig(path)
    plt.close(fig)
    return path


def _color(target: str) -> str:
    return TARGET_COLORS.get(target, "#6B7280")


def _short(target: str) -> str:
    return TARGET_SHORT.get(target, target)


def target_series(targets: list[str], stats_by_target: dict, key: str) -> list[dict]:
    """Build series dicts for draw_bars from {target: [stats per category]}."""
    return [
        {
            "name": _short(t),
            "color": _color(t),
            "stats": stats_by_target.get(t, []),
        }
        for t in targets
    ]


def draw_bars(
    ax,
    categories: list[str],
    series: list[dict],
    unit: str,
    display: str = "number",
    *,
    log: bool = False,
    title: str = "",
    ylabel: str = "",
    annotate: bool = True,
    show_points: bool = True,
    label_fontsize: float = 7.8,
    rotate: float = 0,
    legend: bool = True,
    width_total: float = 0.78,
    legend_loc: str = "best",
    legend_fontsize: float = 8.4,
    legend_anchor=None,
    legend_ncol: int = 1,
) -> None:
    ncat = len(categories)
    ns = len(series)
    x = np.arange(ncat, dtype=float)
    width = width_total / max(ns, 1)
    vals: list[float] = []
    for si, s in enumerate(series):
        sts = s.get("stats") or []
        offs = x - width_total / 2 + width * (si + 0.5)
        heights = []
        for ci in range(ncat):
            st = sts[ci] if ci < len(sts) else None
            h = st.get("median") if isinstance(st, dict) else None
            h = float(h) if h is not None else None
            if h is not None and (not log or h > 0):
                vals.append(h)
            heights.append(h)
        draw_heights = [h if (h is not None and (not log or h > 0)) else np.nan for h in heights]
        ax.bar(
            offs,
            draw_heights,
            width=width * 0.9,
            color=s.get("color", "#6B7280"),
            label=s.get("name"),
            zorder=3,
            linewidth=0,
            alpha=0.96,
        )
        if show_points:
            for xi, st in zip(offs, [sts[ci] if ci < len(sts) else None for ci in range(ncat)]):
                if not isinstance(st, dict):
                    continue
                pts = [float(p) for p in st.get("points", []) if (not log or p > 0)]
                if pts:
                    jit = np.linspace(-width * 0.17, width * 0.17, len(pts)) if len(pts) > 1 else [0.0]
                    ax.scatter(
                        [xi + j for j in jit],
                        pts,
                        s=13,
                        facecolor="white",
                        edgecolor="#111827",
                        linewidth=0.7,
                        zorder=5,
                        alpha=0.9,
                    )
        if annotate:
            for xi, h in zip(offs, heights):
                if h is None or (log and h <= 0):
                    continue
                txt = fmt_num_only(h, unit, display)
                if not txt:
                    continue
                if h < 0:
                    ax.annotate(
                        txt, (xi, h), xytext=(0, -4), textcoords="offset points",
                        ha="center", va="top", fontsize=label_fontsize, color="#1F2937", zorder=6,
                    )
                else:
                    ax.annotate(
                        txt, (xi, h), xytext=(0, 3), textcoords="offset points",
                        ha="center", va="bottom", fontsize=label_fontsize, color="#1F2937", zorder=6,
                    )
    if log:
        ax.set_yscale("log")
        if vals:
            lo, hi = min(vals), max(vals)
            if lo > 0:
                ax.set_ylim(lo * 0.3, hi * 6.5)
    elif vals:
        lo = min(0.0, min(vals))
        hi = max(0.0, max(vals))
        if hi <= lo:
            hi = lo + 1.0
        if lo < 0:
            ax.set_ylim(lo * 1.3 if lo < 0 else 0, hi * 1.22 if hi > 0 else 1.0)
            ax.axhline(0, color="#9CA3AF", linewidth=0.8, zorder=1)
        else:
            ax.set_ylim(0, hi * 1.2)
    else:
        ax.set_ylim(0, 1)
    ax.set_xticks(x)
    ax.set_xticklabels(categories, rotation=rotate, ha="right" if rotate else "center")
    if title:
        ax.set_title(title, loc="left")
    if ylabel:
        ax.set_ylabel(ylabel)
    ax.margins(x=0.03)
    if legend and ns > 1:
        kwargs = dict(
            fontsize=legend_fontsize,
            loc=legend_loc,
            frameon=True,
            facecolor="white",
            edgecolor="#E5E7EB",
            framealpha=0.92,
            ncol=legend_ncol,
        )
        if legend_anchor is not None:
            kwargs["bbox_to_anchor"] = legend_anchor
        ax.legend(**kwargs)


def draw_lines(
    ax,
    xs: list,
    series: list[dict],
    unit: str,
    display: str = "number",
    *,
    log: bool = False,
    title: str = "",
    ylabel: str = "",
    xlabel: str = "Players",
    annotate: bool = True,
    legend: bool = True,
    label_fontsize: float = 8.0,
    show_band: bool = True,
    annotation_dy: list[float] | None = None,
) -> None:
    all_vals: list[float] = []
    for si, s in enumerate(series):
        sts = s.get("values") or []
        px, py, plo, phi = [], [], [], []
        for x, st in zip(xs, sts):
            if not isinstance(st, dict) or st.get("median") is None:
                continue
            med = float(st["median"])
            if log and med <= 0:
                continue
            px.append(x)
            py.append(med)
            lo = float(st["min"])
            hi = float(st["max"])
            if log:
                lo = lo if lo > 0 else med
                hi = hi if hi > 0 else med
            plo.append(lo)
            phi.append(hi)
        if not px:
            continue
        all_vals.extend(plo)
        all_vals.extend(phi)
        ax.plot(
            px,
            py,
            color=s.get("color", "#6B7280"),
            marker="o",
            markersize=6.5,
            linewidth=2.1,
            label=s.get("name"),
            zorder=4,
            markeredgecolor="white",
            markeredgewidth=1.0,
        )
        if show_band:
            ax.fill_between(px, plo, phi, color=s.get("color", "#6B7280"), alpha=0.14, linewidth=0, zorder=2)
        if annotate:
            if annotation_dy is not None and si < len(annotation_dy):
                dy = annotation_dy[si]
            else:
                dy = 7 if si % 2 == 0 else -13
            for x, y in zip(px, py):
                ax.annotate(
                    fmt_num_only(y, unit, display),
                    (x, y),
                    xytext=(0, dy),
                    textcoords="offset points",
                    ha="center",
                    va="bottom" if dy >= 0 else "top",
                    fontsize=label_fontsize,
                    color=s.get("color", "#374151"),
                    fontweight="bold",
                    zorder=6,
                )
    if log and all_vals:
        ax.set_yscale("log")
        lo, hi = min(all_vals), max(all_vals)
        if lo > 0:
            ax.set_ylim(lo * 0.35, hi * 5.5)
    elif all_vals:
        lo = min(0.0, min(all_vals))
        hi = max(0.0, max(all_vals))
        if hi <= lo:
            hi = lo + 1.0
        if lo < 0:
            ax.set_ylim(lo * 1.3, hi * 1.22 if hi > 0 else 1.0)
            ax.axhline(0, color="#9CA3AF", linewidth=0.8, zorder=1)
        else:
            ax.set_ylim(0, hi * 1.22)
    if xs:
        numeric = [float(x) for x in xs]
        if len(numeric) == 1:
            rng = max(abs(numeric[0]), 1.0) * 0.3
            ax.set_xlim(numeric[0] - rng, numeric[0] + rng)
        else:
            span = max(numeric) - min(numeric)
            ax.set_xlim(min(numeric) - span * 0.1, max(numeric) + span * 0.1)
        ax.set_xticks(numeric)
        ax.set_xticklabels([str(x) for x in xs])
    ax.set_xlabel(xlabel)
    if ylabel:
        ax.set_ylabel(ylabel)
    if title:
        ax.set_title(title, loc="left")
    if legend and len(series) > 1:
        ax.legend(fontsize=8.4, loc="best", frameon=True, facecolor="white", edgecolor="#E5E7EB", framealpha=0.92)


def draw_spread(
    ax,
    categories: list[str],
    data: list[list[list[float]]],
    targets: list[str],
    unit: str,
    display: str = "number",
    *,
    log: bool = True,
    title: str = "",
    ylabel: str = "",
    annotate: bool = True,
) -> None:
    """Per-repeat dot plot with median line: data[category][target_index] = values."""
    ncat = len(categories)
    nt = len(targets)
    width = 0.7 / max(nt, 1)
    x = np.arange(ncat, dtype=float)
    vals: list[float] = []
    for ti, t in enumerate(targets):
        offs = x - 0.35 + width * (ti + 0.5)
        for ci in range(ncat):
            arr = [float(v) for v in data[ci][ti] if v is not None and np.isfinite(v) and (not log or v > 0)]
            if not arr:
                continue
            vals.extend(arr)
            med = float(np.median(arr))
            jit = np.linspace(-width * 0.16, width * 0.16, len(arr)) if len(arr) > 1 else [0.0]
            ax.scatter([offs[ci] + j for j in jit], arr, s=26, color=_color(t), edgecolor="white", linewidth=0.6, zorder=4)
            ax.hlines(med, offs[ci] - width * 0.3, offs[ci] + width * 0.3, color=TARGET_DARK.get(t, "#111827"), linewidth=1.8, zorder=5)
            if annotate:
                ax.annotate(
                    fmt_num_only(med, unit, display),
                    (offs[ci], max(arr)),
                    xytext=(0, 5),
                    textcoords="offset points",
                    ha="center",
                    va="bottom",
                    fontsize=7.4,
                    color="#1F2937",
                    zorder=6,
                )
    if log:
        ax.set_yscale("log")
        if vals:
            lo, hi = min(vals), max(vals)
            if lo > 0:
                ax.set_ylim(lo * 0.35, hi * 5.0)
    elif vals:
        hi = max(vals)
        lo = min(0.0, min(vals))
        ax.set_ylim(lo * 1.3 if lo < 0 else 0, hi * 1.25 if hi > 0 else 1.0)
    ax.set_xticks(x)
    ax.set_xticklabels(categories, rotation=15, ha="right")
    ax.set_xlim(-0.55, ncat - 0.45)
    if title:
        ax.set_title(title, loc="left")
    if ylabel:
        ax.set_ylabel(ylabel)
    handles = [Patch(facecolor=_color(t), label=_short(t)) for t in targets]
    ax.legend(handles=handles, fontsize=8.4, loc="upper right", frameon=True, facecolor="white", edgecolor="#E5E7EB", framealpha=0.92)


def _has_scenario(runs_df: pd.DataFrame, scenario: str) -> bool:
    return not runs_df.empty and bool((runs_df["scenario"] == scenario).any())


# --------------------------------------------------------------------------- #
# Figure 1: scorecard
# --------------------------------------------------------------------------- #


def fig_scorecard(summary: dict, runs_df: pd.DataFrame, targets: list[str], out_dir: Path) -> Path | None:
    comp = summary.get("comparison") or {}
    if not comp.get("available"):
        return None
    dims = comp.get("dimensions", [])
    score = comp.get("scorecard", {})
    fig = plt.figure(figsize=(13.6, 5.9))
    gs = fig.add_gridspec(1, 2, width_ratios=[1.55, 1.0], wspace=0.28)
    ax = fig.add_subplot(gs[0, 0])
    names = ["\n".join(textwrap.wrap(d["title"], width=34)) for d in dims]
    y = np.arange(len(dims))[::-1].astype(float)
    left = np.zeros(len(dims))
    for key, color, label in (
        (OURS, TARGET_COLORS[OURS], "HybridMC-RS wins"),
        (THEIRS, TARGET_COLORS[THEIRS], "Purpur wins"),
        ("tie", TIE_COLOR, "Ties"),
    ):
        vals = np.array(
            [d["wins"][key] if key != "tie" else d["ties"] for d in dims], dtype=float
        )
        ax.barh(y, vals, left=left, color=color, height=0.62, label=label, zorder=3)
        for yi, l, v in zip(y, left, vals):
            if v > 0:
                ax.text(l + v / 2, yi, f"{int(v)}", ha="center", va="center", color="white", fontsize=9.5, fontweight="bold")
        left += vals
    for yi, d in zip(y, dims):
        total = max(d["wins"][OURS] + d["wins"][THEIRS] + d["ties"], 1)
        winner = "HybridMC-RS" if d["winner"] == OURS else ("Purpur" if d["winner"] == THEIRS else ("tie" if d["winner"] == "tie" else "n/a"))
        wcolor = TARGET_COLORS[OURS] if d["winner"] == OURS else (TARGET_COLORS[THEIRS] if d["winner"] == THEIRS else "#6B7280")
        ax.text(total + 0.25, yi, winner, va="center", ha="left", fontsize=9.5, fontweight="bold", color=wcolor)
    ax.set_yticks(y)
    ax.set_yticklabels(names, fontsize=9.2)
    ax.set_ylim(-0.6, len(dims) - 0.4)
    ax.set_xlim(0, max(left) + 3.4 if len(left) else 10)
    ax.set_xlabel("Metrics won / tied within dimension")
    ax.set_title("Metrics by dimension", loc="left")
    ax.grid(axis="y", visible=False)
    ax.grid(axis="x", visible=True)
    ax.legend(loc="upper right", fontsize=8.2, frameon=True, facecolor="white", edgecolor="#E5E7EB", framealpha=0.95)

    ax2 = fig.add_subplot(gs[0, 1])
    vals = [
        score.get(OURS, {}).get("metrics_won", 0),
        score.get(THEIRS, {}).get("metrics_won", 0),
        score.get("metrics_tied", 0),
    ]
    labels = ["HybridMC-RS", "Purpur", "Tie"]
    colors = [TARGET_COLORS[OURS], TARGET_COLORS[THEIRS], TIE_COLOR]
    if sum(vals) > 0:
        wedges, _ = ax2.pie(
            vals,
            colors=colors,
            startangle=90,
            counterclock=False,
            wedgeprops=dict(width=0.36, edgecolor="white", linewidth=2.2),
        )
    else:
        wedges = []
    ax2.text(0, 0.1, f"{sum(vals)}", ha="center", va="center", fontsize=24, fontweight="bold", color="#111827")
    ax2.text(0, -0.18, "metrics compared", ha="center", va="center", fontsize=8.6, color="#4B5563")
    ax2.legend(
        wedges,
        [f"{l}: {v}" for l, v in zip(labels, vals)],
        loc="lower center",
        bbox_to_anchor=(0.5, -0.2),
        ncol=3,
        fontsize=8.4,
        frameon=False,
    )
    ax2.set_title("Metric wins overall", loc="left")
    ax2.set_axis_off()

    dims_won_ours = score.get(OURS, {}).get("dimensions_won", 0)
    dims_won_theirs = score.get(THEIRS, {}).get("dimensions_won", 0)
    dims_tied = score.get("dimensions_tied", 0)
    ok_runs = int(runs_df["ok"].sum()) if not runs_df.empty else 0
    total_runs = int(len(runs_df))
    fig.suptitle("HybridMC-RS vs Purpur 1.21.4 — Performance scorecard", x=0.02, ha="left", y=1.01, fontsize=15.5, fontweight="bold")
    fig.text(
        0.02,
        0.955,
        f"{total_runs} runs ({ok_runs} ok) · Dimensions won: HybridMC-RS {dims_won_ours} / Purpur {dims_won_theirs} / tie {dims_tied} · "
        f"Metrics won: HybridMC-RS {vals[0]} / Purpur {vals[1]} / tie {vals[2]}",
        fontsize=9.8,
        color="#4B5563",
    )
    fig.text(
        0.02,
        0.012,
        "Scoring: tie tolerance ±2% (0% for error counts); no weighting; winner of a dimension = more metric wins. "
        "Scorecard covers only the shared surface (status ping, offline login->play, held sessions, churn) — gameplay is NOT comparable.",
        fontsize=8.2,
        color="#6B7280",
    )
    fig.subplots_adjust(left=0.2, right=0.985, top=0.84, bottom=0.14)
    return save_fig(fig, out_dir, "fig01_overview_scorecard.png")


# --------------------------------------------------------------------------- #
# Figure 2: startup & shutdown
# --------------------------------------------------------------------------- #


def fig_startup(runs_df: pd.DataFrame, targets: list[str], out_dir: Path) -> Path | None:
    if runs_df.empty or runs_df["startup_ready_secs"].notna().sum() == 0:
        return None
    fig, axes = plt.subplots(1, 3, figsize=(14.0, 4.6))
    cw = startup_cold_warm(runs_df, targets)
    matrix = [
        [cw[t]["cold"] for t in targets],
        [cw[t]["warm"] for t in targets],
    ]
    series = [
        {"name": _short(t), "color": _color(t), "stats": [matrix[0][i], matrix[1][i]]}
        for i, t in enumerate(targets)
    ]
    draw_bars(
        axes[0],
        ["Cold start", "Warm start"],
        series,
        "s",
        title="Startup -> ready",
        ylabel="seconds (log scale)",
        log=True,
        show_points=False,
        legend_loc="upper right",
    )
    st = stats_for_scenario(runs_df, "idle", "shutdown_secs", targets)
    series2 = [
        {"name": _short(t), "color": _color(t), "stats": [st.get(t)]}
        for t in targets
    ]
    draw_bars(
        axes[1],
        ["SIGTERM -> exit"],
        series2,
        "s",
        title="Graceful shutdown (idle)",
        ylabel="seconds (log scale)",
        log=True,
        legend=False,
    )
    ax = axes[2]
    vals_all: list[float] = []
    for ti, t in enumerate(targets):
        sub = runs_df[(runs_df["target"] == t) & runs_df["startup_ready_secs"].notna()]
        vals = sub["startup_ready_secs"].astype(float).tolist()
        if not vals:
            continue
        vals_all.extend(vals)
        xs = [ti + j for j in (np.linspace(-0.13, 0.13, len(vals)) if len(vals) > 1 else [0.0])]
        ax.scatter(xs, vals, s=30, color=_color(t), edgecolor="white", linewidth=0.7, zorder=4, alpha=0.95)
        med = float(np.median(vals))
        ax.hlines(med, ti - 0.25, ti + 0.25, color=TARGET_DARK.get(t, "#111827"), linewidth=2.0, zorder=5)
        ax.annotate(
            f"median {fmt_num_only(med, 's')} s",
            (ti + 0.27, med),
            va="center",
            ha="left",
            fontsize=8.2,
            color="#1F2937",
        )
    if vals_all:
        ax.set_yscale("log")
        ax.set_ylim(min(vals_all) * 0.35, max(vals_all) * 4.0)
    ax.set_xticks(range(len(targets)))
    ax.set_xticklabels([_short(t) for t in targets])
    ax.set_xlim(-0.55, len(targets) - 0.25)
    ax.set_ylabel("ready_secs (log scale)")
    ax.set_title("Every launch (per-run spread)", loc="left")
    fig.suptitle("Startup and shutdown — HybridMC-RS boots in ~0.1 s, Purpur needs seconds", x=0.02, ha="left", y=1.02, fontsize=14.5, fontweight="bold")
    fig.text(0.02, 0.955, "Cold = first launch of a target in the run (Purpur creates its world dir); warm = all later launches. Markers show individual runs; bars/lines show median.", fontsize=8.8, color="#4B5563")
    fig.tight_layout(rect=[0, 0, 1, 0.9])
    return save_fig(fig, out_dir, "fig02_startup_shutdown.png")


# --------------------------------------------------------------------------- #
# Figure 3: idle footprint
# --------------------------------------------------------------------------- #


def fig_idle(runs_df: pd.DataFrame, targets: list[str], out_dir: Path) -> Path | None:
    if not _has_scenario(runs_df, "idle"):
        return None
    fig, axes = plt.subplots(2, 2, figsize=(11.8, 8.2))

    def series_for(defs):
        cats, mat = stats_matrix_for(runs_df, defs, targets)
        ser = [
            {"name": _short(t), "color": _color(t), "stats": [mat[ci][ti] for ci in range(len(defs))]}
            for ti, t in enumerate(targets)
        ]
        return cats, ser

    cats, ser = series_for(
        [
            ("RSS avg", "idle", "ext_rss_avg_mb"),
            ("RSS peak", "idle", "ext_rss_peak_mb"),
        ]
    )
    draw_bars(axes[0, 0], cats, ser, "MB", title="Idle RSS (average / peak)", ylabel="MB", legend_loc="upper left")
    cats, ser = series_for([("CPU", "idle", "ext_cpu_fraction")])
    draw_bars(axes[0, 1], cats, ser, "cores", title="Idle CPU (fraction of one core)", ylabel="cores", legend=False)
    cats, ser = series_for(
        [
            ("MSPT avg", "idle", "int_mspt_avg"),
            ("MSPT max", "idle", "int_mspt_max"),
        ]
    )
    draw_bars(axes[1, 0], cats, ser, "ms", title="Idle MSPT (internal telemetry, log)", ylabel="ms (log scale)", log=True, legend=False)
    cats, ser = series_for([("TPS", "idle", "int_tps")])
    draw_bars(axes[1, 1], cats, ser, "hz", title="Idle TPS (internal telemetry)", ylabel="ticks / s", legend=False)
    fig.suptitle("Idle footprint (no clients, after warm-up)", x=0.02, ha="left", y=1.01, fontsize=14.5, fontweight="bold")
    fig.text(0.02, 0.962, "External sampler: RSS/CPU every 0.2 s. Internal tick stats: HybridMC-RS analysis/latest.json vs Purpur RCON (/mspt, /tps).", fontsize=8.8, color="#4B5563")
    fig.tight_layout(rect=[0, 0, 1, 0.93])
    return save_fig(fig, out_dir, "fig03_idle_footprint.png")


# --------------------------------------------------------------------------- #
# Figure 4: status latency (1 client)
# --------------------------------------------------------------------------- #


def fig_status_latency(runs_df: pd.DataFrame, targets: list[str], out_dir: Path) -> Path | None:
    if not _has_scenario(runs_df, "status_latency"):
        return None
    defs = [
        ("TCP connect P50", "status_latency", "load_connect_ms_p50"),
        ("Status P50", "status_latency", "load_status_ms_p50"),
        ("Status P99", "status_latency", "load_status_ms_p99"),
        ("Ping P50", "status_latency", "load_ping_ms_p50"),
        ("Ping P99", "status_latency", "load_ping_ms_p99"),
        ("Full cycle P50", "status_latency", "load_cycle_ms_p50"),
        ("Full cycle P99", "status_latency", "load_cycle_ms_p99"),
    ]
    cats, mat = stats_matrix_for(runs_df, defs, targets)
    series = [
        {"name": _short(t), "color": _color(t), "stats": [mat[ci][ti] for ci in range(len(defs))]}
        for ti, t in enumerate(targets)
    ]
    fig, axes = plt.subplots(1, 2, figsize=(13.6, 5.3), gridspec_kw={"width_ratios": [1.35, 1.0]})
    draw_bars(
        axes[0],
        cats,
        series,
        "ms",
        title="Latency by phase (median across repeats, log scale)",
        ylabel="milliseconds (log scale)",
        log=True,
        label_fontsize=7.3,
        legend_loc="upper left",
    )
    spread_defs = [
        ("Status P50", "load_status_ms_p50"),
        ("Status P99", "load_status_ms_p99"),
        ("Ping P50", "load_ping_ms_p50"),
        ("Ping P99", "load_ping_ms_p99"),
        ("Cycle P50", "load_cycle_ms_p50"),
        ("Cycle P99", "load_cycle_ms_p99"),
    ]
    spread_cats = [d[0] for d in spread_defs]
    data = []
    for _, col in spread_defs:
        row = []
        for t in targets:
            row.append(run_values(runs_df, "status_latency", col, t))
        data.append(row)
    draw_spread(
        axes[1],
        spread_cats,
        data,
        targets,
        "ms",
        title="Per-repeat spread (dots) + median (line)",
        ylabel="milliseconds (log scale)",
        log=True,
    )
    fig.suptitle("Status ping latency — 1 client, sequential connect -> status -> ping -> close", x=0.02, ha="left", y=1.01, fontsize=14.5, fontweight="bold")
    fig.text(0.02, 0.955, "Same Python protocol-769 client against both targets over loopback. Log y-axis: differences span 2–3 orders of magnitude.", fontsize=8.8, color="#4B5563")
    fig.tight_layout(rect=[0, 0, 1, 0.91])
    return save_fig(fig, out_dir, "fig04_status_latency.png")


# --------------------------------------------------------------------------- #
# Figure 5: status throughput
# --------------------------------------------------------------------------- #


def fig_status_throughput(runs_df: pd.DataFrame, targets: list[str], out_dir: Path) -> Path | None:
    if not _has_scenario(runs_df, "status_throughput"):
        return None
    fig, axes = plt.subplots(2, 2, figsize=(12.2, 8.4))
    work = runs_df[(runs_df["scenario"] == "status_throughput") & runs_df["ok"]]

    # (a) ops/s
    st = stats_for_scenario(runs_df, "status_throughput", "load_ops_per_sec", targets)
    series = [{"name": _short(t), "color": _color(t), "stats": [st.get(t)]} for t in targets]
    draw_bars(axes[0, 0], ["Full status cycles / s"], series, "ops/s", title="Throughput", ylabel="ops / s", legend=False)
    err_parts = []
    for t in targets:
        sub = work[work["target"] == t]
        if not sub.empty and "load_error_count" in sub.columns:
            err_parts.append(f"{_short(t)}: {int(sub['load_error_count'].fillna(0).sum())} errors")
    if err_parts:
        axes[0, 0].text(0.02, 0.96, " · ".join(err_parts), transform=axes[0, 0].transAxes, fontsize=8.2, color="#6B7280", va="top")

    # (b) latency under load
    defs = [
        ("Status P99", "status_throughput", "load_status_ms_p99"),
        ("Full cycle P99", "status_throughput", "load_cycle_ms_p99"),
    ]
    cats, mat = stats_matrix_for(runs_df, defs, targets)
    series = [
        {"name": _short(t), "color": _color(t), "stats": [mat[ci][ti] for ci in range(len(defs))]}
        for ti, t in enumerate(targets)
    ]
    draw_bars(axes[0, 1], cats, series, "ms", title="Latency P99 under load (log)", ylabel="ms (log scale)", log=True, legend_loc="upper left")

    # (c) CPU per 1k cycles
    st = stats_for_scenario(runs_df, "status_throughput", "cpu_ms_per_1k_ops", targets)
    series = [{"name": _short(t), "color": _color(t), "stats": [st.get(t)]} for t in targets]
    draw_bars(axes[1, 0], ["Server CPU per 1,000 cycles"], series, "ms CPU", title="CPU efficiency", ylabel="ms CPU / 1k cycles", legend=False)

    # (d) server vs generator CPU
    defs = [
        ("Server process", "status_throughput", "ext_cpu_fraction"),
        ("Load generator", "status_throughput", "load_client_cpu_fraction"),
    ]
    cats, mat = stats_matrix_for(runs_df, defs, targets)
    series = [
        {"name": _short(t), "color": _color(t), "stats": [mat[ci][ti] for ci in range(len(defs))]}
        for ti, t in enumerate(targets)
    ]
    draw_bars(axes[1, 1], cats, series, "cores", title="Where the CPU went (fraction of one core)", ylabel="cores", legend_loc="upper left")

    fig.suptitle("Status throughput — 16 concurrent workers hammering connect -> status -> ping -> close", x=0.02, ha="left", y=1.005, fontsize=14.5, fontweight="bold")
    fig.text(0.02, 0.962, "Load generator is the same Python client for both targets and shares the host CPU — check panel 4 and client_cpu_fraction before reading absolute ceilings.", fontsize=8.8, color="#4B5563")
    fig.tight_layout(rect=[0, 0, 1, 0.93])
    return save_fig(fig, out_dir, "fig05_status_throughput.png")


# --------------------------------------------------------------------------- #
# Figure 6: connection churn
# --------------------------------------------------------------------------- #


def fig_connection_churn(runs_df: pd.DataFrame, targets: list[str], out_dir: Path) -> Path | None:
    if not _has_scenario(runs_df, "connection_churn"):
        return None
    fig, axes = plt.subplots(1, 3, figsize=(14.2, 4.9))
    work = runs_df[(runs_df["scenario"] == "connection_churn") & runs_df["ok"]]

    st = stats_for_scenario(runs_df, "connection_churn", "load_ops_per_sec", targets)
    series = [{"name": _short(t), "color": _color(t), "stats": [st.get(t)]} for t in targets]
    draw_bars(axes[0], ["Connect -> status -> close / s"], series, "ops/s", title="Churn throughput", ylabel="ops / s", legend=True, legend_loc="upper left")

    defs = [
        ("TCP connect P50", "connection_churn", "load_connect_ms_p50"),
        ("Status P99", "connection_churn", "load_response_ms_p99"),
        ("Post-churn probe P99", "connection_churn", "load_post_churn_cycle_ms_p99"),
    ]
    cats, mat = stats_matrix_for(runs_df, defs, targets)
    series = [
        {"name": _short(t), "color": _color(t), "stats": [mat[ci][ti] for ci in range(len(defs))]}
        for ti, t in enumerate(targets)
    ]
    draw_bars(axes[1], cats, series, "ms", title="Latency under churn / after (log)", ylabel="ms (log scale)", log=True, rotate=12, legend=False, label_fontsize=7.4)

    st = stats_for_scenario(runs_df, "connection_churn", "churn_error_rate_pct", targets)
    series = [{"name": _short(t), "color": _color(t), "stats": [st.get(t)]} for t in targets]
    draw_bars(axes[2], ["Error rate (churn + probe)"], series, "%", title="Error rate", ylabel="% (0 = clean)", legend=False)
    note_parts = []
    for t in targets:
        sub = work[work["target"] == t]
        if not sub.empty:
            errs = int(sub["load_error_count"].fillna(0).sum())
            res = int(sub["load_client_resource_errors"].fillna(0).sum()) if "load_client_resource_errors" in sub.columns else 0
            probes = int(sub["load_post_churn_cycles"].fillna(0).sum())
            note_parts.append(f"{_short(t)}: {errs} errors (client res {res}), probes {probes}/{10 * len(sub)}")
    if note_parts:
        axes[2].text(0.02, 0.96, "\n".join(note_parts), transform=axes[2].transAxes, fontsize=7.8, color="#6B7280", va="top")
        axes[2].set_ylim(0, max(1.0, axes[2].get_ylim()[1] * 2.2))
    fig.suptitle("Connection churn — rapid open/status/close cycles then recovery probe", x=0.02, ha="left", y=1.025, fontsize=14.5, fontweight="bold")
    fig.text(0.02, 0.95, "Connections are closed with RST (SO_LINGER=0) so the generator does not exhaust ephemeral ports; client-side resource errors are tracked separately.", fontsize=8.8, color="#4B5563")
    fig.tight_layout(rect=[0, 0, 1, 0.9])
    return save_fig(fig, out_dir, "fig06_connection_churn.png")
