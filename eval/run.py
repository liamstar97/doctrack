#!/usr/bin/env python3
"""Entry point for the doctrack vault evaluator. See eval/README.md."""

import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))

from doctrack_eval.cli import main  # noqa: E402

if __name__ == "__main__":
    sys.exit(main())
