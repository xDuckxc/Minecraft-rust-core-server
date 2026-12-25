#!/usr/bin/env python3
"""Entry point: standalone HybridMC-RS vs Purpur performance comparison.

Examples:
    python3 bench/compare.py check
    python3 bench/compare.py run --build --quick
    python3 bench/compare.py run --repeats 3 --player-steps 10,30,60
    python3 bench/compare.py render bench/results/<run_id>/summary.json
"""

from __future__ import annotations

import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))

from benchkit.cli import main  # noqa: E402

if __name__ == "__main__":
    raise SystemExit(main())
