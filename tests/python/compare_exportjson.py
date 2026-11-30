#!/usr/bin/env python3
"""Contract comparison: Silkbom IBOM output vs exportJson golden sample.

The exportJson AD-FMComms3 sample is a *different board* than our primary, so
this is NOT a byte-for-byte golden diff.  It validates two things:

  1. STRUCTURAL CONTRACT - our output uses exactly the same IBOM genericjson
     v1 field names / types / enum values as the authoritative export.
  2. DATA SANITY - counts, layers, net/pad wiring follow the same invariants.

Graphics (silkscreen/tracks/zones/edges) are board-specific and lossy in any
IBOM projection; they are reported as INFO with both sides' real counts, not
FAIL.  OURS is the faithful-core projection (BoardIR -> IBOM), which is
the authoritative path; v1 was retired.  Run: python tests/python/compare_exportjson.py
"""
import json
import os
import sys
from collections import Counter
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
GOLD = ROOT / "tests/fixtures/third_party/exportJson/example/AD-FMComms3_revA.json"
OURS = ROOT / "dist" / f"{os.environ.get('PRIMARY_NAME', 'beaglebone_ai')}.ibom.json"
SCHEMA = ROOT / "tests/fixtures/third_party/InteractiveHtmlBom/InteractiveHtmlBom/ecad/schema/genericjsonpcbdata_v1.schema"

PASS, FAIL, INFO = "PASS", "FAIL", "INFO"
results = []


def check(status, name, detail=""):
    results.append((status, name, detail))


def load_json(p):
    return json.loads(p.read_text(encoding="utf-8"))


def validate_schema(data, label):
    try:
        import jsonschema
    except ImportError:
        check(INFO, f"schema[{label}]", "jsonschema not installed in this interpreter - skipped")
        return
    schema = load_json(SCHEMA)
    try:
        jsonschema.validate(data, schema)
        check(PASS, f"schema[{label}]", "valid against genericjsonpcbdata_v1")
    except jsonschema.ValidationError as e:
        check(FAIL, f"schema[{label}]", f"{e.message} @ {list(e.absolute_path)[:5]}")


def field_set(d):
    return set(d.keys()) if isinstance(d, dict) else set()


def main():
    if not GOLD.exists() or not OURS.exists():
        print("missing input files", file=sys.stderr)
        return 2
    gold, ours = load_json(GOLD), load_json(OURS)

    # --- 1. schema validity on BOTH authoritative and ours ---
    validate_schema(gold, "golden")
    validate_schema(ours, "ours")

    check(PASS if gold.get("spec_version") == ours.get("spec_version") == 1 else FAIL,
          "spec_version", f"gold={gold.get('spec_version')} ours={ours.get('spec_version')}")

    # --- 2. top-level contract ---
    for key in ("pcbdata", "components"):
        check(PASS if key in ours else FAIL, f"top-level[{key}]")

    gd, od = gold["pcbdata"], ours["pcbdata"]

    # --- 3. pcbdata field contract (superset check) ---
    gold_pcb_fields = field_set(gd)
    ours_pcb_fields = field_set(od)
    missing = gold_pcb_fields - ours_pcb_fields
    check(PASS if not missing else FAIL, "pcbdata fields",
          f"missing={sorted(missing)}" if missing else f"all {len(gold_pcb_fields)} golden fields present")

    # --- 4. footprint field contract ---
    gf, of = gd["footprints"][0], od["footprints"][0]
    missing_fp = field_set(gf) - field_set(of)
    check(PASS if not missing_fp else FAIL, "footprint fields",
          f"missing={sorted(missing_fp)}" if missing_fp else f"all {len(field_set(gf))} golden fields present")

    # --- 5. pad field contract + enum validation ---
    # Optional pad fields are per-pad (e.g. pin1 only on pin 1), so compare the
    # union across all pads instead of whichever pad happens to be first.
    def pad_fields(d):
        return set().union(*(field_set(p) for f in d["footprints"]
                             for p in f["pads"]))
    missing_pad = pad_fields(gd) - pad_fields(od)
    # svgpath is an optional graphical representation; angle is omitted at 0;
    # offset is an upstream exportJson detail the frontend does not consume.
    optional_pad = {"svgpath", "angle", "offset"}
    hard_pad_missing = missing_pad - optional_pad
    check(PASS if not hard_pad_missing else FAIL, "pad fields",
          f"missing={sorted(hard_pad_missing)} (optional absent={sorted(missing_pad & optional_pad)})"
          if missing_pad else f"all {len(field_set(gpad))} golden fields present")

    # enum LEGALITY is a hard contract (schema enum); value DISTRIBUTION is
    # fidelity and board-specific, so report as INFO not FAIL.
    legal_shapes = {"rect", "circle", "oval", "roundrect", "chamfrect", "custom"}
    ours_shapes = {p.get("shape") for f in od["footprints"] for p in f["pads"]}
    check(PASS if ours_shapes <= legal_shapes else FAIL, "pad shape enum legality",
          f"ours={sorted(ours_shapes)} legal={sorted(legal_shapes)}")
    gold_shapes = {p["shape"] for f in gd["footprints"] for p in f["pads"]}
    # v2 faithful core preserves real pad shapes; octagon->custom is the only
    # deliberate downgrade at the projection boundary. Report both sides' actual
    # sets rather than asserting a collapse that v1-only code used to have.
    check(INFO, "pad shape fidelity (board-specific)",
          f"gold={sorted(gold_shapes)} ours={sorted(ours_shapes)}")
    gold_types = {p["type"] for f in gd["footprints"] for p in f["pads"]}
    ours_types = {p.get("type") for f in od["footprints"] for p in f["pads"]}
    check(PASS if ours_types <= {"smd", "th"} else FAIL, "pad type enum legality",
          f"ours={sorted(ours_types)}")

    # --- 6. layer enum contract ---
    gold_layers = {f["layer"] for f in gd["footprints"]}
    ours_layers = {f.get("layer") for f in od["footprints"]}
    check(PASS if ours_layers <= {"F", "B"} and gold_layers <= {"F", "B"} else FAIL,
          "component layer enum", f"gold={sorted(gold_layers)} ours={sorted(ours_layers)}")

    # --- 7. component field contract ---
    gc, oc = gold["components"][0], ours["components"][0]
    missing_comp = field_set(gc) - field_set(oc)
    # extra_fields is golden-specific (Allegro properties); our IR only fills it
    # when upstream data exists, so absence on a given component is acceptable.
    optional = {"extra_fields", "attr"}
    hard_missing = missing_comp - optional
    check(PASS if not hard_missing else FAIL, "component fields",
          f"missing={sorted(hard_missing)} (optional absent={sorted(missing_comp & optional)})")

    # --- 8. index alignment invariant (critical for IBOM) ---
    aligned = len(ours["components"]) == len(od["footprints"])
    refs_match = all(c["ref"] == f["ref"] for c, f in zip(ours["components"], od["footprints"]))
    check(PASS if aligned and refs_match else FAIL, "component<->footprint index alignment",
          f"components={len(ours['components'])} footprints={len(od['footprints'])} refs_match={refs_match}")
    # golden must also satisfy the invariant (validates our understanding)
    g_align = len(gold["components"]) == len(gd["footprints"]) and all(
        c["ref"] == f["ref"] for c, f in zip(gold["components"], gd["footprints"]))
    check(PASS if g_align else FAIL, "golden index alignment (reference check)")

    # --- 9. data sanity: nets are unique strings, pads have valid positions ---
    nets_ours = od["nets"]
    check(PASS if len(nets_ours) == len(set(nets_ours)) else FAIL, "net names unique",
          f"{len(nets_ours)} nets")
    finite = all(
        isinstance(p.get("pos"), list) and len(p["pos"]) == 2
        and all(isinstance(v, (int, float)) for v in p["pos"])
        for f in od["footprints"] for p in f["pads"]
    )
    check(PASS if finite else FAIL, "pad positions numeric")

    # --- 10. INFO: graphics coverage is board-specific; report both sides ---
    # This is a contract comparison against a DIFFERENT board, so counts are
    # expected to differ. v2 fills edges/tracks/zones from the faithful core;
    # report ours' real counts instead of the stale "all empty" (v1-only) text.
    def gcount(src, group, side):
        return len(src["drawings"][group][side])

    def counts(src):
        return (
            gcount(src, "silkscreen", "F"), gcount(src, "silkscreen", "B"),
            gcount(src, "fabrication", "F"), gcount(src, "fabrication", "B"),
            len(src["tracks"]["F"]), len(src["tracks"]["B"]),
            len(src["zones"]["F"]), len(src["zones"]["B"]), len(src["edges"]),
        )

    check(INFO, "graphics coverage (board-specific)",
          "golden silk F/B={}/{} fab F/B={}/{} tracks F/B={}/{} zones F/B={}/{} edges={}; "
          "ours   silk F/B={}/{} fab F/B={}/{} tracks F/B={}/{} zones F/B={}/{} edges={}".format(
              *counts(gd), *counts(od)))

    # --- report ---
    print("=" * 78)
    print("exportJson golden contract comparison")
    print("=" * 78)
    for status, name, detail in results:
        print(f"[{status:4}] {name}: {detail}")
    n_fail = sum(1 for s, _, _ in results if s == FAIL)
    n_pass = sum(1 for s, _, _ in results if s == PASS)
    n_info = sum(1 for s, _, _ in results if s == INFO)
    print("-" * 78)
    print(f"TOTAL: {n_pass} PASS, {n_fail} FAIL, {n_info} INFO")
    return 1 if n_fail else 0


if __name__ == "__main__":
    sys.exit(main())
