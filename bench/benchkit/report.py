"""Markdown + console rendering of benchmark results."""

from __future__ import annotations

from .scoring import OURS, THEIRS, path_get
from .stats import median

WINNER_LABEL = {
    OURS: "**HybridMC-RS**",
    THEIRS: "**Purpur**",
    "tie": "เสมอ / tie",
    "insufficient_data": "n/a",
}


def _num(value: float) -> str:
    if abs(value) >= 1000:
        return f"{value:,.0f}"
    if abs(value) >= 100:
        return f"{value:.1f}"
    if abs(value) >= 10:
        return f"{value:.2f}"
    if abs(value) >= 1:
        return f"{value:.3f}".rstrip("0").rstrip(".")
    return f"{value:.4f}".rstrip("0").rstrip(".") if value != 0 else "0"


def fmt_value(value: float | None, unit: str, display: str = "number") -> str:
    if value is None:
        return "n/a"
    if display == "ratio":
        return f"{value * 100:.1f}%"
    if display == "integer" or unit == "count":
        return f"{value:,.0f}"
    if unit == "s":
        return f"{value:.3f} s" if abs(value) < 10 else f"{value:.2f} s"
    if unit == "ms":
        return f"{value:.3f} ms" if abs(value) < 10 else f"{value:.1f} ms"
    if unit == "ms CPU":
        return f"{value:.2f} ms CPU"
    if unit == "MB":
        return f"{value:,.1f} MB" if abs(value) < 1000 else f"{value:,.0f} MB"
    if unit == "MB/player":
        return f"{value:.1f} MB/player"
    if unit == "ops/s":
        return f"{value:,.0f} ops/s"
    if unit == "cores":
        return f"{value:.3f} cores"
    if unit == "hz":
        return f"{value:.2f} Hz"
    if unit == "plain":
        return _num(value)
    return f"{_num(value)} {unit}".strip()


def fmt_compact(value: float, display: str) -> str:
    if display == "ratio":
        return f"{value * 100:.1f}%"
    return _num(value)


def fmt_stats(stats: dict | None, unit: str, display: str) -> str:
    if not stats:
        return "n/a"
    text = fmt_value(float(stats["median"]), unit, display)
    if stats.get("n", 1) > 1:
        text += (
            f" <br><sub>range {fmt_compact(float(stats['min']), display)}–"
            f"{fmt_compact(float(stats['max']), display)} (n={stats['n']})</sub>"
        )
    return text


def fmt_diff(diff_pct: float | None) -> str:
    if diff_pct is None:
        return "n/a"
    if abs(diff_pct) < 0.05:
        return "0.0%"
    return f"{diff_pct:+.1f}%"


def _table(headers: list[str], rows: list[list[str]]) -> list[str]:
    lines = ["| " + " | ".join(headers) + " |"]
    lines.append("| " + " | ".join(["---"] * len(headers)) + " |")
    for row in rows:
        lines.append("| " + " | ".join(row) + " |")
    return lines


def _highlight(dim: dict) -> str:
    decided = [
        m
        for m in dim["metrics"]
        if m["winner"] in (OURS, THEIRS) and m["diff_pct"] is not None
    ]
    if not decided:
        if dim.get("compared_metrics", 0) > 0:
            return "ทุกตัวชี้วัดที่เทียบได้อยู่ในเกณฑ์เสมอ (tie)"
        return "ไม่มีข้อมูลร่วมที่เทียบได้"
    best = max(decided, key=lambda m: abs(m["diff_pct"]))
    ours_v = fmt_value(best["values"][OURS]["median"], best["unit"], best["display"])
    theirs_v = fmt_value(best["values"][THEIRS]["median"], best["unit"], best["display"])
    return f"{best['label']}: {ours_v} vs {theirs_v} ({fmt_diff(best['diff_pct'])})"


def render_markdown(summary: dict) -> str:
    meta = summary.get("meta", {})
    runs = summary.get("runs", [])
    comparison = summary.get("comparison", {})
    host = meta.get("host", {})
    settings = meta.get("settings", {})
    bench = meta.get("benchmark", {})
    lines: list[str] = []

    lines.append("# HybridMC-RS vs Purpur — รายงานเปรียบเทียบประสิทธิภาพโดยละเอียด")
    lines.append("")
    lines.append(f"- **Generated (UTC):** {meta.get('generated_at', '?')}")
    lines.append(f"- **Run ID:** `{meta.get('run_id', '?')}`")
    lines.append(
        f"- **Host:** {host.get('platform', '?')} | CPU: {host.get('cpu_model') or '?'} "
        f"({host.get('cpu_count')} logical cores) | RAM: {host.get('memory_gb')} GB"
    )
    if meta.get("java_version"):
        lines.append(f"- **Java:** {meta['java_version']}")
    for key, info in (meta.get("targets") or {}).items():
        if key == OURS:
            lines.append(
                f"- **HybridMC-RS binary:** `{info.get('binary')}` "
                f"(built {info.get('binary_mtime')}, release profile)"
            )
        elif key == THEIRS:
            lines.append(
                f"- **Purpur:** Minecraft {info.get('minecraft_version')} | `{info.get('jar')}` "
                f"(sha256 `{info.get('jar_sha256_prefix')}...`, {info.get('jar_size_bytes')} bytes)"
            )
    lines.append(
        f"- **Shared settings:** view-distance={settings.get('view_distance')}, "
        f"max-players={settings.get('max_players')}, "
        f"compression-threshold={settings.get('compression_threshold')}, "
        f"repeats={bench.get('repeats')}, loopback 127.0.0.1, offline-mode"
    )
    lines.append("")

    # ---------------------------------------------------------------- summary
    lines.append("## สรุปภาพรวม / Executive summary")
    lines.append("")
    if comparison.get("available"):
        score = comparison["scorecard"]
        dims = comparison["dimensions"]
        ours_dims = [d for d in dims if d["winner"] == OURS]
        theirs_dims = [d for d in dims if d["winner"] == THEIRS]
        tied_dims = [d for d in dims if d["winner"] == "tie"]
        lines.append(
            f"การทดสอบนี้รันเซิร์ฟเวอร์ใหม่แยกทุก scenario บนเครื่องเดียวกัน ผ่านไคลเอนต์ "
            f"Minecraft 1.21.4 (protocol 769) ชุดเดียวกันทั้งหมด จำนวน **{len(runs)} runs** "
            f"({bench.get('repeats')} repeat ต่อ target × {len(bench.get('scenarios', []))} scenario)"
        )
        lines.append("")
        lines.append(
            f"- **HybridMC-RS ชนะ {len(ours_dims)} ด้าน:** "
            + (", ".join(f"{d['title']} ({d['title_th']})" for d in ours_dims) if ours_dims else "—")
        )
        lines.append(
            f"- **Purpur ชนะ {len(theirs_dims)} ด้าน:** "
            + (", ".join(f"{d['title']} ({d['title_th']})" for d in theirs_dims) if theirs_dims else "—")
        )
        lines.append(
            f"- **เสมอ/เทียบไม่ได้ {len(tied_dims)} ด้าน** "
            f"| ตัวชี้วัด: HybridMC-RS ชนะ {score[OURS]['metrics_won']} · "
            f"Purpur ชนะ {score[THEIRS]['metrics_won']} · เสมอ {score['metrics_tied']}"
        )
        lines.append("")
        lines.append(
            "> **ขอบเขตสำคัญ:** การเทียบนี้ครอบคลุมเฉพาะ *พื้นผิวฟีเจอร์ที่ทั้งสองรองรับร่วมกัน* "
            "(status ping, offline login → play, ถือผู้เล่นออนไลน์ค้างไว้, การรับ connection ถี่) "
            "HybridMC-RS ยังไม่รองรับการเข้าเกมด้วยไคลเอนต์ vanilla จริง (ไม่มี Registry Data / "
            "Join Game / chunks) และยังไม่มี embedded JVM + Bukkit plugin จึง **ยังไม่สามารถเทียบ "
            "ประสิทธิภาพ gameplay จริง** (chunk loading, movement, entity/block, redstone, plugin) ได้ "
            "— ดูตารางความสามารถด้านล่าง ห้ามสรุปว่าชนะหรือแพ้ทั้งหมดจากตัวเลขชุดนี้"
        )
    else:
        lines.append(
            "Comparison ไม่พร้อมใช้งาน: " + str(comparison.get("reason", "ต้องมีทั้ง hybridmc และ purpur"))
        )
    lines.append("")

    if comparison.get("available"):
        lines.append("## ตารางคะแนนรายด้าน / Dimension scorecard")
        lines.append("")
        rows = []
        for dim in comparison["dimensions"]:
            rows.append(
                [
                    f"{dim['title']}<br><sub>{dim['title_th']}</sub>",
                    str(dim["wins"][OURS]),
                    str(dim["wins"][THEIRS]),
                    str(dim["ties"]),
                    WINNER_LABEL.get(dim["winner"], dim["winner"]),
                    _highlight(dim),
                ]
            )
        lines.extend(
            _table(
                [
                    "Dimension",
                    "HybridMC wins",
                    "Purpur wins",
                    "Ties",
                    "Winner",
                    "Headline metric (ours vs Purpur, Δ%)",
                ],
                rows,
            )
        )
        lines.append("")
        lines.append(
            "Δ% = (HybridMC-RS − Purpur) / |Purpur| × 100 · คะแนนต่อตัวชี้วัด: "
            "ผลต่างภายใน tolerance (±2% โดยทั่วไป; 0% สำหรับ error count) นับเป็น tie · "
            "ผู้ชนะรายด้าน = จำนวนตัวชี้วัดที่ชนะมากกว่า"
        )
        lines.append("")

        # ------------------------------------------------------- detail tables
        lines.append("## รายละเอียดรายตัวชี้วัด / Detailed metrics")
        lines.append("")
        for dim in comparison["dimensions"]:
            lines.append(f"### {dim['title']} — {dim['title_th']}")
            lines.append("")
            lines.append(
                f"**Winner: {WINNER_LABEL.get(dim['winner'], dim['winner'])}** "
                f"(HybridMC {dim['wins'][OURS]} · Purpur {dim['wins'][THEIRS]} · tie {dim['ties']}); "
                f"เทียบได้ {dim.get('compared_metrics', 0)} ตัวชี้วัด"
            )
            lines.append("")
            rows = []
            for m in dim["metrics"]:
                rows.append(
                    [
                        m["label"],
                        fmt_stats(m["values"][OURS], m["unit"], m["display"]),
                        fmt_stats(m["values"][THEIRS], m["unit"], m["display"]),
                        fmt_diff(m["diff_pct"]),
                        WINNER_LABEL.get(m["winner"], m["winner"]),
                    ]
                )
            lines.extend(
                _table(
                    ["Metric", "HybridMC-RS", "Purpur", "Δ vs Purpur", "Better"],
                    rows,
                )
            )
            lines.append("")
            direction = {m["direction"] for m in dim["metrics"] if m["values"][OURS] and m["values"][THEIRS]}
            if direction == {"lower"}:
                lines.append("<sub>ตัวชี้วัดในด้านนี้: ค่าน้อยกว่าดีกว่า (lower is better)</sub>")
                lines.append("")

        # --------------------------------------------------------- capabilities
        lines.append("## ตารางความสามารถ / Feature capability matrix")
        lines.append("")
        rows = []
        for row in comparison.get("capabilities", []):
            support = row["support"]
            ours = "✅" if support.get(OURS) else "❌"
            theirs = "✅" if support.get(THEIRS) else "❌"
            if support.get(OURS) and not support.get(THEIRS):
                note = "HybridMC-RS เท่านั้น"
            elif support.get(THEIRS) and not support.get(OURS):
                note = "Purpur เท่านั้น — ยังเทียบไม่ได้"
            elif support.get(OURS) and support.get(THEIRS):
                note = "รองรับทั้งคู่ — วัดแล้ว"
            else:
                note = "ไม่รองรับทั้งคู่"
            rows.append(
                [
                    f"{row['label']}<br><sub>{row['label_th']}</sub>",
                    ours,
                    theirs,
                    note,
                ]
            )
        lines.extend(_table(["Feature", "HybridMC-RS", "Purpur", "Note"], rows))
        lines.append("")

        # --------------------------------------------- internal telemetry only
        lines.append("## ข้อมูล telemetry ภายในเซิร์ฟเวอร์ / Internal telemetry details")
        lines.append("")
        lines.append(
            "ข้อมูลส่วนนี้เก็บจากแหล่งภายในของแต่ละเซิร์ฟเวอร์ (HybridMC-RS: "
            "`analysis/latest.json`; Purpur: RCON `mspt`/`tps`/`list` + log) "
            "จึงมีตัวชี้วัดไม่เหมือนกันทุกตัว และแสดงเพื่อความโปร่งใส ไม่ได้นำไปให้คะแนน"
        )
        lines.append("")
        scenario_order: list[str] = []
        for run in runs:
            name = run.get("scenario")
            if name and name not in scenario_order:
                scenario_order.append(name)

        def med(target: str, scenario: str, getter) -> float | None:
            values: list[float] = []
            for run in runs:
                if run.get("target") != target or run.get("scenario") != scenario:
                    continue
                value = getter(run["result"])
                if value is not None and isinstance(value, (int, float)):
                    values.append(float(value))
            return median(values) if values else None

        if any(r.get("target") == OURS for r in runs):
            lines.append("### HybridMC-RS — internal tick / traffic telemetry (median ต่อ scenario)")
            lines.append("")
            rows = []
            for scenario in scenario_order:
                if not any(r.get("target") == OURS and r.get("scenario") == scenario for r in runs):
                    continue
                rows.append(
                    [
                        scenario,
                        fmt_value(med(OURS, scenario, lambda r: path_get(r, "internal", "tick_mspt_p50")), "ms"),
                        fmt_value(med(OURS, scenario, lambda r: path_get(r, "internal", "tick_mspt_p95")), "ms"),
                        fmt_value(med(OURS, scenario, lambda r: path_get(r, "internal", "tick_mspt_p99")), "ms"),
                        fmt_value(med(OURS, scenario, lambda r: path_get(r, "internal", "tick_mspt_max")), "ms"),
                        fmt_value(med(OURS, scenario, lambda r: path_get(r, "internal", "tick_overruns_delta")), "count"),
                        fmt_value(med(OURS, scenario, lambda r: path_get(r, "internal", "slow_consumer_drops_delta")), "count"),
                        fmt_value(med(OURS, scenario, lambda r: path_get(r, "internal", "protocol_errors_delta")), "count"),
                        fmt_value(med(OURS, scenario, lambda r: path_get(r, "internal", "packets_in_per_sec")), "plain"),
                        fmt_value(med(OURS, scenario, lambda r: path_get(r, "internal", "packets_out_per_sec")), "plain"),
                        fmt_value(med(OURS, scenario, lambda r: path_get(r, "internal", "tps")), "hz"),
                    ]
                )
            lines.extend(
                _table(
                    [
                        "Scenario",
                        "MSPT P50",
                        "MSPT P95",
                        "MSPT P99",
                        "MSPT Max",
                        "Tick overruns Δ",
                        "Slow-consumer drops Δ",
                        "Protocol errors Δ",
                        "Packets in/s",
                        "Packets out/s",
                        "TPS",
                    ],
                    rows,
                )
            )
            lines.append("")
        if any(r.get("target") == THEIRS for r in runs):
            lines.append("### Purpur — RCON tick telemetry (median ต่อ scenario)")
            lines.append("")
            rows = []
            for scenario in scenario_order:
                if not any(r.get("target") == THEIRS and r.get("scenario") == scenario for r in runs):
                    continue
                rows.append(
                    [
                        scenario,
                        fmt_value(med(THEIRS, scenario, lambda r: path_get(r, "internal", "tick_mspt_avg")), "ms"),
                        fmt_value(med(THEIRS, scenario, lambda r: path_get(r, "internal", "tick_mspt_min")), "ms"),
                        fmt_value(med(THEIRS, scenario, lambda r: path_get(r, "internal", "tick_mspt_max")), "ms"),
                        fmt_value(med(THEIRS, scenario, lambda r: path_get(r, "internal", "tps")), "hz"),
                        fmt_value(med(THEIRS, scenario, lambda r: path_get(r, "internal", "players_online")), "count"),
                        fmt_value(med(THEIRS, scenario, lambda r: path_get(r, "log", "lag_warning_count")), "count"),
                    ]
                )
            lines.extend(
                _table(
                    [
                        "Scenario",
                        "MSPT avg (5s)",
                        "MSPT min (5s)",
                        "MSPT max (5s)",
                        "TPS (5s)",
                        "Players online",
                        "Log lag warnings",
                    ],
                    rows,
                )
            )
            lines.append("")

    # ------------------------------------------------------------- methodology
    lines.append("## วิธีการวัด / Methodology")
    lines.append("")
    scenarios_desc = ", ".join(
        f"`{s.get('name')}`" + (f" ({s.get('players')} bots)" if s.get("kind") == "login_hold" else "")
        for s in bench.get("scenarios", [])
    )
    lines.append(
        f"- **Scenarios:** {scenarios_desc} · **repeats:** {bench.get('repeats')} · "
        "ลำดับ target สลับไป-กลับทุก repeat (interleaved) เพื่อลด bias จากความร้อน/ภาระเครื่อง"
    )
    lines.append(
        "- **แยก process ต่อ scenario:** ทุกครั้งที่วัดจะ spawn เซิร์ฟเวอร์ใหม่ (และ stop ด้วย SIGTERM) "
        "ทำให้ค่า tick window และ RSS ของแต่ละ scenario ไม่ปนกัน; Purpur ใช้ world เดิม (flat world) "
        "หลังรอบแรก ดังนั้น cold start จะปรากฏเฉพาะครั้งแรกสุด ส่วนรอบถัดไปเป็น warm start"
    )
    lines.append(
        "- **Load generator:** ไคลเอนต์ Python stdlib เดียวกันทั้งสอง target พูด protocol 769 ผ่าน loopback; "
        "`status_latency` ใช้ 1 worker วัดความหน่วงพื้นฐาน, `status_throughput` ใช้ "
        f"{bench.get('status_workers')} workers, `connection_churn` ใช้ {bench.get('churn_workers')} workers "
        "(connect → status → close ทันที) ตามด้วย recovery probe 10 ครั้ง, "
        "`login_hold` ให้บอต offline-mode เข้าเกมถึง play พร้อมกันแล้วถือค้างไว้"
    )
    lines.append(
        f"- **Durations (วินาที):** idle={bench.get('idle_seconds')}, latency={bench.get('latency_seconds')}, "
        f"throughput={bench.get('throughput_seconds')}, churn={bench.get('churn_seconds')}, "
        f"hold={bench.get('hold_seconds')}, cooldown={bench.get('cooldown_seconds')}, "
        f"join-timeout={bench.get('join_timeout_seconds')}"
    )
    lines.append(
        "- **External metrics:** sampler ภายนอกอ่าน RSS และ CPU time ของ process ทุก 0.2 s "
        "(Linux `/proc`, macOS `ps`) — เป็นอิสระจาก telemetry ภายในของเซิร์ฟเวอร์"
    )
    lines.append(
        "- **Internal metrics:** HybridMC-RS อ่าน `analysis/latest.json` (interval 1 s, RSS sample 1 s) "
        "และคำนวณ delta ของ counter; Purpur ถาม RCON `mspt`, `tps`, `list` และนับ log `Can't keep up!`"
    )
    lines.append(
        "- **Aggregation:** ค่าที่แสดงคือ median ของแต่ละ repeat; ช่วง [min–max] อยู่ในวงเล็บ; "
        "Δ% เทียบ median ของ Purpur"
    )
    lines.append(
        "- **Purpur config:** offline-mode, flat world, peaceful, no structures, "
        f"view/simulation-distance={settings.get('view_distance')}, "
        f"JVM args `{' '.join(settings.get('purpur_jvm_args', []))}` "
        "(ค่า default ของโปรเจกต์ ไม่ได้ใช้ ZGC/flag tuning พิเศษ)"
    )
    lines.append(
        "- **HybridMC-RS config:** release binary, `STANDBY_IDLE_SECS=3600` (ปิด standby เพื่อเทียบ 20 TPS "
        "กับ Purpur ในสภาวะปกติ), `ANALYSIS_INTERVAL_SECS=1`, `RSS_SAMPLE_INTERVAL_SECS=1`"
    )
    lines.append("")

    # ------------------------------------------------------------- limitations
    lines.append("## ข้อจำกัดในการตีความ / Limitations")
    lines.append("")
    lines.append(
        "1. **ยังเทียบ gameplay ไม่ได้:** HybridMC-RS ยังไม่ส่ง Registry Data / Join Game / chunks "
        "และไม่มี entity/block simulation รวมถึงยังไม่มี embedded JVM + Bukkit plugin "
        "ดังนั้นงานอย่าง chunk generation/loading, ผู้เล่นเคลื่อนที่, redstone, mob, plugin "
        "และเป้าหมาย 60 ผู้เล่นเต็มรูปแบบ **ยังไม่ถูกวัดในรายงานนี้** "
        "ตัวเลข `login_hold` ของ Purpur จึงรวมงานโหลด chunk/ส่ง chunk/World tick ขณะที่ของ HybridMC-RS "
        "เป็นเพียงต้นทุนของ session/login/keepalive — ห้ามตีความว่าชนะหรือแพ้ใน gameplay"
    )
    lines.append(
        "2. **หน่วยความจำไม่ใช่ภาพสุดท้ายของ HybridMC-RS:** รุ่นที่วัดยังไม่มี embedded JVM (Milestone 4) "
        "ซึ่งจะเพิ่ม RSS ให้ HybridMC-RS ในอนาคต; ขณะเดียวกัน Purpur รวม JVM heap/metaspace อยู่ใน RSS แล้ว"
    )
    lines.append(
        "3. **Client อยู่เครื่องเดียวกับเซิร์ฟเวอร์:** load generator ใช้ CPU ร่วมกับเซิร์ฟเวอร์ "
        "(ดู `client_cpu_fraction` ใน `summary.json`); สำหรับ `status_throughput` และ `connection_churn` "
        "หากตัวเลขเข้าใกล้กันมากอาจเป็นเพราะตัว generator ถึงขีดจำกัด ไม่ใช่เซิร์ฟเวอร์"
    )
    lines.append(
        "4. **นิยาม MSPT ต่างกันเล็กน้อย:** HybridMC-RS วัด elapsed ของ tick loop ต่อ tick "
        "(rolling window สูงสุด 4096 samples ≈ 205 s ที่ 20 TPS) และมี P50/P95/P99; "
        "Purpur รายงาน avg/min/max จาก `/mspt` หน้าต่าง 5 s (จึงไม่มี percentile ให้เทียบ) "
        "และ tick ของ Purpur รวมงาน world/chunk เต็มรูปแบบ"
    )
    lines.append(
        "5. **Standby/throttling ของ HybridMC-RS ไม่ได้ทดสอบในชุดนี้:** ปิด standby เพื่อให้ idle "
        "เทียบกันได้ที่ 20 TPS; ฟีเจอร์ประหยัด RAM/CPU เมื่อไม่มีผู้เล่นจึงเป็นข้อได้เปรียบที่ยังไม่ถูกวัด"
    )
    lines.append(
        "6. **RSS/CPU ขึ้นกับ OS และ JVM:** ค่า RSS บน macOS/Linux ต่างกัน และ JVM อาจคืนหน่วยความจำช้า; "
        "ตัวเลขสัมบูรณ์เป็นของเครื่องนี้ ไม่ควรเทียบข้ามเครื่องโดยตรง ให้ดู Δ% และทิศทาง"
    )
    lines.append("")

    lines.append("## ไฟล์ผลลัพธ์ / Artifacts")
    lines.append("")
    lines.append(f"- โฟลเดอร์ผลลัพธ์: `{meta.get('run_dir', '?')}`")
    lines.append("- `summary.json` — ข้อมูลดิบทุก run (external/internal/load/startup/shutdown) + ผลเปรียบเทียบ")
    lines.append("- `report.md` — รายงานนี้")
    lines.append("- `logs/<target>/r<repeat>_<scenario>.log` — log เซิร์ฟเวอร์แต่ละ run")
    lines.append("")
    return "\n".join(lines)


def render_console_summary(summary: dict) -> str:
    comparison = summary.get("comparison", {})
    lines: list[str] = []
    if not comparison.get("available"):
        lines.append("Comparison not available: " + str(comparison.get("reason")))
        return "\n".join(lines)
    score = comparison["scorecard"]
    lines.append("")
    lines.append("Dimension scorecard (median of repeats, Δ% = ours vs Purpur):")
    lines.append(
        f"{'Dimension':<32} {'HybridMC':>10} {'Purpur':>8} {'Tie':>4}  {'Winner':<12} Headline"
    )
    for dim in comparison["dimensions"]:
        winner = {OURS: "HybridMC-RS", THEIRS: "Purpur", "tie": "tie"}.get(
            dim["winner"], dim["winner"]
        )
        lines.append(
            f"{dim['id']:<32} {dim['wins'][OURS]:>10} {dim['wins'][THEIRS]:>8} {dim['ties']:>4}  "
            f"{winner:<12} {_highlight(dim)}"
        )
    lines.append("")
    lines.append(
        f"Metrics total: HybridMC-RS {score[OURS]['metrics_won']} wins · "
        f"Purpur {score[THEIRS]['metrics_won']} wins · {score['metrics_tied']} ties"
    )
    lines.append(
        f"Dimensions: HybridMC-RS {score[OURS]['dimensions_won']} · "
        f"Purpur {score[THEIRS]['dimensions_won']} · tie {score['dimensions_tied']} · "
        f"insufficient data {score['dimensions_insufficient']}"
    )
    return "\n".join(lines)
