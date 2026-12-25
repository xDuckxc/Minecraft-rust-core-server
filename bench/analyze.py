#!/usr/bin/env python3
"""Data-science analysis & charts for benchkit results (pandas + matplotlib).

Reads a benchkit run directory (`summary.json`), flattens every run into a
pandas DataFrame, computes descriptive statistics and login-scaling
regressions, writes CSV tables and PNG figures, and renders a Thai narrative
report (`analysis/REPORT.md`).

The benchmark runner (`benchkit`) stays Python-stdlib-only; this analysis
layer is the only place that needs third-party packages:

    python3 -m pip install pandas numpy matplotlib

Usage:
    python3 bench/analyze.py bench/results/full
    python3 bench/analyze.py bench/results/smoke2 --out /tmp/smoke2-analysis
"""

from __future__ import annotations

import argparse
import sys
from pathlib import Path

try:
    import matplotlib

    matplotlib.use("Agg")
    import pandas as pd  # noqa: F401
except ImportError as exc:  # pragma: no cover - friendly hint
    print(
        "error: pandas, numpy and matplotlib are required for bench/analyze.py\n"
        "       install with: python3 -m pip install pandas numpy matplotlib\n"
        f"       ({exc})",
        file=sys.stderr,
    )
    raise SystemExit(2)

# Allow `python3 bench/analyze.py` to import the sibling package.
_BENCH_DIR = Path(__file__).resolve().parent
if str(_BENCH_DIR) not in sys.path:
    sys.path.insert(0, str(_BENCH_DIR))

from analysis_kit import charts, charts_extra, narrative  # noqa: E402
from analysis_kit.data import (  # noqa: E402
    build_capabilities_df,
    build_dimension_df,
    build_login_scaling_df,
    build_metrics_df,
    build_telemetry_df,
    flatten_runs,
    load_summary,
    resolve_targets,
)


def _write_csv(df, path: Path) -> Path:
    path.parent.mkdir(parents=True, exist_ok=True)
    df.to_csv(path, index=False)
    return path


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(
        description="Analyse benchkit results with pandas/matplotlib and render a report."
    )
    parser.add_argument(
        "run",
        help="benchkit run directory (containing summary.json) or path to summary.json",
    )
    parser.add_argument(
        "--out",
        default=None,
        help="output directory (default: <run_dir>/analysis)",
    )
    parser.add_argument(
        "--no-figures",
        action="store_true",
        help="skip PNG figure generation (CSV + REPORT.md only)",
    )
    args = parser.parse_args(argv)

    summary_path, summary = load_summary(args.run)
    run_dir = summary_path.parent
    out_dir = Path(args.out).expanduser().resolve() if args.out else run_dir / "analysis"
    tables_dir = out_dir / "tables"
    figures_dir = out_dir / "figures"
    tables_dir.mkdir(parents=True, exist_ok=True)
    figures_dir.mkdir(parents=True, exist_ok=True)

    runs_df = flatten_runs(summary)
    targets = resolve_targets(summary, runs_df)
    metrics_df = build_metrics_df(summary)
    dimension_df = build_dimension_df(summary)
    capabilities_df = build_capabilities_df(summary)
    login_scaling_df = build_login_scaling_df(runs_df)
    telemetry_df = build_telemetry_df(runs_df)

    tables = {
        "runs_flat.csv": runs_df,
        "metrics_comparison.csv": metrics_df,
        "dimension_scorecard.csv": dimension_df,
        "login_scaling.csv": login_scaling_df,
        "telemetry_by_scenario.csv": telemetry_df,
        "capabilities.csv": capabilities_df,
    }
    for name, df in tables.items():
        _write_csv(df, tables_dir / name)

    charts.setup_style()
    figures: dict[str, Path | None] = {}
    if not args.no_figures:
        chart_calls = [
            ("fig01_scorecard", lambda: charts.fig_scorecard(summary, runs_df, targets, figures_dir)),
            ("fig02_startup", lambda: charts.fig_startup(runs_df, targets, figures_dir)),
            ("fig03_idle", lambda: charts.fig_idle(runs_df, targets, figures_dir)),
            ("fig04_status_latency", lambda: charts.fig_status_latency(runs_df, targets, figures_dir)),
            ("fig05_status_throughput", lambda: charts.fig_status_throughput(runs_df, targets, figures_dir)),
            ("fig06_connection_churn", lambda: charts.fig_connection_churn(runs_df, targets, figures_dir)),
            ("fig07_login_scaling", lambda: charts_extra.fig_login_scaling(runs_df, targets, figures_dir)),
            ("fig08_memory_lifecycle", lambda: charts_extra.fig_memory_lifecycle(runs_df, targets, figures_dir)),
            ("fig09_internal_telemetry", lambda: charts_extra.fig_internal_telemetry(runs_df, targets, summary, figures_dir)),
            ("fig10_relative_gap", lambda: charts_extra.fig_relative_gap(metrics_df, figures_dir)),
            ("fig11_capability_matrix", lambda: charts_extra.fig_capability_matrix(summary, targets, figures_dir)),
        ]
        for name, fn in chart_calls:
            try:
                figures[name] = fn()
            except Exception as exc:  # keep going: one broken chart must not lose the report
                print(f"warning: {name} failed: {type(exc).__name__}: {exc}", file=sys.stderr)
                figures[name] = None

    report_path = out_dir / "REPORT.md"
    try:
        report = narrative.render_report(
            summary=summary,
            runs_df=runs_df,
            metrics_df=metrics_df,
            dimension_df=dimension_df,
            capabilities_df=capabilities_df,
            login_scaling_df=login_scaling_df,
            telemetry_df=telemetry_df,
            figures=figures,
            targets=targets,
            out_dir=out_dir,
            no_figures=args.no_figures,
        )
        report_path.write_text(report, encoding="utf-8")
    except Exception as exc:
        print(f"error: REPORT.md rendering failed: {type(exc).__name__}: {exc}", file=sys.stderr)
        raise

    ok_runs = int(runs_df["ok"].sum()) if not runs_df.empty else 0
    total_runs = int(len(runs_df))
    made_figs = [p for p in figures.values() if p is not None]
    print(f"benchkit analysis: {summary_path}")
    print(f"  runs          : {total_runs} ({ok_runs} ok), targets: {', '.join(targets)}")
    print(f"  tables        : {len(tables)} CSV -> {tables_dir}")
    if args.no_figures:
        print("  figures       : skipped (--no-figures)")
    else:
        print(f"  figures       : {len(made_figs)} PNG -> {figures_dir}")
    print(f"  report        : {report_path}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
