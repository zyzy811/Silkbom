#!/usr/bin/env python3
"""Official VALUE equivalence gate for V172 components.

exportJson stores each placed component's value in `components[].val`.  In the
BRD that value is the x03 field with `m_Hdr1 == 0x0002` on the x06 component
definition, reached through the definition's x07 instance chain.  This gate
runs the pure-Rust `brd2ir` path with no overlay and compares every refdes and
value against the official export, so character/length text heuristics cannot
silently return.
"""
import json
import os
import tempfile
import sys
from pathlib import Path

from board_ir_input import load_board_ir

ROOT = Path(__file__).resolve().parent.parent.parent
WORK = Path(os.environ.get(
    "SILKBOM_WORK",
    str(Path(tempfile.gettempdir()) / "silkbom-work"),
))
OFFICIAL = Path(os.environ.get(
    "SILKBOM_OFFICIAL_JSON",
    str(ROOT / "tests" / "golden" / "official" / "beaglebone_ai.raw.json"),
))
BRD = Path(os.environ.get(
    "PRIMARY_BRD",
    str(ROOT / "data/samples/Allegro/17.2/beaglebone_ai/beaglebone_ai.brd"),
))
OUT = WORK / "probe/value_oracle_equivalent.ir.json"
DEFAULT_BIN = Path(os.environ.get("CARGO_TARGET_DIR", str(ROOT / "rust" / "target"))) / "release" / (
    "silkbom_cli.exe" if sys.platform == "win32" else "silkbom_cli"
)
SILKBOM = Path(os.environ.get("SILKBOM_BIN", str(DEFAULT_BIN)))

PASS, FAIL = 0, 0


def check(name, ok, detail=""):
    global PASS, FAIL
    if ok:
        PASS += 1
        print(f"  PASS {name}: {detail}" if detail else f"  PASS {name}")
    else:
        FAIL += 1
        print(f"  FAIL {name}: {detail}")


def main():
    if not OFFICIAL.exists():
        check("official exportJson oracle present", False, str(OFFICIAL))
        return 1
    if not SILKBOM.exists():
        check("Rust delivery binary present", False, str(SILKBOM))
        return 1

    rust = load_board_ir(BRD, SILKBOM, OUT)

    official = json.loads(OFFICIAL.read_text(encoding="utf-8"))

    official_values = {
        str(c["ref"]).strip(): c["val"]
        for c in official["components"]
        if c.get("ref") and isinstance(c.get("val"), str)
    }
    rust_components = rust["components"]
    rust_by_ref = {c["refdes"]: c for c in rust_components}

    check("official exportJson has component VALUE oracle",
          len(official_values) >= 400, f"{len(official_values)} components")
    check("Rust BoardIR has placed components",
          len(rust_by_ref) >= 400, f"{len(rust_by_ref)} components")

    missing = sorted(set(official_values) - set(rust_by_ref))
    check("every official refdes exists in Rust BoardIR",
          not missing, f"missing={missing[:8]}")

    bad = []
    properties_bad = []
    for ref, value in official_values.items():
        comp = rust_by_ref.get(ref)
        if not comp:
            continue
        if comp.get("value") != value:
            if len(bad) < 10:
                bad.append((ref, comp.get("value"), value))
        prop = next(
            (p for p in comp.get("properties", []) if p.get("key") == "VALUE"),
            None,
        )
        if (prop is None or prop.get("value") != value
                or prop.get("source") != "BrdComponentField"):
            if len(properties_bad) < 10:
                properties_bad.append((ref, prop))

    check("every Rust component VALUE equals official exportJson",
          not bad, f"examples={bad}")
    check("BoardIR VALUE property is a structural BRD field",
          not properties_bad, f"examples={properties_bad}")

    print(f"value parity: {len(official_values)} official components checked")
    return 1 if FAIL else 0


if __name__ == "__main__":
    sys.exit(main())
