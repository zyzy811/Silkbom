#!/usr/bin/env python3
"""Manifest-driven, C++-free multi-sample guard.

Every supported sample in tests/samples_manifest.json must produce a
schema-valid BoardIR with stable structural invariants. This is the direct
regression guard for single-board assumptions that previously hid real bugs:
hardcoded nlayers=4 and the x3B key-register clobber.

The primary board is dist/board_ir_rust.json; extra boards are written as
dist/<sample-name>_rust.json by build.sh --verify.
"""
import json
import math
import os
import sys
from pathlib import Path

import jsonschema

ROOT = Path(__file__).resolve().parent.parent.parent
OUT = Path(sys.argv[1]) if len(sys.argv) > 1 else ROOT / "dist"
SCHEMA = json.loads((ROOT / "schemas" / "board_ir.schema.json").read_text(encoding="utf-8"))
MANIFEST = json.loads((ROOT / "tests" / "samples_manifest.json").read_text(encoding="utf-8"))
PRIMARY_NAME = os.environ.get("PRIMARY_NAME", "beaglebone_ai")

PASS = 0
FAIL = 0
INFO = 0


def check(name, cond, detail=""):
    global PASS, FAIL
    if cond:
        PASS += 1
        print(f"  PASS {name}")
    else:
        FAIL += 1
        print(f"  FAIL {name}: {detail}")


def info(name, detail=""):
    global INFO
    INFO += 1
    print(f"  INFO {name}: {detail}")


def finite(v):
    return isinstance(v, (int, float)) and math.isfinite(v)


def structural(tag, ir):
    try:
        jsonschema.validate(ir, SCHEMA)
        check(f"{tag}: schema", True)
    except jsonschema.ValidationError as e:
        check(f"{tag}: schema", False, f"{e.message} @ {list(e.absolute_path)[:6]}")

    refs = [c["refdes"] for c in ir["components"]]
    check(f"{tag}: unique refdes", len(refs) == len(set(refs)),
          f"{len(refs)} components, {len(set(refs))} unique")
    bad_fps = [f.get("component_ref") for f in ir["footprints"]
               if f.get("component_ref") not in set(refs)]
    check(f"{tag}: footprint refs resolve", not bad_fps, f"bad={bad_fps[:5]}")

    ps_ids = {ps["id"] for ps in ir.get("padstacks", [])}
    bad_ps = [p.get("padstack") for f in ir["footprints"] for p in f.get("pads", [])
              if p.get("padstack") not in ps_ids]
    check(f"{tag}: padstack refs resolve", not bad_ps, f"bad={bad_ps[:5]}")

    bad_coords = []
    for f in ir["footprints"]:
        if not all(finite(x) for x in f.get("center", [0, 0])):
            bad_coords.append(f.get("component_ref"))
        for p in f.get("pads", []):
            if not all(finite(x) for x in p.get("pos", [0, 0])):
                bad_coords.append(f.get("component_ref"))
    check(f"{tag}: finite coordinates", not bad_coords, f"bad={bad_coords[:5]}")

    bad_layers = {c["layer"] for c in ir["components"]} - {"Front", "Back"}
    check(f"{tag}: component layer tags valid", not bad_layers, f"bad={bad_layers}")

    groups = {grp: {k: len(v) for k, v in ir["graphics"][grp].items()}
              for grp in ("tracks", "zones", "silkscreen", "fabrication")}
    check(f"{tag}: has graphics", any(any(v.values()) for v in groups.values()),
          f"groups={ {k: sum(v.values()) for k, v in groups.items()} }")
    bad_keys = {k for v in groups.values() for k in v
                if not k.startswith(("F", "B", "In"))}
    check(f"{tag}: graphic layer keys valid", not bad_keys, f"bad={bad_keys}")
    # Only the primary board is required to exercise both faces; historical
    # single-sided boards legitimately carry only F.* graphics.
    if tag == PRIMARY_NAME:
        for grp in ("tracks", "silkscreen", "fabrication"):
            r = groups[grp]
            check(f"{tag}: graphics.{grp} has F/B layers",
                  any(k.startswith("F") for k in r) and any(k.startswith("B") for k in r),
                  f"rust={r}")


def main():
    samples = [s for s in MANIFEST["samples"] if str(s.get("version", "")).startswith("17.")]
    present = {}
    for s in samples:
        name = s["name"]
        path = OUT / ("board_ir_rust.json" if name == PRIMARY_NAME else f"{name}_rust.json")
        if path.exists():
            present[name] = (s, json.loads(path.read_text(encoding="utf-8")))
        else:
            info(f"sample {name} skipped", f"missing {path}")

    if PRIMARY_NAME not in present:
        print("FATAL: primary sample missing (run build.sh --verify first)")
        return 2

    print("[multi-sample] structural invariants")
    for name, (_, rust) in present.items():
        structural(name, rust)

    print("[multi-sample] copper layers from manifest")
    for name, (sample, rust) in present.items():
        expected = sample.get("copper_layers")
        if expected is None:
            continue
        actual = rust.get("layers", {}).get("copper_count")
        check(f"{name}: copper_layers == {expected}", actual == expected, f"got {actual}")

    print(f"TOTAL: {PASS} PASS / {FAIL} FAIL / {INFO} INFO")
    return 1 if FAIL else 0


if __name__ == "__main__":
    sys.exit(main())
