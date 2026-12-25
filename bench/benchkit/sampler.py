"""OS-level process sampling (RSS + CPU time) independent of server telemetry.

Linux reads `/proc/<pid>/status` and `/proc/<pid>/stat`; macOS uses `ps`.
All values are converted to bytes / seconds so both targets are comparable.
"""

from __future__ import annotations

import os
import platform
import re
import subprocess
import sys
import threading
import time
from dataclasses import dataclass


@dataclass
class Sample:
    t: float
    rss_bytes: int | None
    cpu_seconds: float | None
    threads: int | None = None


def _parse_ps_cputime(text: str) -> float | None:
    """Parse BSD `ps -o cputime` output: [[dd-]hh:]mm:ss.xx."""
    text = text.strip()
    if not text:
        return None
    days = 0
    if "-" in text:
        day_part, _, text = text.partition("-")
        try:
            days = int(day_part)
        except ValueError:
            return None
    parts = text.split(":")
    try:
        if len(parts) == 3:
            hours, minutes, seconds = int(parts[0]), int(parts[1]), float(parts[2])
        elif len(parts) == 2:
            hours, minutes, seconds = 0, int(parts[0]), float(parts[1])
        else:
            return None
    except ValueError:
        return None
    return days * 86400.0 + hours * 3600.0 + minutes * 60.0 + seconds


def read_process_sample(pid: int) -> tuple[int | None, float | None, int | None]:
    """Return (rss_bytes, cpu_seconds, threads) for one process."""
    if sys.platform.startswith("linux"):
        rss_bytes: int | None = None
        threads: int | None = None
        try:
            with open(f"/proc/{pid}/status", "r", encoding="utf-8") as handle:
                for line in handle:
                    if line.startswith("VmRSS:"):
                        parts = line.split()
                        if len(parts) >= 2:
                            rss_bytes = int(parts[1]) * 1024
                    elif line.startswith("Threads:"):
                        parts = line.split()
                        if len(parts) >= 2:
                            threads = int(parts[1])
        except (OSError, ValueError):
            return None, None, None
        cpu_seconds: float | None = None
        try:
            with open(f"/proc/{pid}/stat", "r", encoding="utf-8") as handle:
                raw = handle.read()
            tail = raw.rsplit(")", 1)[-1].split()
            # tail[0] is state (field 3); utime=field14, stime=field15
            ticks = int(tail[11]) + int(tail[12])
            cpu_seconds = ticks / os.sysconf("SC_CLK_TCK")
        except (OSError, ValueError, IndexError):
            cpu_seconds = None
        return rss_bytes, cpu_seconds, threads

    if sys.platform == "darwin":
        try:
            output = subprocess.run(
                ["ps", "-o", "rss=,cputime=", "-p", str(pid)],
                capture_output=True,
                text=True,
                timeout=5,
                check=False,
            )
        except (OSError, subprocess.SubprocessError):
            return None, None, None
        if output.returncode != 0:
            return None, None, None
        line = output.stdout.strip()
        if not line:
            return None, None, None
        parts = line.split()
        rss_bytes = None
        cpu_seconds = None
        try:
            rss_bytes = int(parts[0]) * 1024
        except (ValueError, IndexError):
            pass
        if len(parts) >= 2:
            cpu_seconds = _parse_ps_cputime(parts[1])
        return rss_bytes, cpu_seconds, None

    return None, None, None


def system_info() -> dict:
    info: dict = {
        "platform": platform.platform(),
        "system": platform.system(),
        "release": platform.release(),
        "machine": platform.machine(),
        "python": platform.python_version(),
        "cpu_count": os.cpu_count(),
        "cpu_model": None,
        "memory_gb": None,
    }
    try:
        if sys.platform == "darwin":
            for key, target in (("machdep.cpu.brand_string", "cpu_model"), ("hw.memsize", "mem")):
                out = subprocess.run(
                    ["sysctl", "-n", key], capture_output=True, text=True, timeout=5, check=False
                )
                value = out.stdout.strip()
                if value:
                    if target == "cpu_model":
                        info["cpu_model"] = value
                    else:
                        info["memory_gb"] = round(int(value) / (1024**3), 2)
        elif sys.platform.startswith("linux"):
            try:
                with open("/proc/cpuinfo", "r", encoding="utf-8") as handle:
                    for line in handle:
                        if line.startswith("model name"):
                            info["cpu_model"] = line.split(":", 1)[1].strip()
                            break
            except OSError:
                pass
            try:
                with open("/proc/meminfo", "r", encoding="utf-8") as handle:
                    for line in handle:
                        if line.startswith("MemTotal:"):
                            kb = int(line.split()[1])
                            info["memory_gb"] = round(kb / (1024**2), 2)
                            break
            except (OSError, ValueError, IndexError):
                pass
    except (OSError, subprocess.SubprocessError, ValueError):
        pass
    return info


class ProcessSampler:
    """Background sampler with explicit marks so each scenario gets a clean window."""

    def __init__(self, pid: int, interval: float = 0.2) -> None:
        self.pid = pid
        self.interval = interval
        self.samples: list[Sample] = []
        self._lock = threading.Lock()
        self._stop = threading.Event()
        self._thread = threading.Thread(target=self._run, name="process-sampler", daemon=True)

    def start(self) -> None:
        self._thread.start()

    def stop(self) -> None:
        self._stop.set()
        if self._thread.is_alive():
            self._thread.join(timeout=2.0)

    def _append(self, sample: Sample) -> None:
        with self._lock:
            self.samples.append(sample)

    def sample_once(self) -> Sample:
        rss, cpu, threads = read_process_sample(self.pid)
        sample = Sample(t=time.monotonic(), rss_bytes=rss, cpu_seconds=cpu, threads=threads)
        self._append(sample)
        return sample

    def mark(self) -> int:
        """Force a sample right now and return its index (segment boundary)."""
        self.sample_once()
        with self._lock:
            return len(self.samples) - 1

    def sample_at(self, index: int) -> Sample:
        with self._lock:
            return self.samples[index]

    def _run(self) -> None:
        while not self._stop.wait(self.interval):
            self.sample_once()

    def segment(self, start_index: int, end_index: int) -> dict:
        with self._lock:
            chunk = self.samples[start_index : end_index + 1]
        return summarize_samples(chunk)


def summarize_samples(samples: list[Sample]) -> dict:
    rss_values = [s.rss_bytes for s in samples if s.rss_bytes is not None]
    cpu_pairs = [(s.t, s.cpu_seconds) for s in samples if s.cpu_seconds is not None]
    out = {
        "wall_secs": None,
        "rss_first_mb": None,
        "rss_end_mb": None,
        "rss_avg_mb": None,
        "rss_peak_mb": None,
        "rss_min_mb": None,
        "rss_samples": len(rss_values),
        "cpu_seconds": None,
        "cpu_fraction": None,
        "threads_max": None,
    }
    if len(samples) >= 2:
        out["wall_secs"] = round(samples[-1].t - samples[0].t, 6)
    if rss_values:
        mib = 1024.0 * 1024.0
        out["rss_first_mb"] = round(rss_values[0] / mib, 3)
        out["rss_end_mb"] = round(rss_values[-1] / mib, 3)
        out["rss_avg_mb"] = round(sum(rss_values) / len(rss_values) / mib, 3)
        out["rss_peak_mb"] = round(max(rss_values) / mib, 3)
        out["rss_min_mb"] = round(min(rss_values) / mib, 3)
    threads = [s.threads for s in samples if s.threads is not None]
    if threads:
        out["threads_max"] = max(threads)
    if len(cpu_pairs) >= 2:
        dt = cpu_pairs[-1][0] - cpu_pairs[0][0]
        dcpu = cpu_pairs[-1][1] - cpu_pairs[0][1]
        if dcpu < 0:  # counter wrap/parse reset; ignore
            dcpu = 0.0
        out["cpu_seconds"] = round(dcpu, 4)
        if dt > 0:
            out["cpu_fraction"] = round(dcpu / dt, 5)
    return out
