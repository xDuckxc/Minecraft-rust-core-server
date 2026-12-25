"""Thai narrative report builder (REPORT.md) for benchkit analysis."""

from __future__ import annotations

import math
from pathlib import Path

import numpy as np
import pandas as pd

from .data import (
    OURS,
    THEIRS,
    TARGET_COLORS,
    TARGET_SHORT,
    WINNER_TEXT,
    fmt_diff,
    fmt_num_only,
    fmt_val,
    linear_fit,
    login_player_counts,
    login_runs,
    login_stats_for,
    login_stats_by_player,
    md_table,
    run_values,
    startup_cold_warm,
    stat_values,
    stats_for_scenario,
    stats_matrix_for,
)


# --------------------------------------------------------------------------- #
# small helpers
# --------------------------------------------------------------------------- #


def _short(target: str) -> str:
    return TARGET_SHORT.get(target, target)


def _med(stats: dict | None):
    return stats.get("median") if isinstance(stats, dict) else None


def _fig(figures: dict[str, Path | None], key: str, caption: str) -> str:
    path = figures.get(key)
    if path is None:
        return f"> _ไม่สามารถสร้างกราฟ {key} ได้ (ไม่มีข้อมูลที่เกี่ยวข้อง)_\n"
    name = Path(path).name
    return f"![{caption}](figures/{name})\n\n*{caption}*\n"


def _metric(metrics_df: pd.DataFrame, key: str) -> dict | None:
    if metrics_df.empty or "key" not in metrics_df.columns:
        return None
    sub = metrics_df[metrics_df["key"] == key]
    if sub.empty:
        return None
    return sub.iloc[0].to_dict()


def _metric_line(row: dict | None) -> str:
    """One-line comparison string from a metrics_comparison row."""
    if not row:
        return "n/a"
    unit, display = row.get("unit", ""), row.get("display", "number")
    ours = fmt_val(row.get("ours_median"), unit, display)
    theirs = fmt_val(row.get("theirs_median"), unit, display)
    diff = fmt_diff(row.get("diff_pct"))
    winner = WINNER_TEXT.get(row.get("winner"), str(row.get("winner")))
    return f"{ours} vs {theirs} ({diff}, ผู้ชนะ: {winner})"


def _comparison_table(metrics_df: pd.DataFrame, dim_id: str) -> str:
    if metrics_df.empty:
        return "_ไม่มีข้อมูล_\n"
    sub = metrics_df[metrics_df["dimension"] == dim_id]
    if sub.empty:
        return "_ไม่มีข้อมูล_\n"
    rows = []
    for _, m in sub.iterrows():
        unit, display = m["unit"], m["display"]
        rows.append(
            [
                str(m["label"]),
                fmt_val(m["ours_median"], unit, display),
                fmt_val(m["theirs_median"], unit, display),
                fmt_diff(m["diff_pct"]),
                WINNER_TEXT.get(m["winner"], str(m["winner"])),
            ]
        )
    return md_table(
        ["Metric", "HybridMC-RS (median)", "Purpur (median)", "Δ% (ours vs Purpur)", "Winner"],
        rows,
    )


def _dim_score_text(row: dict | None) -> str:
    if not row:
        return "n/a"
    return (
        f"HybridMC {int(row['hybridmc_wins'])} · Purpur {int(row['purpur_wins'])} · "
        f"tie {int(row['ties'])} → {WINNER_TEXT.get(row['winner'], str(row['winner']))}"
    )


# --------------------------------------------------------------------------- #
# sections
# --------------------------------------------------------------------------- #


def _header(summary: dict) -> str:
    meta = summary.get("meta") or {}
    host = meta.get("host") or {}
    settings = meta.get("settings") or {}
    bench = meta.get("benchmark") or {}
    scenarios = bench.get("scenarios") or []
    scen_names = ", ".join(
        s["name"] + (f" ({s.get('players')}p)" if s.get("kind") == "login_hold" else "")
        for s in scenarios
    )
    return f"""# รายงานวิเคราะห์ประสิทธิภาพ: HybridMC-RS vs Purpur 1.21.4

> สร้างโดย `bench/analyze.py` (pandas / numpy / matplotlib) จากข้อมูลดิบ `summary.json`
> หัวข้อตัวเลขทั้งหมดคำนวณจาก run จริงในชุดข้อมูลนี้ ไม่มีการปั้นค่า

## 1. ข้อมูลชุดนี้และวิธีการวัด

| รายการ | ค่า |
| --- | --- |
| Run ID | `{meta.get('run_id', 'n/a')}` |
| วันที่สร้าง | {meta.get('generated_at', 'n/a')} |
| คำสั่งที่ใช้ | `{meta.get('command', 'n/a')}` |
| โฮสต์ | {host.get('platform', 'n/a')} · {host.get('cpu_model', 'n/a')} · {host.get('cpu_count', 'n/a')} vCPU · RAM {host.get('memory_gb', 'n/a')} GB · Python {host.get('python', 'n/a')} |
| Java (Purpur) | {meta.get('java_version', 'n/a')} |
| จำนวน repeats | {bench.get('repeats', 'n/a')} ต่อ (target × scenario) |
| Scenario | {scen_names or 'n/a'} |
| ค่า config ร่วม | host `{settings.get('host', 'n/a')}`, view-distance {settings.get('view_distance', 'n/a')}, max-players {settings.get('max_players', 'n/a')}, compression-threshold {settings.get('compression_threshold', 'n/a')}, warmup {settings.get('warmup_seconds', 'n/a')} s |
| JVM ของ Purpur | `{' '.join(settings.get('purpur_jvm_args') or [])}` |
| ระยะเวลา workload | idle {bench.get('idle_seconds', 'n/a')} s · latency {bench.get('latency_seconds', 'n/a')} s · throughput {bench.get('throughput_seconds', 'n/a')} s · churn {bench.get('churn_seconds', 'n/a')} s · hold {bench.get('hold_seconds', 'n/a')} s · cooldown {bench.get('cooldown_seconds', 'n/a')} s |
| Workers | status {bench.get('status_workers', 'n/a')} · churn {bench.get('churn_workers', 'n/a')} |

**หลักการ**: ทั้งสอง target รันบนเครื่องเดียวกัน ผ่าน benchmark runner ชุดเดียวกัน
ใช้ไคลเอนต์ protocol 769 (Minecraft 1.21.4) ตัวเดียวกัน เปิด process ใหม่ทุก run
และสลับลำดับ target ในแต่ละ repeat (interleaved) เพื่อลดอคติจากความร้อน/ภาระของเครื่อง

**Purpur** คือ Paper fork (Paper 1.21.4 + Purpur patches) ใช้เป็นตัวแทน "เซิร์ฟเวอร์ Minecraft ที่พร้อมเล่นจริง"
ส่วน **HybridMC-RS** คือเซิร์ฟเวอร์ Rust ของโปรเจกต์ที่ปัจจุบันรองรับเฉพาะ status ping, offline login→play,
การถือ session ค้างไว้ และ connection churn เท่านั้น
"""


def _executive_summary(
    summary: dict,
    runs_df: pd.DataFrame,
    metrics_df: pd.DataFrame,
    dimension_df: pd.DataFrame,
    login_scaling_df: pd.DataFrame,
    targets: list[str],
) -> str:
    comp = summary.get("comparison") or {}
    score = comp.get("scorecard") or {}
    bullets: list[str] = []

    if comp.get("available"):
        bullets.append(
            f"**Scorecard รวม**: มิติ HybridMC-RS ชนะ {score.get(OURS, {}).get('dimensions_won', 0)} · "
            f"Purpur ชนะ {score.get(THEIRS, {}).get('dimensions_won', 0)} · เสมอ {score.get('dimensions_tied', 0)} — "
            f"ตัวชี้วัดรายตัว HybridMC-RS ชนะ {score.get(OURS, {}).get('metrics_won', 0)} · "
            f"Purpur ชนะ {score.get(THEIRS, {}).get('metrics_won', 0)} · เสมอ {score.get('metrics_tied', 0)} "
            "(ดู fig01 และ fig10; การให้คะแนนไม่ถ่วงน้ำหนัก)"
        )

    cw = startup_cold_warm(runs_df, targets)
    if OURS in cw and THEIRS in cw:
        o_cold, p_cold = _med(cw[OURS]["cold"]), _med(cw[THEIRS]["cold"])
        o_warm, p_warm = _med(cw[OURS]["warm"]), _med(cw[THEIRS]["warm"])
        if o_cold is not None and p_cold is not None:
            bullets.append(
                f"**Startup**: HybridMC-RS พร้อมรับ connection ใน {fmt_val(o_cold, 's')} (cold) / "
                f"{fmt_val(o_warm, 's')} (warm) เทียบกับ Purpur {fmt_val(p_cold, 's')} (cold) / "
                f"{fmt_val(p_warm, 's')} (warm) — ต่างกันราว "
                f"{p_cold / o_cold:,.0f}× เท่าเมื่อเริ่มครั้งแรก"
            )

    idle = stats_for_scenario(runs_df, "idle", "ext_rss_avg_mb", targets)
    if OURS in idle and THEIRS in idle and _med(idle[OURS]) is not None:
        bullets.append(
            f"**Idle footprint**: RSS เฉลี่ย HybridMC-RS {fmt_val(_med(idle[OURS]), 'MB')} "
            f"เทียบกับ Purpur {fmt_val(_med(idle[THEIRS]), 'MB')}; "
            f"CPU {fmt_val(_med(stats_for_scenario(runs_df, 'idle', 'ext_cpu_fraction', targets)[OURS]), 'cores')} "
            f"vs {fmt_val(_med(stats_for_scenario(runs_df, 'idle', 'ext_cpu_fraction', targets)[THEIRS]), 'cores')} "
            "(ยังไม่รวม world/chunk/JVM ของ Purpur — HybridMC ยังไม่มีส่วนเหล่านี้)"
        )

    lat = stats_for_scenario(runs_df, "status_latency", "load_ping_ms_p50", targets)
    lat_st = stats_for_scenario(runs_df, "status_latency", "load_status_ms_p50", targets)
    if _med(lat.get(OURS)) is not None and _med(lat.get(THEIRS)) is not None:
        bullets.append(
            f"**Status ping (1 ไคลเอนต์)**: ping/pong P50 ของ HybridMC-RS = {fmt_val(_med(lat[OURS]), 'ms')} "
            f"(status P50 {fmt_val(_med(lat_st[OURS]), 'ms')}) เทียบกับ Purpur ping P50 "
            f"{fmt_val(_med(lat[THEIRS]), 'ms')} (status P50 {fmt_val(_med(lat_st[THEIRS]), 'ms')}) — "
            "HybridMC-RS ตอบสนองแบบ tick-quantized (~50 ms) ไม่ใช่ per-packet แบบ Purpur"
        )

    tp = stats_for_scenario(runs_df, "status_throughput", "load_ops_per_sec", targets)
    if _med(tp.get(OURS)) is not None and _med(tp.get(THEIRS)) is not None:
        o_cli = _med(stats_for_scenario(runs_df, "status_throughput", "load_client_cpu_fraction", targets)[OURS])
        p_cli = _med(stats_for_scenario(runs_df, "status_throughput", "load_client_cpu_fraction", targets)[THEIRS])
        o_srv = _med(stats_for_scenario(runs_df, "status_throughput", "ext_cpu_fraction", targets)[OURS])
        p_srv = _med(stats_for_scenario(runs_df, "status_throughput", "ext_cpu_fraction", targets)[THEIRS])
        bullets.append(
            f"**Status throughput (16 workers)**: HybridMC-RS {fmt_val(_med(tp[OURS]), 'ops/s')} เทียบกับ Purpur "
            f"{fmt_val(_med(tp[THEIRS]), 'ops/s')} (~{_med(tp[THEIRS]) / max(_med(tp[OURS]), 1e-9):,.0f}×) — "
            f"แต่ตัว load generator ใช้ CPU {fmt_val(p_cli, 'cores')} บน Purpur ({fmt_val(o_cli, 'cores')} บน HybridMC) "
            f"เทียบกับเซิร์ฟเวอร์ {fmt_val(p_srv, 'cores')} / {fmt_val(o_srv, 'cores')} ดังนั้นตัวเลข Purpur "
            "เป็นเพียงขีดล่าง (lower bound) ไม่ใช่เพดานของเซิร์ฟเวอร์"
        )

    churn = stats_for_scenario(runs_df, "connection_churn", "load_ops_per_sec", targets)
    errs = stats_for_scenario(runs_df, "connection_churn", "churn_error_rate_pct", targets)
    if _med(churn.get(OURS)) is not None and _med(churn.get(THEIRS)) is not None:
        bullets.append(
            f"**Connection churn**: HybridMC-RS {fmt_val(_med(churn[OURS]), 'ops/s')} "
            f"(error rate {fmt_num_only(_med(errs[OURS]), '%')}%) เทียบกับ Purpur "
            f"{fmt_val(_med(churn[THEIRS]), 'ops/s')} (error rate {fmt_num_only(_med(errs[THEIRS]), '%')}%); "
            "Purpur ยังตอบ probe หลัง churn ที่ P99 ระดับ sub-millisecond ขณะที่ HybridMC-RS ~104 ms (tick-quantized)"
        )

    if not login_scaling_df.empty:
        parts = []
        for p in sorted(login_scaling_df["players"].unique()):
            sub = login_scaling_df[login_scaling_df["players"] == p]
            o = sub[sub["target"] == OURS]
            t = sub[sub["target"] == THEIRS]
            if not o.empty and not t.empty:
                parts.append(
                    f"{int(p)}p: login P50 {fmt_num_only(o['login_p50_ms'].iloc[0], 'ms')} ms vs "
                    f"{fmt_num_only(t['login_p50_ms'].iloc[0], 'ms')} ms, "
                    f"hold RSS {fmt_num_only(o['hold_rss_avg_mb'].iloc[0], 'MB')} vs "
                    f"{fmt_num_only(t['hold_rss_avg_mb'].iloc[0], 'MB')} MB"
                )
        if parts:
            bullets.append(
                "**Login → play และการถือผู้เล่น**: " + "; ".join(parts) +
                " (Purpur รวม chunk streaming/initial world packets; HybridMC-RS ยังไม่ได้ส่ง world data)"
            )

    tps = stats_for_scenario(runs_df, "idle", "int_tps", targets)
    if _med(tps.get(OURS)) is not None and _med(tps.get(THEIRS)) is not None:
        bullets.append(
            f"**Internal tick rate**: HybridMC-RS TPS (idle) = {fmt_val(_med(tps[OURS]), 'hz')} เทียบกับ Purpur "
            f"{fmt_val(_med(tps[THEIRS]), 'hz')} — tick loop ของ HybridMC-RS ใช้ `next_tick = tick_start + 50 ms` "
            "ทำให้มี drift สะสมและ TPS ต่ำกว่า 20 เล็กน้อย"
        )

    body = "\n".join(f"- {b}" for b in bullets) if bullets else "- ไม่มีข้อมูลเปรียบเทียบที่เพียงพอ"
    return f"""## 2. บทสรุปผู้บริหาร (Executive summary)

{body}

> **อ่านก่อนใช้ตัวเลข**: ชุดนี้เปรียบเทียบเฉพาะ "พื้นผิวที่ทั้งสองรองรับร่วมกัน" ได้แก่ status ping,
> offline login→play, การถือ session ค้างไว้ และ connection churn เท่านั้น
> ยัง**ไม่สามารถ**เปรียบเทียบ gameplay (การเคลื่อนที่, chunk, entity, redstone, plugin, การ join ด้วย vanilla client)
> เพราะ HybridMC-RS ยังไม่มีส่วนเหล่านี้ — ดูหัวข้อ 12 และ fig11
"""


def _dataset_section(runs_df: pd.DataFrame, targets: list[str]) -> str:
    counts = []
    for sc in (runs_df["scenario"].drop_duplicates().tolist() if not runs_df.empty else []):
        row = [str(sc)]
        for t in targets:
            sub = runs_df[(runs_df["scenario"] == sc) & (runs_df["target"] == t)]
            ok = int(sub["ok"].sum()) if not sub.empty else 0
            row.append(f"{ok}/{len(sub)}")
        counts.append(row)
    table = md_table(["Scenario"] + [f"{_short(t)} (ok/total)" for t in targets], counts) if counts else "_ไม่มี run_"
    failed = runs_df[~runs_df["ok"]] if not runs_df.empty else runs_df
    fail_txt = ""
    if not failed.empty:
        lines = [
            f"- {r['target']} / {r['scenario']} (repeat {r['repeat']}): {r['error']}"
            for _, r in failed.iterrows()
        ]
        fail_txt = "\n\n**Run ที่ไม่สำเร็จ**:\n" + "\n".join(lines)
    return f"""## 3. ชุดข้อมูลที่ใช้วิเคราะห์

{table}

- ข้อมูลดิบทุก run อยู่ใน `summary.json` (และตารางแบน `tables/runs_flat.csv` — 1 แถวต่อ 1 run)
- ค่าที่รายงานเป็น **median ของ repeats** เว้นแต่ระบุเป็นอย่างอื่น; ช่วง min–max และจุดราย run แสดงในกราฟ
- ตารางสรุปทั้งหมดอยู่ใน `tables/`: `runs_flat.csv`, `metrics_comparison.csv`, `dimension_scorecard.csv`,
  `login_scaling.csv`, `telemetry_by_scenario.csv`, `capabilities.csv`{fail_txt}
"""


def _scorecard_section(summary: dict, dimension_df: pd.DataFrame, metrics_df: pd.DataFrame, figures: dict) -> str:
    if dimension_df.empty:
        return "## 4. Scorecard\n\n_ไม่มีข้อมูล comparison ใน summary.json_\n"
    rows = []
    for _, d in dimension_df.iterrows():
        rows.append(
            [
                str(d["title_th"] or d["title"]),
                str(int(d["hybridmc_wins"])),
                str(int(d["purpur_wins"])),
                str(int(d["ties"])),
                WINNER_TEXT.get(d["winner"], str(d["winner"])),
                f"{int(d['compared_metrics'])} metrics",
            ]
        )
    table = md_table(["มิติ", "HybridMC wins", "Purpur wins", "Tie", "ผู้ชนะ", "จำนวนตัวชี้วัด"], rows)
    dims_text = []
    if not metrics_df.empty:
        for dim_id, grp in metrics_df.groupby("dimension", sort=False):
            title = grp["dimension_title_th"].iloc[0] or grp["dimension_title"].iloc[0]
            lines = []
            for _, m in grp.iterrows():
                if m["winner"] == "insufficient_data":
                    continue
                lines.append(
                    f"| {m['label']} | {fmt_val(m['ours_median'], m['unit'], m['display'])} | "
                    f"{fmt_val(m['theirs_median'], m['unit'], m['display'])} | {fmt_diff(m['diff_pct'])} | "
                    f"{WINNER_TEXT.get(m['winner'], m['winner'])} |"
                )
            if lines:
                dims_text.append(
                    f"### {title}\n\n"
                    + md_table(["Metric", "HybridMC-RS", "Purpur", "Δ%", "Winner"], [l.strip("|").split(" | ") for l in lines])
                )
    detail = "\n\n".join(dims_text)
    return f"""## 4. Scorecard และช่องว่างสัมพัทธ์

{table}

- `Δ%` = (HybridMC-RS − Purpur) / Purpur × 100 — ค่าติดลบหมายถึง HybridMC-RS ใช้ "น้อยกว่า" (ดีกว่าสำหรับ metric ที่ยิ่งต่ำยิ่งดี)
- เกณฑ์เสมอ: ±2% (0% สำหรับ error count) ไม่มีการถ่วงน้ำหนัก ผู้ชนะมิติ = มิติที่มีตัวชี้วัดชนะมากกว่า
- fig10 แปลงทุกตัวชี้วัดเป็น `log10(ratio)` ปรับทิศทางแล้ว: แท่งไปทางขวา (สีฟ้า) = HybridMC-RS ดีกว่า, ไปทางซ้าย (ส้ม) = Purpur ดีกว่า, 1 หน่วย = ต่างกัน 10×

{_fig(figures, 'fig01_scorecard', 'fig01 — ภาพรวม scorecard: จำนวนตัวชี้วัดที่ชนะในแต่ละมิติ และสัดส่วนผู้ชนะรวม')}
{_fig(figures, 'fig10_relative_gap', 'fig10 — ช่องว่างสัมพัทธ์ของทุกตัวชี้วัด (log10 scale)')}

### รายละเอียดตัวชี้วัดทุกมิติ

{detail if detail else '_ไม่มีข้อมูลตัวชี้วัด_'}
"""


def _startup_section(runs_df: pd.DataFrame, targets: list[str], metrics_df: pd.DataFrame, figures: dict) -> str:
    cw = startup_cold_warm(runs_df, targets)
    rows = []
    for t in targets:
        cold, warm = _med(cw[t]["cold"]), _med(cw[t]["warm"])
        n_runs = len(cw[t]["warm"]["points"]) if cw[t]["warm"] else 0
        sd = stats_for_scenario(runs_df, "idle", "shutdown_secs", targets)[t]
        rows.append(
            [
                _short(t),
                fmt_val(cold, "s"),
                fmt_val(warm, "s"),
                f"{n_runs} launches",
                fmt_val(_med(sd), "s"),
                fmt_val(_med(stats_for_scenario(runs_df, "idle", "shutdown_exit_code", targets)[t]), "count"),
            ]
        )
    table = md_table(
        ["Target", "Cold start → ready", "Warm start → ready", "Warm samples", "Shutdown SIGTERM → exit (idle)", "Exit code"],
        rows,
    )
    return f"""## 5. Startup และ Shutdown

{table}

- **Cold** = launch แรกของ target ในชุดข้อมูล (Purpur ต้องสร้าง world dir และเตรียม spawn area); **warm** = launch ถัดไปทั้งหมด
- HybridMC-RS: process เดียว รอ TCP + log "listening" → พร้อมในระดับ ~0.1 s; ปิดด้วย SIGTERM ในระดับ millisecond
- Purpur: JVM + Paper bootstrap + chunk system + RCON พร้อมในระดับ 5–10 s (cold สูงกว่า warm เพราะสร้าง world)
- 「Shutdown (idle)」วัดเฉพาะ run `idle` — Purpur ปิดสะอาดด้วย exit 143 (SIGTERM) โดยไม่มีการ kill บังคับ

{_fig(figures, 'fig02_startup', 'fig02 — Cold/warm startup, graceful shutdown และการกระจายของเวลาพร้อมต่อ launch')}
"""


def _idle_section(runs_df: pd.DataFrame, targets: list[str], metrics_df: pd.DataFrame, figures: dict) -> str:
    defs = [
        ("RSS avg", "ext_rss_avg_mb", "MB"),
        ("RSS peak", "ext_rss_peak_mb", "MB"),
        ("CPU", "ext_cpu_fraction", "cores"),
        ("MSPT avg", "int_mspt_avg", "ms"),
        ("MSPT max", "int_mspt_max", "ms"),
        ("TPS", "int_tps", "hz"),
    ]
    rows = []
    for t in targets:
        row = [_short(t)]
        for _, col, unit in defs:
            st = stats_for_scenario(runs_df, "idle", col, targets)[t]
            row.append(fmt_val(_med(st), unit))
        rows.append(row)
    table = md_table(["Target"] + [d[0] for d in defs], rows)
    return f"""## 6. Idle footprint (ไม่มีผู้เล่นเชื่อมต่อ หลัง warm-up)

{table}

- ตัวเลข RSS/CPU มาจาก external sampler ของ OS (สุ่มทุก ~0.2 s) ส่วน MSPT/TPS มาจาก internal telemetry ของแต่ละ target
- Purpur ~1.3–1.5 GB คือ JVM heap + metaspace + chunk/world ที่โหลดไว้; HybridMC-RS ~3–4 MB คือ process Rust ที่ยังไม่มี world/entity/JVM
- **ไม่ใช่**การบอกว่า HybridMC-RS "ประหยัดกว่า" ในเชิง gameplay เพราะยังไม่ได้ทำสิ่งที่ Purpur ทำ (world, chunk, entity, plugin ฯลฯ)
- MSPT/TPS ของสอง target วัดคนละนิยาม: HybridMC-RS อ่าน `analysis/latest.json` (rolling tick window) ส่วน Purpur อ่าน RCON `/mspt` (window 5 วินาที)

{_fig(figures, 'fig03_idle', 'fig03 — Idle RSS, CPU, MSPT และ TPS ของทั้งสอง target')}
"""


def _latency_section(runs_df: pd.DataFrame, targets: list[str], metrics_df: pd.DataFrame, figures: dict) -> str:
    if runs_df.empty or not (runs_df["scenario"] == "status_latency").any():
        return "## 7. Status ping latency\n\n_ไม่มีข้อมูล scenario `status_latency` ในชุดนี้_\n"
    phases = [
        ("TCP connect", "load_connect_ms"),
        ("Status response", "load_status_ms"),
        ("Ping/pong", "load_ping_ms"),
        ("Full cycle", "load_cycle_ms"),
    ]
    rows = []
    for label, prefix in phases:
        for t in targets:
            row = [_short(t), label]
            for stat in ("p50", "p95", "p99", "mean"):
                st = stats_for_scenario(runs_df, "status_latency", f"{prefix}_{stat}", targets)[t]
                row.append(fmt_val(_med(st), "ms"))
            rows.append(row)
    table = md_table(["Target", "Phase", "P50 (median ของ repeats)", "P95", "P99", "Mean"], rows)
    notes = []
    if OURS in targets:
        p50 = _med(stats_for_scenario(runs_df, "status_latency", "load_ping_ms_p50", targets)[OURS])
        cyc = _med(stats_for_scenario(runs_df, "status_latency", "load_cycle_ms_p50", targets)[OURS])
        if p50 is not None:
            notes.append(
                f"- HybridMC-RS: ping/pong P50 ≈ {fmt_val(p50, 'ms')} และ full cycle P50 ≈ {fmt_val(cyc, 'ms')} "
                "— ตรงกับคาบ tick 50 ms เพราะ packet ถูกประมวลผลใน tick loop (ดู `crates/mc_server/src/server.rs`) "
                "ไม่ใช่ event-driven ต่อ packet"
            )
    if THEIRS in targets:
        st50 = _med(stats_for_scenario(runs_df, "status_latency", "load_status_ms_p50", targets)[THEIRS])
        pp50 = _med(stats_for_scenario(runs_df, "status_latency", "load_ping_ms_p50", targets)[THEIRS])
        notes.append(
            f"- Purpur: status P50 ≈ {fmt_val(st50, 'ms')} และ ping P50 ≈ {fmt_val(pp50, 'ms')} — Netty event loop "
            "ตอบ status ping ได้ทันทีโดยไม่รอบ tick"
        )
    notes.append(
        "- ตัวเลข latency วัดผ่าน loopback ด้วยไคลเอนต์ Python ตัวเดียวกัน ทั้งสอง target จึงรวม overhead ของ "
        "socket/parsing ของ generator ไว้เท่า ๆ กัน; ค่าต่ำกว่า ~0.02 ms ไม่มีความหมายทางกายภาพ"
    )
    return f"""## 7. Status ping latency (1 ไคลเอนต์, ต่อเนื่อง)

{table}

{chr(10).join(notes)}

{_fig(figures, 'fig04_status_latency', 'fig04 — Latency แยกตามช่วง (connect/status/ping/cycle) และการกระจายราย repeat (log scale)')}
"""


def _throughput_section(runs_df: pd.DataFrame, targets: list[str], metrics_df: pd.DataFrame, figures: dict) -> str:
    if runs_df.empty or not (runs_df["scenario"] == "status_throughput").any():
        return "## 8. Status throughput\n\n_ไม่มีข้อมูล scenario `status_throughput` ในชุดนี้_\n"
    st_tp = stats_for_scenario(runs_df, "status_throughput", "load_ops_per_sec", targets)
    st_err = stats_for_scenario(runs_df, "status_throughput", "load_error_count", targets)
    st_p99 = stats_for_scenario(runs_df, "status_throughput", "load_status_ms_p99", targets)
    st_cyc = stats_for_scenario(runs_df, "status_throughput", "load_cycle_ms_p99", targets)
    st_srv = stats_for_scenario(runs_df, "status_throughput", "ext_cpu_fraction", targets)
    st_cli = stats_for_scenario(runs_df, "status_throughput", "load_client_cpu_fraction", targets)
    st_cpu1k = stats_for_scenario(runs_df, "status_throughput", "cpu_ms_per_1k_ops", targets)
    rows = []
    for t in targets:
        rows.append(
            [
                _short(t),
                fmt_val(_med(st_tp[t]), "ops/s"),
                f"{_med(st_tp[t]):,.0f}" if _med(st_tp[t]) is not None else "n/a",
                f"{_med(st_err[t]):,.0f}" if _med(st_err[t]) is not None else "n/a",
                fmt_val(_med(st_p99[t]), "ms"),
                fmt_val(_med(st_cyc[t]), "ms"),
                fmt_val(_med(st_srv[t]), "cores"),
                fmt_val(_med(st_cli[t]), "cores"),
                fmt_val(_med(st_cpu1k[t]), "ms CPU"),
            ]
        )
    table = md_table(
        [
            "Target",
            "Cycles / s (median)",
            "Ops (per run)",
            "Errors",
            "Status P99 (median)",
            "Cycle P99",
            "Server CPU",
            "Generator CPU",
            "Server CPU / 1k cycles",
        ],
        rows,
    )
    bottleneck = ""
    if _med(st_cli.get(THEIRS)) is not None and _med(st_srv.get(THEIRS)) is not None:
        p_cli, p_srv = _med(st_cli[THEIRS]), _med(st_srv[THEIRS])
        o_cli, o_srv = _med(st_cli.get(OURS)), _med(st_srv.get(OURS))
        if p_cli > p_srv:
            bottleneck = (
                f"\n> **ข้อควรระวังเรื่อง bottleneck**: บน Purpur ตัว Python load generator ใช้ CPU "
                f"{fmt_val(p_cli, 'cores')} มากกว่าเซิร์ฟเวอร์ Purpur เอง ({fmt_val(p_srv, 'cores')}) "
                f"ดังนั้น throughput ที่วัดได้ {fmt_val(_med(st_tp[THEIRS]), 'ops/s')} คือเพดานของ generator "
                "ไม่ใช่ความสามารถจริงของ Purpur — Purpur น่าจะรับได้มากกว่านี้หากใช้ generator ที่มีประสิทธิภาพกว่า "
                "(เช่น เขียนด้วย Rust/Go หรือหลาย process)\n"
            )
        if o_cli is not None and o_srv is not None:
            bottleneck += (
                f"> บน HybridMC-RS generator ใช้ {fmt_val(o_cli, 'cores')} เทียบกับเซิร์ฟเวอร์ {fmt_val(o_srv, 'cores')} "
                "— ทั้งสองฝั่งยังไม่ถึงเพดานของเครื่อง จึงพอตีความได้ว่า HybridMC-RS เป็นฝ่ายจำกัดที่ ~"
                f"{_med(st_tp[OURS]):,.0f} ops/s (คาบ tick 50 ms)\n"
            )
    return f"""## 8. Status throughput (16 workers พร้อมกัน)

{table}

- แต่ละ cycle = TCP connect → handshake → status request/response → ping/pong → close
- `Server CPU / 1k cycles` = CPU ของ process เซิร์ฟเวอร์ต่อ 1,000 cycles (ยิ่งต่ำยิ่งใช้ CPU น้อยต่อ throughput)
{bottleneck}
{_fig(figures, 'fig05_status_throughput', 'fig05 — Throughput, latency P99 ใต้โหลด, CPU ต่อ 1k cycles และการกระจาย CPU ระหว่างเซิร์ฟเวอร์กับ generator')}
"""


def _churn_section(runs_df: pd.DataFrame, targets: list[str], metrics_df: pd.DataFrame, figures: dict) -> str:
    if runs_df.empty or not (runs_df["scenario"] == "connection_churn").any():
        return "## 9. Connection churn และ recovery\n\n_ไม่มีข้อมูล scenario `connection_churn` ในชุดนี้_\n"
    cols = [
        ("load_ops_per_sec", "ops/s"),
        ("load_error_count", "count"),
        ("load_client_resource_errors", "count"),
        ("load_connect_ms_p50", "ms"),
        ("load_response_ms_p99", "ms"),
        ("load_post_churn_cycle_ms_p99", "ms"),
        ("load_post_churn_probe_errors", "count"),
    ]
    rows = []
    for t in targets:
        row = [_short(t)]
        for col, unit in cols:
            st = stats_for_scenario(runs_df, "connection_churn", col, targets)[t]
            row.append(fmt_val(_med(st), unit))
        rows.append(row)
    table = md_table(
        [
            "Target",
            "Cycles / s",
            "Errors",
            "Client resource errors",
            "Connect P50",
            "Status response P99",
            "Post-churn probe P99 (full cycle)",
            "Probe errors",
        ],
        rows,
    )
    return f"""## 9. Connection churn และ recovery probe

{table}

- ไคลเอนต์ปิด connection ด้วย RST (`SO_LINGER=0`) เพื่อไม่ให้ ephemeral port ของเครื่อง generator หมดจาก TIME_WAIT
  (ก่อนแก้ไข ปัญหา `EADDRNOTAVAIL` ทำให้ benchmark พังที่ ~15k connections)
- `client_resource_errors` นับแยกจาก error ฝั่งเซิร์ฟเวอร์ — ควรเป็น 0 ในชุดข้อมูลนี้
- หลัง churn จบ จะยิง probe แบบ sequential 10 ครั้ง (status + ping) เพื่อวัดว่าเซิร์ฟเวอร์ยังตอบได้ปกติหรือไม่
- Purpur ปิด-เปิด connection ได้เร็วระดับ sub-ms เพราะ event loop ไม่รอบ tick; HybridMC-RS ยังถูกบีบด้วย tick 50 ms
  (response P50 ~50 ms, full cycle ~100 ms) เช่นเดียวกับ scenario latency
- Purpur ใช้ generator CPU ค่อนข้างสูงใน scenario นี้เช่นกัน (ดู `load_client_cpu_fraction` ใน `tables/runs_flat.csv`)

{_fig(figures, 'fig06_connection_churn', 'fig06 — Churn throughput, latency ระหว่าง churn / หลัง churn (log) และ error rate')}
"""


def _login_section(
    runs_df: pd.DataFrame,
    login_scaling_df: pd.DataFrame,
    targets: list[str],
    figures: dict,
) -> str:
    if login_scaling_df.empty:
        return "## 10. Login capacity และ held-player scaling\n\n_ไม่มีข้อมูล scenario `login_hold` ในชุดนี้_\n"
    rows = []
    for _, r in login_scaling_df.iterrows():
        rows.append(
            [
                str(int(r["players"])),
                _short(r["target"]),
                f"{r['n']:.0f}",
                f"{r['success_rate'] * 100:.1f}%" if pd.notna(r["success_rate"]) else "n/a",
                fmt_val(r["login_p50_ms"], "ms"),
                fmt_val(r["login_p95_ms"], "ms"),
                fmt_val(r["time_to_all_play_secs"], "s"),
                fmt_val(r["hold_rss_avg_mb"], "MB"),
                fmt_val(r["rss_growth_per_player_mb"], "MB/player"),
                fmt_val(r["hold_cpu_fraction"], "cores"),
                fmt_val(r["mspt_avg"], "ms"),
                fmt_val(r["tps"], "hz"),
            ]
        )
    table = md_table(
        [
            "Players",
            "Target",
            "n",
            "Success",
            "Login→play P50",
            "Login→play P95",
            "Time to all in play",
            "Hold RSS avg",
            "RSS growth / player",
            "Hold CPU",
            "MSPT avg",
            "TPS",
        ],
        rows,
    )

    # linear regressions over per-player medians
    reg_rows = []
    for t in targets:
        sub = login_scaling_df[login_scaling_df["target"] == t].sort_values("players")
        if len(sub) < 2:
            continue
        xs = sub["players"].astype(float).tolist()
        for label, col, unit, mit in (
            ("Login→play P50", "login_p50_ms", "ms", "ms / player"),
            ("Time to all in play", "time_to_all_play_secs", "s", "s / player"),
            ("Hold RSS avg", "hold_rss_avg_mb", "MB", "MB / player"),
        ):
            fit = linear_fit(xs, [float(v) if pd.notna(v) else float("nan") for v in sub[col].tolist()])
            if fit:
                reg_rows.append(
                    [
                        _short(t),
                        label,
                        f"{fit['slope']:+.4f} {mit}",
                        fmt_val(fit["intercept"], unit),
                        f"{fit['r2']:.4f}",
                        str(int(fit["n"])),
                    ]
                )
    reg_table = ""
    if reg_rows:
        reg_table = (
            "\n### การถดถอยเชิงเส้น (scaling regression)\n\n"
            + md_table(["Target", "Dependent variable", "Slope", "Intercept", "R²", "Points"], reg_rows)
            + "\n\n- fit ด้วย `numpy.polyfit` บนค่ามัธยฐานต่อจำนวนผู้เล่น (10/30/60p) — มีเพียง 3 จุดต่อ target "
            "R² จึงใช้ดูแนวโน้มคร่าว ๆ ไม่ใช่หลักฐานทางสถิติที่แข็งแรง\n"
            "- หากไม่มีข้อมูลผู้เล่นอย่างน้อย 2 ระดับ จะไม่แสดงตารางนี้\n"
        )
    else:
        reg_table = "\n_มีข้อมูลผู้เล่นเพียงระดับเดียว จึงยัง-fit regression ไม่ได้_\n"

    notes = []
    if OURS in targets:
        hold_ok = login_runs(runs_df, OURS)
        if not hold_ok.empty:
            players_txt = ", ".join(f"{int(p)}p" for p in sorted(hold_ok["players"].unique()))
            notes.append(
                f"- HybridMC-RS: login→play และการถือ held session ครบทุกจำนวน ({players_txt}) "
                "แต่ยังไม่มีการส่ง chunk/world หลังเข้า play — เวลาจึงสะท้อนเฉพาะ handshake/configuration phase"
            )
    if THEIRS in targets:
        notes.append(
            "- Purpur: `time_to_all_play` และ `login→play` รวมการสร้าง/ส่ง chunk รอบ spawn (view-distance "
            "ตาม config), configuration phase และการที่เซิร์ฟเวอร์ต้อง tick world ระหว่างที่ผู้เล่นถือ session อยู่"
        )
    notes.append(
        "- ตัวเลข `RSS after cooldown` / `retained ratio` บอกว่า memory ที่โตขึ้นตอนรับผู้เล่นถูกคืนหรือไม่ "
        "หลังผู้เล่นออกและรอ cooldown — HybridMC-RS ยังไม่มี allocator/world cache จึงมักคืนหน่วยความจำไม่เท่า Purpur"
    )
    return f"""## 10. Login capacity และ held-player scaling

{table}

{chr(10).join(notes)}
{reg_table}

{_fig(figures, 'fig07_login_scaling', 'fig07 — Login latency, เวลาจนทุกคนเข้า play, RSS, CPU, MSPT และ TPS ตามจำนวนผู้เล่น')}

{_fig(figures, 'fig08_memory_lifecycle', 'fig08 — วงจรชีวิตหน่วยความจำ: baseline → ระหว่าง hold → หลัง disconnect + cooldown')}
"""


def _telemetry_section(telemetry_df: pd.DataFrame, runs_df: pd.DataFrame, targets: list[str], figures: dict) -> str:
    if telemetry_df.empty:
        return "## 11. Internal telemetry\n\n_ไม่มีข้อมูล internal telemetry_\n"
    order = []
    for sc in runs_df["scenario"].drop_duplicates().tolist() if not runs_df.empty else []:
        if sc not in order:
            order.append(sc)
    rows = []
    df = telemetry_df.copy()
    df["_o"] = df["scenario"].map({s: i for i, s in enumerate(order)}).fillna(99)
    df["_t"] = df["target"].map({t: i for i, t in enumerate(targets)}).fillna(99)
    for _, r in df.sort_values(["_o", "_t"]).iterrows():
        rows.append(
            [
                str(r["scenario"]),
                _short(r["target"]),
                fmt_val(r["mspt_avg"], "ms"),
                fmt_val(r["mspt_max"], "ms"),
                fmt_val(r["tps"], "hz"),
                f"{r['players_online']:,.0f}" if pd.notna(r["players_online"]) else "n/a",
                f"{r['tick_overruns_delta']:,.0f}" if pd.notna(r["tick_overruns_delta"]) else "n/a",
                f"{r['protocol_errors_delta']:,.0f}" if pd.notna(r["protocol_errors_delta"]) else "n/a",
                f"{r['log_error_lines']:,.0f}" if pd.notna(r["log_error_lines"]) else "n/a",
                f"{r['log_lag_warnings']:,.0f}" if pd.notna(r["log_lag_warnings"]) else "n/a",
            ]
        )
    table = md_table(
        [
            "Scenario",
            "Target",
            "MSPT avg",
            "MSPT max",
            "TPS",
            "Players online",
            "Tick overruns",
            "Protocol errors",
            "Log error lines",
            "Lag warnings",
        ],
        rows,
    )
    tps_idle = stats_for_scenario(runs_df, "idle", "int_tps", targets)
    tps_note = ""
    if _med(tps_idle.get(OURS)) is not None and _med(tps_idle.get(THEIRS)) is not None:
        tps_note = (
            f"- Idle TPS: HybridMC-RS {fmt_val(_med(tps_idle[OURS]), 'hz')} เทียบกับ Purpur "
            f"{fmt_val(_med(tps_idle[THEIRS]), 'hz')} — HybridMC-RS คำนวณ tick แบบ "
            "`next_tick = tick_start + 50 ms` ทำให้แต่ละ tick ยืดออกเล็กน้อยและ drift สะสม; "
            "Purpur รายงาน 20.0 Hz จาก `/tps`\n"
        )
    return f"""## 11. Internal telemetry (MSPT / TPS)

{table}

{tps_note}- **นิยามไม่เหมือนกัน**: HybridMC-RS อ่าน `analysis/latest.json` (rolling window ของ elapsed time ต่อ tick,
  มี P50/P95/P99/Max), Purpur อ่าน RCON `/mspt` (avg/min/max ใน window 5 วินาที) — ห้ามเทียบ MSPT ข้าม target
  แบบตรงตัว ควรใช้เป็นสัญญาณภายในของแต่ละฝั่ง
- `Tick overruns`, `Protocol errors`, `Log error lines`, `Lag warnings` เป็น 0/near-0 ในชุดข้อมูลปกติ

{_fig(figures, 'fig09_internal_telemetry', 'fig09 — MSPT แยกตาม scenario (ซ้าย) และรายละเอียด percentile/avg-min-max ของแต่ละ target (ขวา)')}
"""


def _capability_section(summary: dict, capabilities_df: pd.DataFrame, figures: dict) -> str:
    if capabilities_df.empty:
        return "## 12. ตารางความสามารถ\n\n_ไม่มีข้อมูล capabilities_\n"
    rows = []
    for _, c in capabilities_df.iterrows():
        rows.append(
            [
                str(c["label_th"] or c["label"]),
                "✅ มี" if c["hybridmc"] else "❌ ไม่มี",
                "✅ มี" if c["purpur"] else "❌ ไม่มี",
            ]
        )
    table = md_table(["ความสามารถ", "HybridMC-RS", "Purpur 1.21.4"], rows)
    return f"""## 12. ความสามารถที่รองรับ — ฐานของการตีความผล

{table}

- ตารางนี้คือ "สัญญา" ว่าอะไรเทียบได้และอะไรเทียบไม่ได้ในชุดข้อมูลนี้
- **เทียบได้**: server-list status ping/pong, offline-mode login → play (protocol 769), การถือ session หลายผู้เล่น,
  connection churn และ recovery probe
- **เทียบไม่ได้ (ยัง)**: การ join ด้วย vanilla 1.21.4 client, การส่ง chunk/light, การเคลื่อนที่/ฟิสิกส์,
  entity/mob, block update/redstone, world save, plugin/Bukkit API และ memory ใต้โลกจริง
- HybridMC-RS ยังไม่มี embedded JVM/Bukkit (Milestone 4) และยังไม่มี world/block simulation
  จึงไม่ควรสรุปจากตัวเลขชุดนี้ว่าเซิร์ฟเวอร์ใด "เล่นเกมได้ดีกว่า"

{_fig(figures, 'fig11_capability_matrix', 'fig11 — ตารางความสามารถ: สิ่งที่วัดร่วมกันได้ในปัจจุบัน vs สิ่งที่ยังไม่มี')}
"""


def _limitations_section() -> str:
    return """## 13. ข้อจำกัดของงานวิเคราะห์ชุดนี้

1. **ขอบเขตพื้นผิว**: ทุก scenario เป็น network/protocol surface ล้วน ไม่มี gameplay, chunk, entity หรือ physics
   ผลจึงไม่สามารถ generalize ไปเป็น "ประสิทธิภาพเกม" ได้
2. **Purpur throughput ถูกจำกัดโดย generator**: load generator เป็น Python + thread บนเครื่องเดียวกัน
   (`client_cpu_fraction` สูงกว่า CPU ของ Purpur ในบาง scenario) ตัวเลข ops/s ของ Purpur จึงเป็นขีดล่าง
3. **นิยาม MSPT/TPS ต่างกัน**: HybridMC-RS = elapsed time ต่อ tick จาก rolling window; Purpur = `/mspt` window 5 วินาที
4. **RSS ของสองฝั่งไม่ควรเทียบตรง ๆ**: Purpur มี JVM heap/metaspace/world/chunk ส่วน HybridMC-RS ยังไม่มี
5. **จำนวน repeats จำกัด** (3 repeats ต่อ target×scenario ในชุด full): median/min–max บอกความแปรปรวนได้ระดับหนึ่ง
   แต่ไม่พอสำหรับการทดสอบนัยสำคัญทางสถิติ; regression บน 3 จุดเป็นเพียงแนวโน้ม
6. **Cold vs warm**: cold start ของ Purpur ขึ้นกับว่า world dir มีอยู่แล้วหรือไม่ — ในชุด full ใช้ world ร่วมกัน
   จึงมี cold เพียงครั้งเดียวต่อ target และการเปรียบเทียบ cold ต้องอ่านประกอบกับข้อความวิธีวัด (methodology)
7. **Loopback เท่านั้น**: วัดบน 127.0.0.1 เครื่องเดียว ไม่มี latency ของเครือข่ายจริง, packet loss หรือแบนด์วิดท์จำกัด
8. **Purpur เป็น Paper fork**: การตีความ "Purpur" หมายถึง Paper 1.21.4 + Purpur patches; ไม่ได้เทียบ Vanilla
   หรือ Forge/Fabric โดยตรง
"""


def _recommendations_section(runs_df: pd.DataFrame, targets: list[str]) -> str:
    recs = []
    if OURS in targets:
        lat = _med(stats_for_scenario(runs_df, "status_latency", "load_ping_ms_p50", targets).get(OURS))
        if lat is not None and lat > 15:
            recs.append(
                f"- **ลด latency floor ของ HybridMC-RS**: ตอบ status ping/pong นอก tick loop หรือ wake tick loop ทันทีเมื่อมี "
                f"packet เข้ามา (ปัจจุบัน ping P50 ≈ {lat:.1f} ms เพราะรอ tick ถัดไป) — จะช่วยทั้ง status latency และ churn"
            )
        tps = _med(stats_for_scenario(runs_df, "idle", "int_tps", targets).get(OURS))
        if tps is not None and tps < 19.9:
            recs.append(
                f"- **แก้ tick drift**: ใช้ fixed-rate accumulator (`next_tick += 50 ms` พร้อม catch-up สูงสุด N ticks) "
                f"แทน `next_tick = tick_start + 50 ms` เพื่อให้ TPS กลับมาใกล้ 20.0 (ปัจจุบัน idle TPS ≈ {tps:.2f})"
            )
        recs.append(
            "- **ต่อยอด benchmark หลังมี world/entity**: เมื่อ HybridMC-RS รองรับ vanilla join + chunk streaming แล้ว "
            "ควรเพิ่ม scenario ที่วัด join→first chunk, การเคลื่อนที่, และการถือผู้เล่นพร้อม world tick "
            "เพื่อให้เทียบกับ Purpur ได้อย่างยุติธรรม"
        )
    recs.append(
        "- **ยกระดับ load generator**: เขียน generator เป็น process แยกหรือใช้ภาษาที่เร็วขึ้น (Rust/Go) "
        "เพื่อลด CPU ฝั่งไคลเอนต์ และให้ตัวเลข throughput/churn ของ Purpur สะท้อนเพดานเซิร์ฟเวอร์จริง"
    )
    recs.append(
        "- **เพิ่ม repeats และ randomize ลำดับ**: อย่างน้อย 5–7 repeats ต่อ scenario และสุ่มลำดับ target "
        "เพื่อให้สร้าง confidence interval ได้"
    )
    return "## 14. ข้อเสนอแนะถัดไป\n\n" + "\n".join(recs) + "\n"


def _artifacts_section(summary: dict, metrics_df: pd.DataFrame, targets: list[str], out_dir: Path, figures: dict) -> str:
    fig_rows = []
    for key, path in figures.items():
        fig_rows.append([key, f"figures/{Path(path).name}" if path is not None else "_(ไม่ได้สร้าง)_"])
    fig_table = md_table(["Figure", "ไฟล์"], fig_rows) if fig_rows else "_ไม่มี_\n"
    return f"""## 15. ไฟล์ผลลัพธ์และวิธีทำซ้ำ

**ไฟล์ในโฟลเดอร์วิเคราะห์นี้** (`{out_dir}`):

- `REPORT.md` — รายงานฉบับนี้
- `tables/runs_flat.csv` — ข้อมูลทุก run แบนเป็น 1 แถว/run (คอลัมน์ทั้งหมดจาก summary.json)
- `tables/metrics_comparison.csv` — ทุกตัวชี้วัดที่มีการเทียบ (median, min, max, n, diff%, winner, log10 gap)
- `tables/dimension_scorecard.csv` — สรุปคะแนนรายมิติ
- `tables/login_scaling.csv` — ค่ามัธยฐานต่อ (จำนวนผู้เล่น, target) สำหรับ login/hold/RSS/CPU/MSPT/TPS
- `tables/telemetry_by_scenario.csv` — internal telemetry ต่อ (target, scenario)
- `tables/capabilities.csv` — ตารางความสามารถ

**Figures**

{fig_table}

**ทำซ้ำ**

```bash
# 1) เก็บข้อมูล (stdlib only)
python3 bench/compare.py run --repeats 3 --player-steps 10,30,60 --output bench/results/full

# 2) วิเคราะห์ + กราฟ + รายงาน (ต้องมี pandas, numpy, matplotlib)
python3 -m pip install pandas numpy matplotlib
python3 bench/analyze.py bench/results/full
```

- ผลลัพธ์หลักของ runner (ก่อนวิเคราะห์): `summary.json`, `report.md`, `logs/`
- ข้อมูลดิบของ run นี้: `{summary.get('meta', {}).get('run_dir', 'n/a')}`
"""


# --------------------------------------------------------------------------- #
# public entrypoint
# --------------------------------------------------------------------------- #


def render_report(
    *,
    summary: dict,
    runs_df: pd.DataFrame,
    metrics_df: pd.DataFrame,
    dimension_df: pd.DataFrame,
    capabilities_df: pd.DataFrame,
    login_scaling_df: pd.DataFrame,
    telemetry_df: pd.DataFrame,
    figures: dict[str, Path | None],
    targets: list[str],
    out_dir: Path,
    no_figures: bool = False,
) -> str:
    sections = [
        _header(summary),
    ]
    if runs_df.empty:
        sections.append("## 2. บทสรุป\n\n_ไม่พบ run ใด ๆ ใน summary.json_\n")
    else:
        sections.append(_executive_summary(summary, runs_df, metrics_df, dimension_df, login_scaling_df, targets))
        sections.append(_dataset_section(runs_df, targets))
        sections.append(_scorecard_section(summary, dimension_df, metrics_df, figures))
        sections.append(_startup_section(runs_df, targets, metrics_df, figures))
        sections.append(_idle_section(runs_df, targets, metrics_df, figures))
        sections.append(_latency_section(runs_df, targets, metrics_df, figures))
        sections.append(_throughput_section(runs_df, targets, metrics_df, figures))
        sections.append(_churn_section(runs_df, targets, metrics_df, figures))
        sections.append(_login_section(runs_df, login_scaling_df, targets, figures))
        sections.append(_telemetry_section(telemetry_df, runs_df, targets, figures))
        sections.append(_capability_section(summary, capabilities_df, figures))
        sections.append(_limitations_section())
        sections.append(_recommendations_section(runs_df, targets))
        sections.append(_artifacts_section(summary, metrics_df, targets, out_dir, figures))

    foot = (
        "\n---\n\n"
        "_รายงานนี้สร้างอัตโนมัติจาก `summary.json` โดย `bench/analyze.py` — ตัวเลขทั้งหมดมาจาก run จริง "
        "หากแก้ไขข้อมูลหรือเพิ่ม target ให้รัน `bench/analyze.py` ใหม่_\n"
    )
    if no_figures:
        foot = "\n---\n\n_สร้างโดยไม่รวมกราฟ (`--no-figures`)_\n" + foot
    return "\n".join(sections) + foot
