"""Command-line interface for the standalone benchmark system."""

from __future__ import annotations

import argparse
import dataclasses
import json
import shlex
import subprocess
import sys
import time
from pathlib import Path

from . import __version__
from .report import render_console_summary, render_markdown
from .runner import BenchmarkConfig, ScenarioSpec, run_benchmark
from .sampler import system_info
from .scoring import DIMENSIONS, FEATURE_LABELS, build_comparison
from .targets import CAPABILITIES, RunSettings, ensure_purpur_jar, make_targets

ALL_SCENARIO_KINDS = [
    "idle",
    "status_latency",
    "status_throughput",
    "connection_churn",
    "login_hold",
]

SCENARIO_HELP = {
    "idle": "ไม่มีไคลเอนต์: วัด RSS/CPU/MSPT ตอนว่าง (20 TPS)",
    "status_latency": "1 ไคลเอนต์ยิง status ping/pong ต่อเนื่อง: วัด latency P50/P95/P99",
    "status_throughput": "หลาย worker ยิง connect→status→ping→close พร้อมกัน: วัด ops/s และ latency ใต้โหลด",
    "connection_churn": "หลาย worker เปิด-ปิด connection ถี่: วัด ops/s, error rate และ recovery probe หลังโหลด",
    "login_hold": "บอต offline-mode เข้าเกมถึง play พร้อมกันแล้วถือค้างไว้: วัด login latency, RSS, CPU, MSPT, การคืน RAM หลังปิด",
}


def _repo_root() -> Path:
    return Path(__file__).resolve().parents[2]


def _java_version(java: str) -> str | None:
    try:
        proc = subprocess.run(
            [java, "-version"], capture_output=True, text=True, timeout=10, check=False
        )
    except (OSError, subprocess.SubprocessError):
        return None
    text = (proc.stderr or "") + (proc.stdout or "")
    for line in text.splitlines():
        line = line.strip()
        if line:
            return line
    return None


def _parse_int_list(text: str | None) -> list[int]:
    if not text:
        return []
    values: list[int] = []
    for part in text.split(","):
        part = part.strip()
        if not part:
            continue
        value = int(part)
        if value <= 0:
            raise argparse.ArgumentTypeError(f"player count must be > 0: {value}")
        values.append(value)
    return values


def _target_list(text: str) -> list[str]:
    keys = [part.strip() for part in text.split(",") if part.strip()]
    for key in keys:
        if key not in ("hybridmc", "purpur"):
            raise argparse.ArgumentTypeError(f"unknown target {key!r} (use hybridmc,purpur)")
    return keys


def _scenario_kinds(text: str) -> list[str]:
    if text in ("all", "default"):
        return list(ALL_SCENARIO_KINDS)
    kinds = [part.strip() for part in text.split(",") if part.strip()]
    for kind in kinds:
        if kind not in ALL_SCENARIO_KINDS:
            raise argparse.ArgumentTypeError(
                f"unknown scenario {kind!r} (choose from {', '.join(ALL_SCENARIO_KINDS)})"
            )
    return kinds


def _build_scenarios(kinds: list[str], players: int, player_steps_text: str | None) -> list[ScenarioSpec]:
    specs: list[ScenarioSpec] = []
    steps = _parse_int_list(player_steps_text)
    for kind in ALL_SCENARIO_KINDS:
        if kind not in kinds:
            continue
        if kind == "login_hold":
            counts = steps if steps else [players]
            for count in counts:
                name = "login_hold" if len(counts) == 1 else f"login_hold_{count}p"
                specs.append(
                    ScenarioSpec(
                        name=name,
                        kind="login_hold",
                        players=count,
                        label=f"login_hold ({count} players)",
                    )
                )
        else:
            specs.append(ScenarioSpec(name=kind, kind=kind, label=kind))
    return specs


def _write_json(path: Path, payload: dict) -> None:
    tmp = path.with_suffix(path.suffix + ".tmp")
    tmp.write_text(json.dumps(payload, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
    tmp.replace(path)


def _make_meta(
    run_dir: Path,
    targets: dict,
    settings: RunSettings,
    cfg: BenchmarkConfig,
    java_version: str | None,
) -> dict:
    return {
        "tool": "benchkit",
        "tool_version": __version__,
        "generated_at": time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime()),
        "run_id": run_dir.name,
        "run_dir": str(run_dir),
        "command": " ".join(shlex.quote(part) for part in sys.argv),
        "host": system_info(),
        "java_version": java_version,
        "settings": dataclasses.asdict(settings),
        "benchmark": {
            "repeats": cfg.repeats,
            "status_workers": cfg.status_workers,
            "churn_workers": cfg.churn_workers,
            "idle_seconds": cfg.idle_seconds,
            "latency_seconds": cfg.latency_seconds,
            "throughput_seconds": cfg.throughput_seconds,
            "churn_seconds": cfg.churn_seconds,
            "hold_seconds": cfg.hold_seconds,
            "cooldown_seconds": cfg.cooldown_seconds,
            "settle_seconds": cfg.settle_seconds,
            "join_timeout_seconds": cfg.join_timeout_seconds,
            "shutdown_timeout_seconds": cfg.shutdown_timeout_seconds,
            "scenarios": [dataclasses.asdict(s) for s in cfg.scenarios],
        },
        "targets": {key: target.info() for key, target in targets.items()},
    }


def _summarize_final(
    run_dir: Path,
    meta: dict,
    runs: list[dict],
    cfg: BenchmarkConfig,
    target_keys: list[str],
) -> dict:
    comparison = build_comparison(runs, cfg, target_keys)
    summary = {
        "schema_version": 1,
        "meta": meta,
        "runs": runs,
        "comparison": comparison,
    }
    _write_json(run_dir / "summary.json", summary)
    (run_dir / "report.md").write_text(render_markdown(summary), encoding="utf-8")
    return summary


def cmd_run(args: argparse.Namespace) -> int:
    root = _repo_root()
    if args.build:
        print("Building release binary: cargo build --release -p mc_server ...", flush=True)
        subprocess.run(
            ["cargo", "build", "--release", "-p", "mc_server"], cwd=root, check=True
        )

    target_keys = args.targets
    try:
        targets = make_targets(args, root)
    except (FileNotFoundError, ValueError) as exc:
        print(f"error: {exc}", file=sys.stderr)
        return 2

    scenarios = _build_scenarios(
        args.scenarios, args.players, args.player_steps
    )
    if not scenarios:
        print("error: no scenarios selected", file=sys.stderr)
        return 2

    jvm_args = shlex.split(args.purpur_jvm_args) if args.purpur_jvm_args else []
    settings = RunSettings(
        host="127.0.0.1",
        view_distance=args.view_distance,
        max_players=args.max_players,
        compression_threshold=args.compression_threshold,
        startup_timeout=args.startup_timeout,
        warmup_seconds=args.warmup_seconds,
        purpur_jvm_args=jvm_args,
        java=args.java,
    )
    if args.quick:
        cfg = BenchmarkConfig(
            scenarios=scenarios,
            repeats=1,
            status_workers=args.status_workers,
            churn_workers=args.churn_workers,
            idle_seconds=min(args.idle_seconds, 4.0),
            latency_seconds=min(args.latency_seconds, 2.0),
            throughput_seconds=min(args.throughput_seconds, 5.0),
            churn_seconds=min(args.churn_seconds, 4.0),
            hold_seconds=min(args.hold_seconds, 5.0),
            cooldown_seconds=min(args.cooldown_seconds, 3.0),
            settle_seconds=0.3,
            join_timeout_seconds=args.join_timeout,
            shutdown_timeout_seconds=args.shutdown_timeout,
        )
        settings.warmup_seconds = min(args.warmup_seconds, 1.0)
    else:
        cfg = BenchmarkConfig(
            scenarios=scenarios,
            repeats=args.repeats,
            status_workers=args.status_workers,
            churn_workers=args.churn_workers,
            idle_seconds=args.idle_seconds,
            latency_seconds=args.latency_seconds,
            throughput_seconds=args.throughput_seconds,
            churn_seconds=args.churn_seconds,
            hold_seconds=args.hold_seconds,
            cooldown_seconds=args.cooldown_seconds,
            join_timeout_seconds=args.join_timeout,
            shutdown_timeout_seconds=args.shutdown_timeout,
        )

    if args.output:
        run_dir = Path(args.output).expanduser().resolve()
    else:
        stamp = time.strftime("%Y%m%d-%H%M%S", time.gmtime())
        run_dir = root / "bench" / "results" / stamp
    run_dir.mkdir(parents=True, exist_ok=True)
    java_version = _java_version(settings.java)
    meta = _make_meta(run_dir, targets, settings, cfg, java_version)
    _write_json(run_dir / "meta.json", meta)

    print(f"HybridMC-RS benchmark run {meta['run_id']} -> {run_dir}", flush=True)
    print(
        f"Targets: {', '.join(t.label for t in targets.values())} | scenarios: "
        f"{', '.join(s.name for s in scenarios)} | repeats: {cfg.repeats}",
        flush=True,
    )

    def on_progress(runs_so_far: list[dict]) -> None:
        # Incremental checkpoint so an interrupted run keeps its raw data.
        _write_json(
            run_dir / "summary.json",
            {
                "schema_version": 1,
                "meta": meta,
                "runs": runs_so_far,
                "comparison": build_comparison(runs_so_far, cfg, target_keys),
                "partial": True,
            },
        )

    runs = run_benchmark(
        targets,
        settings,
        cfg,
        run_dir,
        progress=lambda message: print(message, flush=True),
        on_progress=on_progress,
    )
    summary = _summarize_final(run_dir, meta, runs, cfg, target_keys)
    print(render_console_summary(summary), flush=True)
    print("", flush=True)
    print(f"Report:  {run_dir / 'report.md'}", flush=True)
    print(f"Summary: {run_dir / 'summary.json'}", flush=True)
    print(f"Logs:    {run_dir / 'logs'}", flush=True)
    return 0


def cmd_list(_args: argparse.Namespace) -> int:
    print("Targets:")
    for key, caps in CAPABILITIES.items():
        supported = ", ".join(name for name, ok in caps.items() if ok)
        print(f"  - {key}: {supported}")
    print("\nScenarios:")
    for kind in ALL_SCENARIO_KINDS:
        print(f"  - {kind}: {SCENARIO_HELP[kind]}")
    print("\nDimensions:")
    for dim in DIMENSIONS:
        print(f"  - {dim['id']}: {dim['title']} / {dim['title_th']}")
    print("\nShared surface compared now: status ping, offline login -> play, held idle sessions, churn.")
    print("Not comparable yet (HybridMC-RS missing): vanilla join, chunks/Join Game, world simulation, plugins.")
    print("Feature keys:", ", ".join(FEATURE_LABELS.keys()))
    return 0


def cmd_check(args: argparse.Namespace) -> int:
    root = _repo_root()
    print("Host:", json.dumps(system_info(), ensure_ascii=False))
    print("Java:", _java_version(args.java) or "NOT FOUND")
    binary = Path(args.hybrid_binary) if args.hybrid_binary else root / "target" / "release" / "mc_server"
    if not binary.is_absolute():
        binary = (root / binary).resolve()
    print("HybridMC-RS binary:", binary, "OK" if binary.is_file() else "MISSING (run: cargo build --release -p mc_server)")
    try:
        jar = ensure_purpur_jar(
            root / "bench" / ".cache", args.purpur_version, allow_download=not args.no_download
        )
        print("Purpur jar:", jar, "OK")
    except Exception as exc:  # noqa: BLE001
        print("Purpur jar: NOT AVAILABLE:", exc)
    return 0


def cmd_render(args: argparse.Namespace) -> int:
    summary_path = Path(args.summary).expanduser().resolve()
    summary = json.loads(summary_path.read_text(encoding="utf-8"))
    markdown = render_markdown(summary)
    out_path = Path(args.out).expanduser().resolve() if args.out else summary_path.with_name("report.md")
    out_path.write_text(markdown, encoding="utf-8")
    print(render_console_summary(summary))
    print(f"\nReport written: {out_path}")
    return 0


def build_parser() -> argparse.ArgumentParser:
    parser = argparse.ArgumentParser(
        prog="compare.py",
        description=(
            "Standalone performance benchmark: HybridMC-RS vs other Minecraft servers (Purpur). "
            "Uses only the Python standard library."
        ),
    )
    parser.add_argument("--version", action="version", version=f"benchkit {__version__}")
    sub = parser.add_subparsers(dest="command")

    run_p = sub.add_parser("run", help="run benchmark scenarios and write report.md + summary.json")
    run_p.add_argument("--targets", type=_target_list, default=["hybridmc", "purpur"],
                       help="comma list: hybridmc,purpur (default both)")
    run_p.add_argument("--scenarios", type=_scenario_kinds, default=list(ALL_SCENARIO_KINDS),
                       help="all | comma list: " + ", ".join(ALL_SCENARIO_KINDS))
    run_p.add_argument("--repeats", type=int, default=3, help="measurement repeats per target/scenario (default 3)")
    run_p.add_argument("--quick", action="store_true", help="fast smoke profile: 1 repeat + shorter windows")
    run_p.add_argument("--players", type=int, default=30, help="bot count for login_hold (default 30)")
    run_p.add_argument("--player-steps", default=None,
                       help="optional comma list e.g. 10,30,60 to run login_hold at several player counts")
    run_p.add_argument("--status-workers", type=int, default=16, help="concurrent workers for status_throughput")
    run_p.add_argument("--churn-workers", type=int, default=16, help="concurrent workers for connection_churn")
    run_p.add_argument("--idle-seconds", type=float, default=6.0)
    run_p.add_argument("--latency-seconds", type=float, default=3.0)
    run_p.add_argument("--throughput-seconds", type=float, default=8.0)
    run_p.add_argument("--churn-seconds", type=float, default=6.0)
    run_p.add_argument("--hold-seconds", type=float, default=8.0)
    run_p.add_argument("--cooldown-seconds", type=float, default=5.0)
    run_p.add_argument("--join-timeout", type=float, default=60.0)
    run_p.add_argument("--shutdown-timeout", type=float, default=30.0)
    run_p.add_argument("--view-distance", type=int, default=8)
    run_p.add_argument("--max-players", type=int, default=60)
    run_p.add_argument("--compression-threshold", type=int, default=256)
    run_p.add_argument("--startup-timeout", type=float, default=120.0)
    run_p.add_argument("--warmup-seconds", type=float, default=3.0)
    run_p.add_argument("--hybrid-binary", default=None, help="path to mc_server binary (default target/release/mc_server)")
    run_p.add_argument("--build", action="store_true", help="run `cargo build --release -p mc_server` first")
    run_p.add_argument("--purpur-jar", default=None, help="path to Purpur jar (default bench/.cache/purpur-<version>.jar)")
    run_p.add_argument("--purpur-version", default="1.21.4")
    run_p.add_argument("--no-download", action="store_true", help="do not download Purpur jar when missing")
    run_p.add_argument("--java", default="java", help="java executable (default: java)")
    run_p.add_argument("--purpur-jvm-args", default="-Xms512M -Xmx2G",
                       help='JVM args for Purpur (default "-Xms512M -Xmx2G")')
    run_p.add_argument("--output", default=None, help="results directory (default bench/results/<UTC timestamp>)")

    sub.add_parser("list", help="list targets, scenarios, dimensions")

    check_p = sub.add_parser("check", help="check host/java/target prerequisites")
    check_p.add_argument("--hybrid-binary", default=None)
    check_p.add_argument("--purpur-version", default="1.21.4")
    check_p.add_argument("--no-download", action="store_true")
    check_p.add_argument("--java", default="java")

    render_p = sub.add_parser("render", help="regenerate report.md from an existing summary.json")
    render_p.add_argument("summary")
    render_p.add_argument("--out", default=None)
    return parser


def main(argv: list[str] | None = None) -> int:
    parser = build_parser()
    args = parser.parse_args(argv)
    if args.command is None:
        parser.print_help()
        return 1
    if args.command == "run":
        return cmd_run(args)
    if args.command == "list":
        return cmd_list(args)
    if args.command == "check":
        return cmd_check(args)
    if args.command == "render":
        return cmd_render(args)
    parser.print_help()
    return 1
