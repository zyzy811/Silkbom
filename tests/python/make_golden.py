#!/usr/bin/env python3
"""Generate normalized BoardIR golden IR + IBOM golden from the Rust parser.

Since 2026-11-22 the golden fixtures are produced by the pure-Rust chain only:

    silkbom parse <primary.brd> <ir>          # Rust BRD parser -> BoardIR
    silkbom project <normalized_ir> <ibom>    # Rust projection boundary

The C++ brd2ir is no longer a golden source; only the pure-Rust chain produces
fixtures. The golden must have a single authoritative producer.
`CARGO_TARGET_DIR` is honoured so the isolated build cache used by verification
is never mixed with a stale `target` binary.

Normalization keeps the fixture deterministic and reproducible:
  source.file_name -> <INPUT>, file_size -> 0, parsed_at -> <TIMESTAMP>
  board.title -> <sample name> (default beaglebone_ai for the primary fixture).

Set GOLD_BOARD=<sample name> to generate a parallel golden pair for another
curated board.
"""
import json
import os
import tempfile
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent.parent
MANIFEST = ROOT / "tests" / "samples_manifest.json"
GOLD_BOARD = os.environ.get("GOLD_BOARD", "beaglebone_ai")
GOLD_IR = ROOT / "tests" / "golden" / f"board_ir_{GOLD_BOARD}.json"
GOLD_IBOM = ROOT / "tests" / "golden" / f"ibom_{GOLD_BOARD}.json"
TARGET_DIR = Path(os.environ.get("CARGO_TARGET_DIR", str(ROOT / "rust" / "target")))
SILKBOM = TARGET_DIR / "release" / (
    "silkbom_cli.exe" if sys.platform == "win32" else "silkbom_cli")


def named_brd(name):
    data = json.loads(MANIFEST.read_text(encoding="utf-8"))
    for s in data["samples"]:
        if name in (s.get("name"), s.get("group")):
            return ROOT / "data" / "samples" / s["path"], s["name"]
    raise SystemExit(f"sample {name!r} not found in manifest")


def normalize(ir, title):
    ir["source"]["file_name"] = "<INPUT>"
    ir["source"]["file_size"] = 0
    ir["source"]["parsed_at"] = "<TIMESTAMP>"
    ir["board"]["title"] = title
    return ir


def main():
    if not SILKBOM.exists():
        raise SystemExit(f"missing {SILKBOM}; run: cargo build --release --manifest-path Cargo.toml")
    # Golden identity must stay independent of manifest role: changing the
    # primary sample must never silently regenerate this fixture from a
    # different BRD.
    brd, title = named_brd(GOLD_BOARD)
    work_root = Path(os.environ.get(
        "SILKBOM_WORK",
        str(Path(tempfile.gettempdir()) / "silkbom-work"),
    ))
    work = work_root / "probe" if work_root.exists() else Path("dist")
    work.mkdir(parents=True, exist_ok=True)
    raw_ir = work / "golden_source_ir.json"
    norm_ir = work / "golden_norm_ir.json"

    subprocess.run([str(SILKBOM), "parse", str(brd), str(raw_ir)], check=True)
    ir = normalize(json.loads(raw_ir.read_text(encoding="utf-8")), title)
    norm_ir.write_text(json.dumps(ir, ensure_ascii=False, indent=1) + "\n", encoding="utf-8")
    GOLD_IR.write_text(json.dumps(ir, ensure_ascii=False, indent=1) + "\n", encoding="utf-8")

    # IBOM golden must come from the Rust mapper (Python mapper does not
    # rasterize text glyphs; a Python-projected golden breaks golden_equivalence).
    # Pin to mm: the golden is the stable mm projection contract, while the
    # CLI/GUI default `auto` follows each board's own declared unit (the main
    # sample is mil), which would otherwise make the reference drift.
    subprocess.run(
        [str(SILKBOM), "project", str(norm_ir), str(GOLD_IBOM), "--unit", "mm"],
        check=True,
    )
    text = GOLD_IBOM.read_text(encoding="utf-8")
    GOLD_IBOM.write_text(text if text.endswith("\n") else text + "\n", encoding="utf-8")

    print(f"wrote {GOLD_IR} ({GOLD_IR.stat().st_size} bytes)")
    print(f"wrote {GOLD_IBOM} ({GOLD_IBOM.stat().st_size} bytes)")
    return 0


if __name__ == "__main__":
    sys.exit(main())
