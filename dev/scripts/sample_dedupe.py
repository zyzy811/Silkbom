#!/usr/bin/env python3
"""Read-only SHA256 dedupe report for Allegro .brd sample sets.

Compares a candidate directory (e.g. newly downloaded samples) against the
repository sample library. Reports byte-identical duplicates, filename
collisions, BRD magic/version distribution and Rust-parser support status.

This script NEVER copies, moves, renames or deletes a file. It only reads.

Usage:
    python scripts/sample_dedupe.py \
        --new-dir "<path/to/newly-downloaded-samples>" \
        --lib-dir "data/samples/Allegro" \
        --out "<path/to/report.json>"
"""
from __future__ import annotations

import argparse
import hashlib
import json
import struct
from collections import Counter, defaultdict
from pathlib import Path

# Authority: KiCad kicad-source-mirror <https://github.com/KiCad/kicad-source-mirror> pcbnew/.../convert/allegro_parser.cpp
#   HEADER_PARSER::FormatFromMagic()  (masked = magic & 0xFFFFFF00)
# and PCBNexus/brd_parser <https://github.com/PCBNexus/brd_parser> src/lib/structure/types.cpp (exact switch).
# See docs/BRD_VERSION_MAGIC_RESEARCH.md for citations and the official naming
# history (Cadence product releases 17.4 -> 22.1; KiCad V_180 is an INTERNAL
# format-generation name, NOT a Cadence product version).
MAGIC_TO_VERSION: dict[int, str] = {}
for _label, _magics in {
    "16.0": (0x00130000, 0x00130200),
    "16.2": (0x00130402,),
    "16.4": (0x00130C03,),
    "16.5": (0x00131003,),
    "16.6": (0x00131503, 0x00131504),
    "17.2": (0x00140400, 0x00140500, 0x00140501, 0x00140502, 0x00140600, 0x00140700),
    "17.4": (0x00140900, 0x00140901, 0x00140902, 0x00140E00),
    "17.5": (0x00141502,),
}.items():
    for _m in _magics:
        MAGIC_TO_VERSION[_m] = _label

# KiCad 10.0.8 FormatFromMagic(): masked magic -> internal FMT_VER.
# These are format generations, NOT Cadence product release names.
KICAD_MASKED_TO_FMTVER: dict[int, str] = {
    0x00130000: "V_160", 0x00130400: "V_162", 0x00130C00: "V_164",
    0x00131000: "V_165", 0x00131500: "V_166",
    0x00140400: "V_172", 0x00140500: "V_172", 0x00140600: "V_172", 0x00140700: "V_172",
    0x00140900: "V_174", 0x00140E00: "V_174", 0x00141500: "V_175",
    0x00150000: "V_180", 0x00150200: "V_181", 0x00160100: "V_190",
}

# Board self-report (allv/dbdv header strings) for magic values outside the
# KiCad table, or where two open-source parsers disagree. These are NOT used
# to enable Rust parsing (all remain unvalidated).
INFERRED_MAGIC_TO_VERSION: dict[int, str] = {
    0x00120102: "15.1",    # allv15-111; majorVer-3=15 -> V_PRE_V16
    0x0012010A: "15.5",    # allv15-511
    0x0012010C: "14.2/15.7",  # allv14-23 + dbdv15-76
    0x0012030C: "14.2/15.7",  # allv14-211 + dbdv15-76
    0x0012050C: "15.7",    # allv15-78
    0x00140000: "17.0",    # allv17-010 / allv17-011
    0x13000002: "16.0?",   # dbdv16-04, byte-order anomaly
    0x13000204: "16.2?",   # dbdv16-210, byte-order anomaly
    0x00130202: "16.0",    # brd_parser=A_160; KiCad table omits 0x00130200
}

# Our frozen manifests call 0x00150200 "2409" (from sample name juulsa_2409).
# KiCad 10.0.8 maps it to V_181; BoardRipper's older doc says 18.0.2. Keep our
# label for cross-reference but flag the source. Cadence never shipped 18.x.
CONFLICTING_MAGIC_TO_VERSION = {0x00150200: "2409"}

VALIDATED = {"17.2", "17.4", "17.5"}


def kicad_fmtver(magic: int) -> str:
    """KiCad importer's internal FMT_VER for this magic (or fallback label)."""
    if magic == 0:
        return "V_UNKNOWN"
    if magic in KICAD_MASKED_TO_FMTVER:
        return KICAD_MASKED_TO_FMTVER[magic & 0xFFFFFF00]
    major = (magic >> 16) & 0xFFFF
    if major <= 0x0012:
        return "V_PRE_V16"
    return "V_UNKNOWN"


def classify_magic(magic: int) -> tuple[str, str]:
    """Return (version label, source).

    Priority: exact authoritative table -> explicit conflict -> board self-report
    (most specific) -> KiCad masked FMT_VER -> KiCad family fallback -> unknown.
    Self-report outranks the family fallback so 15.x boards keep their specific
    allv-derived label while still being recognisable as pre-v16.
    """
    if magic == 0:  # empty / all-zero file: no magic to classify
        return "unknown(0x00000000)", "unknown"
    if magic in MAGIC_TO_VERSION:
        return MAGIC_TO_VERSION[magic], "authoritative"
    if magic in CONFLICTING_MAGIC_TO_VERSION:
        fmt = KICAD_MASKED_TO_FMTVER.get(magic & 0xFFFFFF00, "V_18x")
        return f"{fmt}[manifest:{CONFLICTING_MAGIC_TO_VERSION[magic]}]", "conflicting"
    if magic in INFERRED_MAGIC_TO_VERSION:
        return INFERRED_MAGIC_TO_VERSION[magic], "self-reported"
    masked = magic & 0xFFFFFF00
    if masked in KICAD_MASKED_TO_FMTVER:
        return KICAD_MASKED_TO_FMTVER[masked], "kicad-fmtver"
    major = (magic >> 16) & 0xFFFF
    if major <= 0x0012:
        # KiCad: pre-v16 has a fundamentally different binary format.
        return f"pre-v16(rev~{major - 3})", "kicad-family"
    return f"unknown(0x{magic:08X})", "unknown"


def sha256_and_magic(path: Path) -> tuple[str, str, int, str]:
    h = hashlib.sha256()
    with path.open("rb") as f:
        head = f.read(4)
        h.update(head)
        while True:
            chunk = f.read(1024 * 1024)
            if not chunk:
                break
            h.update(chunk)
    magic = struct.unpack("<I", head)[0] if len(head) == 4 else 0
    version, source = classify_magic(magic)
    return h.hexdigest(), version, magic, source


def scan(root: Path, group: str) -> list[dict]:
    out: list[dict] = []
    for p in sorted(root.rglob("*")):
        if not p.is_file() or p.suffix.lower() != ".brd":
            continue
        digest, version, magic, version_source = sha256_and_magic(p)
        out.append({
            "group": group,
            "path": str(p),
            "name": p.name,
            "bytes": p.stat().st_size,
            "sha256": digest,
            "sha12": digest[:12],
            "version": version,
            "version_source": version_source,
            "kicad_fmtver": kicad_fmtver(magic),
            "magic": f"0x{magic:08X}",
            "rust_validated": version in VALIDATED,
        })
    return out


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("--new-dir", required=True, type=Path)
    ap.add_argument("--lib-dir", required=True, type=Path)
    ap.add_argument("--out", required=True, type=Path)
    args = ap.parse_args()

    new = scan(args.new_dir, "new")
    lib = scan(args.lib_dir, "lib")
    all_files = new + lib

    by_sha: dict[str, list[dict]] = defaultdict(list)
    for item in all_files:
        by_sha[item["sha256"]].append(item)

    dup_groups = {sha: rows for sha, rows in by_sha.items() if len(rows) > 1}

    new_hashes = {x["sha256"] for x in new}
    lib_hashes = {x["sha256"] for x in lib}
    cross = {
        sha: [r for r in rows if r["group"] == "new"] + [r for r in rows if r["group"] == "lib"]
        for sha, rows in by_sha.items()
        if sha in new_hashes and sha in lib_hashes
    }

    new_names = {x["name"].lower() for x in new}
    name_collisions = [
        {"name": x["name"], "new": x["path"], "lib": y["path"]}
        for x in new for y in lib if x["name"].lower() == y["name"].lower()
    ]

    def dist(rows: list[dict]) -> dict:
        return dict(sorted(Counter(x["version"] for x in rows).items()))

    report = {
        "summary": {
            "new_count": len(new),
            "lib_count": len(lib),
            "new_bytes": sum(x["bytes"] for x in new),
            "lib_bytes": sum(x["bytes"] for x in lib),
            "unique_sha_total": len(by_sha),
            "duplicate_groups_total": len(dup_groups),
            "duplicate_groups_within_new": sum(
                1 for rows in dup_groups.values() if {r["group"] for r in rows} == {"new"}
            ),
            "duplicate_groups_within_lib": sum(
                1 for rows in dup_groups.values() if {r["group"] for r in rows} == {"lib"}
            ),
            "duplicate_groups_cross": len(cross),
            "filename_collisions": len(name_collisions),
            "new_unsupported_by_rust": [x["name"] for x in new if not x["rust_validated"]],
        },
        "version_distribution": {"new": dist(new), "lib": dist(lib)},
        "duplicate_groups": {
            sha: [{"group": r["group"], "path": r["path"], "bytes": r["bytes"],
                   "version": r["version"], "sha12": r["sha12"]} for r in rows]
            for sha, rows in sorted(dup_groups.items())
        },
        "filename_collisions": name_collisions,
        "files": {"new": new, "lib": lib},
    }

    args.out.parent.mkdir(parents=True, exist_ok=True)
    args.out.write_text(json.dumps(report, ensure_ascii=False, indent=2), encoding="utf-8")

    s = report["summary"]
    print(f"new={s['new_count']} files / {s['new_bytes'] / 1e6:.1f} MB")
    print(f"lib={s['lib_count']} files / {s['lib_bytes'] / 1e6:.1f} MB")
    print(f"unique sha={s['unique_sha_total']}, dup groups={s['duplicate_groups_total']} "
          f"(within-new={s['duplicate_groups_within_new']}, "
          f"within-lib={s['duplicate_groups_within_lib']}, cross={s['duplicate_groups_cross']})")
    print(f"filename collisions={s['filename_collisions']}")
    print("versions new:", report["version_distribution"]["new"])
    print("versions lib:", report["version_distribution"]["lib"])
    print("unsupported by rust:", s["new_unsupported_by_rust"])
    print("report:", args.out)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
