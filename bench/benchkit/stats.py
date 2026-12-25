"""Small statistics helpers shared by load generators and reports."""

from __future__ import annotations

import math
from collections import Counter


def percentile(sorted_values: list[float], pct: float) -> float:
    """Nearest-rank percentile (matches `mc_server::analysis::percentile`)."""
    if not sorted_values:
        return 0.0
    clamped = min(max(pct, 0.0), 100.0)
    rank = math.ceil((clamped / 100.0) * len(sorted_values))
    index = min(max(rank - 1, 0), len(sorted_values) - 1)
    return sorted_values[index]


def summarize(values: list[float]) -> dict:
    """Return count/mean/min/percentiles/max for raw samples."""
    if not values:
        return {"count": 0}
    ordered = sorted(values)
    total = sum(ordered)
    return {
        "count": len(ordered),
        "mean": total / len(ordered),
        "min": ordered[0],
        "p50": percentile(ordered, 50.0),
        "p95": percentile(ordered, 95.0),
        "p99": percentile(ordered, 99.0),
        "max": ordered[-1],
    }


def round_floats(obj: object, digits: int = 4) -> object:
    """Recursively round floats for compact, stable JSON output."""
    if isinstance(obj, float):
        if math.isnan(obj) or math.isinf(obj):
            return None
        return round(obj, digits)
    if isinstance(obj, dict):
        return {k: round_floats(v, digits) for k, v in obj.items()}
    if isinstance(obj, list):
        return [round_floats(v, digits) for v in obj]
    return obj


def median(values: list[float]) -> float | None:
    clean = sorted(v for v in values if v is not None and not math.isnan(v))
    if not clean:
        return None
    n = len(clean)
    mid = n // 2
    if n % 2:
        return clean[mid]
    return (clean[mid - 1] + clean[mid]) / 2.0


def error_counter() -> Counter:
    return Counter()
