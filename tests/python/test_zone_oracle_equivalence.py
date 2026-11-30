#!/usr/bin/env python3
"""Arc-flag and net equivalence gate for V172 zones.

Official `exportJson.il` derives an arc's SVG `sweep` from
`segment->isClockwise` and `large-arc` from the angle delta.  In the BRD those
flags are not stored in x01.m_SubType for 17.2 samples; they are recoverable
from the structural arc bounding box (`BLK_0x01_ARC::m_BoundingBoxCoords`).

This gate matches official and Rust zone arcs by geometry (radius/start/end)
and checks every `(large, sweep)` pair, then matches whole zones by their arc
sets and checks the resolved net.  It locks the structural derivation against
regressions to signed-cross or other coordinate heuristics.

The official JSON is the raw mil Cadence export for the primary sample. Rust
BoardIR 1.0.0 stores geometry as integer nanometres, so only the Rust SVG path
numbers are rescaled by ``NM_TO_MIL`` before matching; arc flags and nets are
unit-free and compared verbatim.
"""
import json
import os
import tempfile
import re
import sys
from collections import Counter, defaultdict
from pathlib import Path

from board_ir_input import load_board_ir

ROOT = Path(__file__).resolve().parent.parent.parent
SCALE = 1.0  # raw mil official truth, no scaling
NM_TO_MIL = 1.0 / 25_400.0  # BoardIR 1.0.0 integer nm -> official mil
# 1 nm = 0.0000394 mil. Matching at 0.01 mil lets a quantised value cross a
# rounding boundary and lose an otherwise identical arc/zone. Use 0.1 mil
# keys; the pass floors are unchanged.
KEY_PRECISION = 1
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
OUT = WORK / "probe/zone_oracle_equivalent.ir.json"
DEFAULT_BIN = Path(os.environ.get("CARGO_TARGET_DIR", str(ROOT / "rust" / "target"))) / "release" / (
    "silkbom_cli.exe" if sys.platform == "win32" else "silkbom_cli"
)
SILKBOM = Path(os.environ.get("SILKBOM_BIN", str(DEFAULT_BIN)))

TOKEN = re.compile(r"[MLAHVZmlahvz]|-?\d+(?:\.\d+)?")

PASS, FAIL = 0, 0


def check(name, ok, detail=""):
    global PASS, FAIL
    if ok:
        PASS += 1
        print(f"  PASS {name}: {detail}" if detail else f"  PASS {name}")
    else:
        FAIL += 1
        print(f"  FAIL {name}: {detail}")


def parse_path(path, scale):
    tokens = TOKEN.findall(path)
    arcs = []
    points = []
    i = 0
    cur = None
    while i < len(tokens):
        cmd = tokens[i]
        i += 1
        if cmd in ("M", "m", "L", "l"):
            cur = (float(tokens[i]) * scale, float(tokens[i + 1]) * scale)
            i += 2
            points.append(cur)
        elif cmd in ("H", "h"):
            cur = (float(tokens[i]) * scale, cur[1])
            i += 1
            points.append(cur)
        elif cmd in ("V", "v"):
            cur = (cur[0], float(tokens[i]) * scale)
            i += 1
            points.append(cur)
        elif cmd in ("A", "a"):
            radius = float(tokens[i]) * scale
            i += 3  # rx, ry, x-axis-rotation
            large = int(float(tokens[i]))
            sweep = int(float(tokens[i + 1]))
            end = (float(tokens[i + 2]) * scale, float(tokens[i + 3]) * scale)
            i += 4
            arcs.append(
                {"start": cur, "end": end, "radius": radius,
                 "large": large, "sweep": sweep}
            )
            cur = end
            points.append(cur)
        elif cmd in ("Z", "z"):
            pass
        else:
            raise ValueError(f"unexpected svgpath token {cmd!r}")
    return arcs, points


def arc_key(a, precision=KEY_PRECISION):
    return (
        round(a["radius"], precision),
        round(a["start"][0], precision),
        round(a["start"][1], precision),
        round(a["end"][0], precision),
        round(a["end"][1], precision),
    )


def zone_key(svgpath, scale):
    arcs, points = parse_path(svgpath, scale)
    if arcs:
        return tuple(sorted(arc_key(a) for a in arcs))
    return ("LINE",) + tuple(
        (round(x, KEY_PRECISION), round(y, KEY_PRECISION)) for x, y in points[:4]
    )


def collect_arcs(zones, scale):
    rows = []
    for zone_index, zone in enumerate(zones):
        arcs, _ = parse_path(zone["svgpath"], scale)
        for arc_index, arc in enumerate(arcs):
            rows.append((zone_index, arc_index, zone.get("net") or "", arc))
    return rows


def main():
    if not OFFICIAL.exists():
        check("official exportJson oracle present", False, str(OFFICIAL))
        return 1
    if not SILKBOM.exists():
        check("Rust delivery binary present", False, str(SILKBOM))
        return 1
    rust = load_board_ir(BRD, SILKBOM, OUT)["graphics"]["zones"]
    official = json.loads(OFFICIAL.read_text(encoding="utf-8"))["pcbdata"]["zones"]
    official_zone_count = sum(len(official.get(s, [])) for s in ("F", "B"))
    official_arc_count = sum(
        len(re.findall(r"[Aa]", z["svgpath"]))
        for s in ("F", "B") for z in official.get(s, [])
    )

    arc_total = arc_ok = 0
    arc_bad = []
    for side, rust_side in (("F", "F.Cu"), ("B", "B.Cu")):
        official_arcs = collect_arcs(official.get(side, []), SCALE)
        rust_arcs = collect_arcs(rust.get(rust_side, []), NM_TO_MIL)
        by_key = defaultdict(list)
        for row in rust_arcs:
            by_key[arc_key(row[3])].append(row)
        used = Counter()
        for o_zone, o_arc, o_net, o_arc_data in official_arcs:
            key = arc_key(o_arc_data)
            if key not in by_key:
                continue
            index = min(len(by_key[key]) - 1, used[key])
            used[key] += 1
            r_zone, r_arc, r_net, r_arc_data = by_key[key][index]
            arc_total += 1
            if (o_arc_data["large"], o_arc_data["sweep"]) == (
                r_arc_data["large"], r_arc_data["sweep"]
            ):
                arc_ok += 1
            elif len(arc_bad) < 8:
                arc_bad.append(
                    (side, key, (o_arc_data["large"], o_arc_data["sweep"]),
                     (r_arc_data["large"], r_arc_data["sweep"]))
                )
    # The raw Cadence pour and the BRD-derived pour differ in cutout topology,
    # so this is a coverage floor rather than exact geometric identity. Floors
    # are rebaselined on beaglebone_ai (621/924 arcs, 83/150 zones).
    check("official/Rust zone arcs geometrically matched",
          arc_total >= 0.60 * official_arc_count,
          f"{arc_total}/{official_arc_count} arcs matched")
    check("every matched arc has official large/sweep flags",
          arc_total > 0 and arc_ok == arc_total,
          f"{arc_ok}/{arc_total} agree; examples={arc_bad}")

    zone_total = zone_ok = 0
    net_bad = []
    for side, rust_side in (("F", "F.Cu"), ("B", "B.Cu")):
        official_zones = official.get(side, [])
        rust_zones = rust.get(rust_side, [])
        by_key = defaultdict(list)
        for index, zone in enumerate(rust_zones):
            by_key[zone_key(zone["svgpath"], NM_TO_MIL)].append(index)
        for zone in official_zones:
            key = zone_key(zone["svgpath"], SCALE)
            if not by_key.get(key):
                continue
            index = by_key[key].pop(0)
            zone_total += 1
            official_net = zone.get("net") or ""
            rust_net = rust_zones[index].get("net") or ""
            if official_net == rust_net:
                zone_ok += 1
            elif len(net_bad) < 8:
                net_bad.append((side, official_net, rust_net))
    check("official/Rust zones geometrically matched",
          zone_total >= 0.50 * official_zone_count,
          f"{zone_total}/{official_zone_count} zones matched")
    check("every matched zone has the official net",
          zone_total > 0 and zone_ok == zone_total,
          f"{zone_ok}/{zone_total} agree; examples={net_bad}")

    print(f"\nzone-oracle equivalence: {PASS} PASS, {FAIL} FAIL")
    return 1 if FAIL else 0


if __name__ == "__main__":
    sys.exit(main())
