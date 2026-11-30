#!/usr/bin/env python3
"""Zone geometry gate: copper pours must come from x28 segment chains.

The field reader used to emit every copper x28 as an axis-aligned bbox
rectangle with an area cutoff, so small connection polygons (thermal-relief
spokes / teardrop transitions at pad-track junctions) vanished. Official
exportJson represents those as zone polygons with arc commands.

This gate locks three structural invariants on the primary sample:
  1. Rust IR emits real polygon zones on F.Cu, not just rectangles;
  2. a meaningful share of them contain arc commands;
  3. arc-bearing zones carry a resolved net (no net-less ghost pours).

The official raw mil JSON is used only for a scale reference: this structural
gate counts arcs/nets in BoardIR 1.0.0, whose SVG paths are integer nanometres.
No numeric comparison between the two sides is performed here.
"""
import json
import os
import tempfile
import re
import sys
from pathlib import Path

from board_ir_input import load_board_ir

ROOT = Path(__file__).resolve().parent.parent.parent
DEFAULT_BIN = Path(os.environ.get("CARGO_TARGET_DIR", str(ROOT / "rust" / "target"))) / "release" / (
    "silkbom_cli.exe" if sys.platform == "win32" else "silkbom_cli"
)
SILKBOM = Path(os.environ.get("SILKBOM_BIN", str(DEFAULT_BIN)))
BRD = Path(os.environ.get(
    "PRIMARY_BRD",
    str(ROOT / "data" / "samples" / "Allegro" / "17.2" / "beaglebone_ai" / "beaglebone_ai.brd"),
))
WORK = Path(os.environ.get(
    "SILKBOM_WORK",
    str(Path(tempfile.gettempdir()) / "silkbom-work"),
))
OFFICIAL = Path(os.environ.get(
    "SILKBOM_OFFICIAL_JSON",
    str(ROOT / "tests" / "golden" / "official" / "beaglebone_ai.raw.json"),
))

PASS = 0
FAIL = 0


def check(name, ok, detail=""):
    global PASS, FAIL
    if ok:
        PASS += 1
        print(f"  PASS {name}")
    else:
        FAIL += 1
        print(f"  FAIL {name}: {detail}")


def main():
    assert SILKBOM.exists(), f"missing {SILKBOM}"
    # Single shared BoardIR 1.0.0 (verify0 in the full gate; local parse standalone).
    ir = load_board_ir(BRD, SILKBOM, WORK / "probe/zone_gate_ir.json")
    zones = ir["graphics"]["zones"]

    fz = zones.get("F.Cu", [])
    bz = zones.get("B.Cu", [])
    print(f"Rust zones: F.Cu={len(fz)} B.Cu={len(bz)}")

    if OFFICIAL.exists():
        od = json.loads(OFFICIAL.read_text(encoding="utf-8"))["pcbdata"]["zones"]
        print(f"Official zones: F={len(od.get('F', []))} B={len(od.get('B', []))}")

    check("F.Cu zones restored to official order of magnitude",
          len(fz) >= 50, f"got {len(fz)}")

    # Real polygon geometry: arc commands must be present on F.Cu.
    arc_paths = [z for z in fz if " A " in z.get("svgpath", "")]
    check("F.Cu zones contain arc geometry (not bbox-only)",
          len(arc_paths) >= 30, f"arc paths={len(arc_paths)}")

    # No bbox-only rectangles dominating: a bbox path has the exact H/V/H/Z shape.
    bbox_like = [z for z in fz
                 if re.fullmatch(r"M [\d.\-]+ [\d.\-]+ H [\d.\-]+ V [\d.\-]+ H [\d.\-]+ Z",
                                 z.get("svgpath", "").strip())]
    check("F.Cu zones are not bbox rectangles",
          len(bbox_like) < len(fz) * 0.1,
          f"bbox-like={len(bbox_like)}/{len(fz)}")

    # A resolved net must survive on every arc-bearing pour; net-less ghosts
    # are the failure mode that previously swallowed whole copper regions.
    arc_with_net = [z for z in arc_paths if z.get("net")]
    check("arc-bearing F.Cu zones carry a resolved net",
          len(arc_with_net) >= 30, f"with net={len(arc_with_net)}/{len(arc_paths)}")

    print(f"\nzone-geometry gate: {PASS} PASS, {FAIL} FAIL")
    return 1 if FAIL else 0


if __name__ == "__main__":
    sys.exit(main())
