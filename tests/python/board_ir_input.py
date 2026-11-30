#!/usr/bin/env python3
"""Shared BoardIR 1.0.0 loader for the official oracles.

The three official oracles consume the *same* primary BRD's fixed-nm BoardIR.
Running ``silkbom parse`` three times produced three byte-identical 9.9 MB IR
files; build.sh now generates one IR in verify0 and passes its path via
``SILKBOM_IR``. Every oracle reads that single copy.

A standalone invocation without the env var still parses the BRD into its own
fallback path, so each oracle remains independently runnable. This module is
pure I/O: it never rescales the IR, and it does not alter the checks any oracle
performs.
"""
import json
import os
import subprocess
from pathlib import Path


def load_board_ir(brd: Path, silkbom: Path, fallback_out: Path) -> dict:
    """Return the primary BRD's BoardIR 1.0.0 as a parsed dict.

    Prefers the shared IR built once by ``build.sh --verify``. Falls back to a
    local parse when the env var is absent or the file is missing, keeping
    standalone ``python tests/test_*.py`` runs working.
    """
    shared = os.environ.get("SILKBOM_IR")
    if shared and Path(shared).is_file():
        return json.loads(Path(shared).read_text(encoding="utf-8"))

    fallback_out.parent.mkdir(parents=True, exist_ok=True)
    subprocess.run(
        [str(silkbom), "parse", str(brd), str(fallback_out)],
        check=True,
        stdout=subprocess.DEVNULL,
    )
    return json.loads(fallback_out.read_text(encoding="utf-8"))
