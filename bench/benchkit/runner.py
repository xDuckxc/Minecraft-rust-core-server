"""Scenario orchestration: fresh process per measurement, clean sampler windows."""

from __future__ import annotations

import signal
import socket
import subprocess
import time
from dataclasses import dataclass, field
from pathlib import Path

from . import loadgen
from .sampler import ProcessSampler
from .stats import round_floats
from .targets import (
    BaseTarget,
    Launch,
    RunSettings,
    log_size,
    read_log_after,
    wait_tcp,
)


@dataclass
class ScenarioSpec:
    name: str
    kind: str  # idle | status_latency | status_throughput | connection_churn | login_hold
    players: int = 0
    label: str = ""


@dataclass
class BenchmarkConfig:
    scenarios: list[ScenarioSpec] = field(default_factory=list)
    repeats: int = 3
    status_workers: int = 16
    churn_workers: int = 16
    idle_seconds: float = 6.0
    latency_seconds: float = 3.0
    throughput_seconds: float = 8.0
    churn_seconds: float = 6.0
    hold_seconds: float = 8.0
    cooldown_seconds: float = 5.0
    settle_seconds: float = 0.5
    join_timeout_seconds: float = 60.0
    shutdown_timeout_seconds: float = 30.0


def free_port(host: str = "127.0.0.1") -> int:
    with socket.socket(socket.AF_INET, socket.SOCK_STREAM) as sock:
        sock.bind((host, 0))
        return int(sock.getsockname()[1])


def stop_process(proc: subprocess.Popen, timeout: float) -> dict:
    """Send SIGTERM and measure graceful shutdown; force-kill after timeout."""
    if proc.poll() is not None:
        return {"shutdown_secs": 0.0, "exit_code": proc.returncode, "forced": False, "already_exited": True}
    started = time.perf_counter()
    try:
        proc.send_signal(signal.SIGTERM)
    except ProcessLookupError:
        pass
    forced = False
    try:
        code = proc.wait(timeout=timeout)
    except subprocess.TimeoutExpired:
        forced = True
        proc.kill()
        code = proc.wait(timeout=10)
    return {
        "shutdown_secs": round(time.perf_counter() - started, 4),
        "exit_code": code,
        "forced": forced,
        "already_exited": False,
    }


def _common_result(sampler: ProcessSampler, m0: int, m1: int) -> dict:
    return sampler.segment(m0, m1)


def _internal(snap: dict) -> tuple[dict, dict, str | None]:
    """Return (normalized, raw, error) from a target snapshot without KeyErrors."""
    return snap.get("norm") or {}, snap.get("raw") or {}, snap.get("error")


def _scenario_idle(target, launch, sampler, settings, cfg, scenario, baseline) -> dict:
    time.sleep(cfg.settle_seconds)
    m0 = sampler.mark()
    t0 = time.monotonic()
    time.sleep(cfg.idle_seconds)
    t1 = time.monotonic()
    m1 = sampler.mark()
    ext = _common_result(sampler, m0, m1)
    snap = target.snapshot(launch, settings, previous=baseline, wait_fresh=True)
    norm, raw, internal_error = _internal(snap)
    return {
        "duration_secs": round(t1 - t0, 3),
        "external": ext,
        "internal": norm,
        "internal_raw": raw,
        "internal_error": internal_error,
        "load": {},
    }


def _scenario_status_latency(target, launch, sampler, settings, cfg, scenario, baseline) -> dict:
    time.sleep(cfg.settle_seconds)
    m0 = sampler.mark()
    t0 = time.perf_counter()
    cpu0 = time.process_time()
    load = loadgen.status_latency(settings.host, launch.port, cfg.latency_seconds)
    t1 = time.perf_counter()
    m1 = sampler.mark()
    elapsed = max(t1 - t0, 1e-9)
    load["client_cpu_fraction"] = round((time.process_time() - cpu0) / elapsed, 5)
    ext = _common_result(sampler, m0, m1)
    snap = target.snapshot(launch, settings, previous=baseline, wait_fresh=True)
    norm, raw, internal_error = _internal(snap)
    return {
        "duration_secs": round(elapsed, 3),
        "external": ext,
        "internal": norm,
        "internal_raw": raw,
        "internal_error": internal_error,
        "load": load,
    }


def _scenario_status_throughput(target, launch, sampler, settings, cfg, scenario, baseline) -> dict:
    time.sleep(cfg.settle_seconds)
    m0 = sampler.mark()
    t0 = time.perf_counter()
    cpu0 = time.process_time()
    load = loadgen.status_throughput(
        settings.host, launch.port, cfg.status_workers, cfg.throughput_seconds
    )
    t1 = time.perf_counter()
    m1 = sampler.mark()
    elapsed = max(t1 - t0, 1e-9)
    load["client_cpu_fraction"] = round((time.process_time() - cpu0) / elapsed, 5)
    ext = _common_result(sampler, m0, m1)
    snap = target.snapshot(launch, settings, previous=baseline, wait_fresh=True)
    norm, raw, internal_error = _internal(snap)
    return {
        "duration_secs": round(elapsed, 3),
        "external": ext,
        "internal": norm,
        "internal_raw": raw,
        "internal_error": internal_error,
        "load": load,
    }


def _scenario_connection_churn(target, launch, sampler, settings, cfg, scenario, baseline) -> dict:
    time.sleep(cfg.settle_seconds)
    m0 = sampler.mark()
    t0 = time.perf_counter()
    cpu0 = time.process_time()
    load = loadgen.connection_churn(
        settings.host, launch.port, cfg.churn_workers, cfg.churn_seconds
    )
    t1 = time.perf_counter()
    m1 = sampler.mark()
    elapsed = max(t1 - t0, 1e-9)
    load["client_cpu_fraction"] = round((time.process_time() - cpu0) / elapsed, 5)
    ext = _common_result(sampler, m0, m1)
    snap = target.snapshot(launch, settings, previous=baseline, wait_fresh=True)
    norm, raw, internal_error = _internal(snap)
    return {
        "duration_secs": round(elapsed, 3),
        "external": ext,
        "internal": norm,
        "internal_raw": raw,
        "internal_error": internal_error,
        "load": load,
    }


def _scenario_login_hold(target, launch, sampler, settings, cfg, scenario, baseline) -> dict:
    players = scenario.players
    time.sleep(cfg.settle_seconds)
    base_mark = sampler.mark()
    base_sample = sampler.sample_at(base_mark)
    baseline_rss_mb = (
        round(base_sample.rss_bytes / (1024.0 * 1024.0), 3)
        if base_sample.rss_bytes is not None
        else None
    )

    controller = loadgen.LoginController(
        settings.host, launch.port, players, timeout=cfg.join_timeout_seconds
    )
    join_started = time.perf_counter()
    controller.start()
    join_elapsed, all_done = controller.wait_for_logins(cfg.join_timeout_seconds)
    join_finished = time.perf_counter()
    join_mark = sampler.mark()
    join_ext = sampler.segment(base_mark, join_mark)
    progress_at_join_end = controller.snapshot_progress()

    hold_ext = None
    hold_internal = {"norm": {}, "raw": {}}
    hold_internal_error = None
    hold_actual_secs = 0.0
    hold_end_mark = join_mark
    if progress_at_join_end["ok"] > 0:
        hold_started = time.perf_counter()
        time.sleep(cfg.hold_seconds)
        # Sample internal telemetry while the bots are still connected.
        hold_internal = target.snapshot(launch, settings, previous=baseline, wait_fresh=True)
        hold_internal_error = hold_internal.get("error")
        hold_actual_secs = time.perf_counter() - hold_started
        hold_end_mark = sampler.mark()
        hold_ext = sampler.segment(join_mark, hold_end_mark)

    hold_end_sample = sampler.sample_at(hold_end_mark)
    hold_end_rss_mb = (
        round(hold_end_sample.rss_bytes / (1024.0 * 1024.0), 3)
        if hold_end_sample.rss_bytes is not None
        else None
    )

    release_started = time.perf_counter()
    controller.release()
    release_secs = time.perf_counter() - release_started
    results = list(controller.results)
    load = loadgen.summarize_bot_results(results, players, join_elapsed)
    load["join_wait_secs"] = round(join_elapsed, 4)
    load["join_wait_ended_after_timeout"] = not all_done
    load["join_segment"] = join_ext
    load["hold_segment"] = hold_ext
    load["players_at_join_end"] = progress_at_join_end
    load["measured_hold_secs"] = round(hold_actual_secs, 3)
    load["release_secs"] = round(release_secs, 4)
    load["cooldown_seconds"] = cfg.cooldown_seconds

    time.sleep(cfg.cooldown_seconds)
    cooldown_end_mark = sampler.mark()
    cooldown_ext = sampler.segment(hold_end_mark, cooldown_end_mark)
    total_ext = sampler.segment(base_mark, cooldown_end_mark)
    cooldown_sample = sampler.sample_at(cooldown_end_mark)
    cooldown_rss_mb = (
        round(cooldown_sample.rss_bytes / (1024.0 * 1024.0), 3)
        if cooldown_sample.rss_bytes is not None
        else None
    )
    peak_rss_mb = total_ext.get("rss_peak_mb")
    load["cooldown_segment"] = cooldown_ext
    load["total_segment"] = total_ext
    load["baseline_rss_mb"] = baseline_rss_mb
    load["hold_end_rss_mb"] = hold_end_rss_mb
    load["rss_after_cooldown_mb"] = cooldown_rss_mb
    load["peak_rss_mb"] = peak_rss_mb
    if hold_end_rss_mb is not None and baseline_rss_mb is not None and players > 0:
        load["rss_growth_per_player_mb"] = round((hold_end_rss_mb - baseline_rss_mb) / players, 3)
    else:
        load["rss_growth_per_player_mb"] = None
    if (
        cooldown_rss_mb is not None
        and baseline_rss_mb is not None
        and peak_rss_mb is not None
        and peak_rss_mb > baseline_rss_mb + 0.5
    ):
        load["cooldown_growth_retained_ratio"] = max(
            min((cooldown_rss_mb - baseline_rss_mb) / (peak_rss_mb - baseline_rss_mb), 1.0), 0.0
        )
    else:
        load["cooldown_growth_retained_ratio"] = None
    if cooldown_rss_mb is not None and peak_rss_mb:
        load["cooldown_retention_vs_peak_ratio"] = round(cooldown_rss_mb / peak_rss_mb, 4)

    elapsed_total = time.perf_counter() - join_started
    post_snap = target.snapshot(launch, settings, previous=baseline, wait_fresh=True)
    post_norm, _post_raw, post_error = _internal(post_snap)
    return {
        "duration_secs": round(elapsed_total, 3),
        "external": total_ext,
        "internal": hold_internal.get("norm") or {},
        "internal_raw": hold_internal.get("raw") or {},
        "internal_error": hold_internal_error or post_error,
        "post_cooldown_internal": post_norm,
        "load": load,
    }


_SCENARIOS = {
    "idle": _scenario_idle,
    "status_latency": _scenario_status_latency,
    "status_throughput": _scenario_status_throughput,
    "connection_churn": _scenario_connection_churn,
    "login_hold": _scenario_login_hold,
}


def run_scenario(
    target: BaseTarget,
    key: str,
    scenario: ScenarioSpec,
    repeat: int,
    settings: RunSettings,
    cfg: BenchmarkConfig,
    shared_dir: Path,
    logs_dir: Path,
) -> dict:
    port = free_port(settings.host)
    rcon_port = free_port(settings.host)
    while rcon_port == port:
        rcon_port = free_port(settings.host)
    log_path = logs_dir / key / f"r{repeat}_{scenario.name}.log"
    log_path.parent.mkdir(parents=True, exist_ok=True)
    launch: Launch = target.build_launch(shared_dir, port, rcon_port, log_path, settings)
    launch.log_offset = 0

    result: dict = {
        "scenario": scenario.name,
        "kind": scenario.kind,
        "players": scenario.players,
        "target": key,
        "repeat": repeat,
        "ok": False,
        "error": None,
        "log_file": str(log_path),
    }
    sampler: ProcessSampler | None = None
    log_handle = log_path.open("wb")
    proc: subprocess.Popen | None = None
    try:
        t_spawn = time.perf_counter()
        proc = subprocess.Popen(
            launch.cmd,
            cwd=str(launch.cwd),
            env=launch.env,
            stdout=log_handle,
            stderr=subprocess.STDOUT,
            stdin=subprocess.DEVNULL,
        )
        tcp_secs = wait_tcp(settings.host, port, proc, settings.startup_timeout)
        ready = target.wait_ready(launch, proc, t_spawn, tcp_secs, settings)
        result["startup"] = ready
        sampler = ProcessSampler(proc.pid, interval=0.2)
        sampler.start()
        result["pid"] = proc.pid
        target.warmup(launch)
        deadline = time.perf_counter() + settings.warmup_seconds
        while time.perf_counter() < deadline:
            if proc.poll() is not None:
                raise RuntimeError(f"server exited during warmup with code {proc.returncode}")
            time.sleep(0.05)
        baseline = target.snapshot(launch, settings, wait_fresh=False)
        launch.log_offset = log_size(log_path)
        payload = _SCENARIOS[scenario.kind](
            target, launch, sampler, settings, cfg, scenario, baseline
        )
        result.update(payload)
        result["ok"] = True
    except Exception as exc:  # keep the benchmark running for other scenarios
        result["error"] = f"{type(exc).__name__}: {exc}"
        try:
            result["log_tail"] = read_log_after(log_path, max(log_size(log_path) - 2000, 0))
        except Exception:
            pass
    finally:
        if proc is not None:
            result["shutdown"] = stop_process(proc, cfg.shutdown_timeout_seconds)
        if sampler is not None:
            sampler.stop()
        log_handle.close()
        appended = read_log_after(log_path, launch.log_offset)
        log_info = target.analyze_log(appended)
        if log_info:
            result["log"] = log_info
    return round_floats(result, 4)


def run_benchmark(
    targets: dict[str, BaseTarget],
    settings: RunSettings,
    cfg: BenchmarkConfig,
    run_dir: Path,
    progress=print,
    on_progress=None,
) -> list[dict]:
    """Run all scenarios for all targets/repeats. Returns raw run records."""
    shared_dir = run_dir / "servers"
    logs_dir = run_dir / "logs"
    shared_dir.mkdir(parents=True, exist_ok=True)
    logs_dir.mkdir(parents=True, exist_ok=True)
    runs: list[dict] = []
    keys = list(targets.keys())
    total = len(keys) * len(cfg.scenarios) * cfg.repeats
    done = 0
    for repeat in range(cfg.repeats):
        order = list(keys)
        if repeat % 2 == 1:
            order.reverse()
        for key in order:
            target = targets[key]
            for scenario in cfg.scenarios:
                label = scenario.label or scenario.name
                progress(f"[{done + 1}/{total}] repeat {repeat + 1}/{cfg.repeats} | {target.label} | {label} ...")
                started = time.perf_counter()
                result = run_scenario(
                    target, key, scenario, repeat, settings, cfg, shared_dir, logs_dir
                )
                elapsed = time.perf_counter() - started
                runs.append(
                    {"repeat": repeat, "target": key, "scenario": scenario.name, "result": result}
                )
                done += 1
                if result.get("ok"):
                    ext = result.get("external") or {}
                    detail = ""
                    if scenario.kind == "status_throughput":
                        detail = f" ops/s={result['load'].get('ops_per_sec', 0):.0f}"
                    elif scenario.kind == "login_hold":
                        load = result.get("load", {})
                        detail = (
                            f" joined={load.get('succeeded')}/{load.get('players')}"
                            f" hold_rss={((load.get('hold_segment') or {}).get('rss_avg_mb') or 0):.1f}MB"
                        )
                    progress(
                        f"    ok in {elapsed:.1f}s | ready={result.get('startup', {}).get('ready_secs')}s"
                        f" | rss_avg={ext.get('rss_avg_mb')}MB cpu={ext.get('cpu_fraction')} cores{detail}"
                    )
                else:
                    progress(f"    FAILED in {elapsed:.1f}s: {result.get('error')}")
                if on_progress is not None:
                    on_progress(runs)
    return runs
