#!/usr/bin/env python3
"""Import a candidate .brd batch into the sample library by the agreed naming
contract. Reproducible and idempotent.

Naming contract (confirmed 2026-11-23):
    {eda}-{version}__{source-no}__{sha12}.brd

- `{eda}-{version}` : derived from BRD magic (e.g. allegro-17.2). Unknown magic
  is labelled `allegro-unknown-XXXXXXXX` (no 0x prefix) so it is path-safe.
- `{source-no}`     : `sNNN`, zero-padded ordinal from the source batch
  (`sample58.brd` -> `s058`). Only batch-local; sha12 is the global identity.
- `{sha12}`         : first 12 hex of the full SHA256 (48-bit content identity).

Family/variant are intentionally NOT encoded in the filename; they live as
nullable metadata fields in the intake manifest so they can be corrected
later without renaming files.

This script COPIES from the source directory; it never moves, renames or
deletes the originals. Re-running with the same inputs is a no-op for files
already present with identical content. Files listed in QUARANTINE (invalid
binaries) or EXCLUDED_SHA256 (magic outside the authoritative table; version
only self-reported; Rust unsupported under ADR-003) are never intaked.

Usage:
    python scripts/sample_intake.py \
        --report "<path/to/dedupe-report.json>" \
        --source-dir "<path/to/downloaded-samples>" \
        --batch "brd_samples-YYYYMMDD" \
        [--dry-run]
"""
from __future__ import annotations

import argparse
import hashlib
import json
import re
import shutil
from collections import defaultdict
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
SAMPLES_ROOT = ROOT / "data" / "samples"
INTAKE_ROOT = SAMPLES_ROOT / "_intake"
TRACKED_MANIFEST = ROOT / "tests" / "samples_manifest.json"
# Registry (tracked) lives under tests/; only the .brd binaries stay under the
# gitignored data/ tree. Mirrors the layout of the existing samples_manifest.
INTAKE_MANIFEST = ROOT / "tests" / "samples_intake_manifest.json"

QUARANTINE = {
    "sample91.brd", "sample92.brd",  # unknown binary magic 0x00788010
    "sample93.brd", "sample94.brd", "sample95.brd",  # Eagle XML mislabelled .brd
    "sample96.brd",  # 0-byte empty file
}

# Removed from the intake library on 2026-11-23: their magic is absent from
# the authoritative BRD parser table, so the version label came only from
# header self-report (allv/dbdv) and Rust cannot parse them under ADR-003.
# Keeping this guard makes re-running against the same source batch stable:
# these files stay quarantined at source and are never re-intaked.
# Rationale + per-magic evidence: docs/BRD_VERSION_MAGIC_RESEARCH.md
EXCLUDED_SHA256 = {
    "8a9660d2d099d856f561675679532835cfd2125a3fcdb421faf2ce79eb68fe20",  # 15.1  (0x00120102)
    "c488f912fcd8fa8222d28c67c28d64557300e88517b13353e05e372ef445d5da",  # 15.5  (0x0012010A)
    "26feb363094832bff0682e9befb916eb147af9c4f69eadc1bffed6f6de0b95db",  # 14.2/15.7 (0x0012010C)
    "c7cdc8814170fdbdd3745c7d2c340c9b12b80575f453b87cea4eb1af48d6e678",  # 14.2/15.7 (0x0012030C)
    "e3eec00f2b88e154ed623471b7b799c2adf1dc13c646ae01b62ee768bf73e1f3",  # 14.2/15.7 (0x0012030C)
    "d5d71264343cc5f1e8d1c4e98b4122f17263b6a5c8e49978520659d05afe6305",  # 15.7  (0x0012050C)
    "bfb1e5328b55f6e437a5259a2e2b74869a0babdee0b0dd099303b938cb6d70c4",  # 16.0  (0x00130202)
    "3a671a7bb1a57e01f41fcc2c0a4317114f99c587a6125abbd8105fc4f9816aac",  # 17.0  (0x00140000)
    "ec670b74413a75385febe58a9bbfa904909ba66db2cf3d766477a03364b42967",  # 17.0  (0x00140000)
    "33e6d2e33167948060af5e3c415d112a848e9cb2d31d37d541c3ce759522aa73",  # 17.0  (0x00140000)
    "88e3c0c05b73d0d09d8684b7a80503e4681caa5560c2ff2e28c80af42c86253a",  # 17.0  (0x00140000)
    "996d645abf44afe596d121940d7bc523fadcf7a2a9d62930bcd7aa1ea7848e10",  # 17.0  (0x00140000)
    "4699bafb9158f52242a5ba6f31d186c90189617f371fd6f7a049858392c39599",  # 17.0  (0x00140000)
    "c03da8248339d6548c55a1a3d509dfbbe8799fa741b3d39b3264363ba6b8f17b",  # 17.0  (0x00140000)
    "3e59d640ca48030bd38b1c823c316dfcb75bc71d9590f74da67d0b81911f7863",  # 16.0? (0x13000002, byte-order anomaly)
    "f580e2c5a7c0805fdfca0f08ca3e71c9301cac39f3b46888ae4089f6a2169a10",  # 16.2? (0x13000204, byte-order anomaly)
}


def version_slug(entry: dict) -> str:
    """Path-safe version token, identical in both directory and filename."""
    v = entry["version"]
    return "unknown-" + entry["magic"][2:].lower() if v.startswith("unknown") else v


def version_token(entry: dict) -> str:
    return "allegro-" + version_slug(entry)


def ordinal(name: str) -> int:
    m = re.search(r"(\d+)", name)
    return int(m.group(1)) if m else 0


def sha256_of(path: Path) -> str:
    h = hashlib.sha256()
    with path.open("rb") as f:
        for chunk in iter(lambda: f.read(1024 * 1024), b""):
            h.update(chunk)
    return h.hexdigest()


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("--report", required=True, type=Path)
    ap.add_argument("--source-dir", required=True, type=Path)
    ap.add_argument("--batch", required=True)
    ap.add_argument("--dry-run", action="store_true")
    args = ap.parse_args()

    report = json.loads(args.report.read_text(encoding="utf-8"))
    new_files = report["files"]["new"]
    dup_shas = {
        sha for sha, rows in report["duplicate_groups"].items()
        if {r["group"] for r in rows} == {"new", "lib"}
    }

    decisions = {"INTAKE": 0, "SKIP_DUP": 0, "QUARANTINE": 0, "EXCLUDED": 0}
    entries: list[dict] = []
    for f in sorted(new_files, key=lambda x: ordinal(x["name"])):
        if f["name"] in QUARANTINE:
            decisions["QUARANTINE"] += 1
            continue
        if f["sha256"] in EXCLUDED_SHA256:
            decisions["EXCLUDED"] += 1
            continue
        if f["sha256"] in dup_shas:
            decisions["SKIP_DUP"] += 1
            continue

        vt = version_token(f)
        fname = f"{vt}__s{ordinal(f['name']):03d}__{f['sha12']}.brd"
        rel = Path("Allegro") / version_slug(f) / fname
        dest = INTAKE_ROOT / rel
        src = args.source_dir / f["name"]

        entries.append({
            "id": f"{vt}__s{ordinal(f['name']):03d}__{f['sha12']}",
            "eda": "Allegro",
            "version": f["version"],
            "magic": f["magic"],
            "rust_validated": f["rust_validated"],
            "sha256": f["sha256"],
            "source": {
                "batch": args.batch,
                "ordinal": ordinal(f["name"]),
                "original": f["name"],
            },
            "family": None,
            "variant": None,
            "path": rel.as_posix(),
        })
        decisions["INTAKE"] += 1

        if not args.dry_run:
            dest.parent.mkdir(parents=True, exist_ok=True)
            if dest.exists():
                existing_sha = sha256_of(dest)
                if existing_sha == f["sha256"]:
                    continue  # idempotent
                raise SystemExit(f"content mismatch at {dest}: refusing to overwrite")
            shutil.copy2(src, dest)

    print("decisions:", decisions)
    print("intake entries:", len(entries))

    if args.dry_run:
        for e in entries[:5]:
            print("  ", e["path"])
        print("   ...")
        return 0

    intake_manifest = {
        "schema": 1,
        "root": "data/samples/_intake",
        "note": (
            "Uncurated BRD intake. Paths are relative to `root` (gitignored "
            "binary tree); this registry itself is tracked under tests/. "
            "family/variant are nullable and may be filled after validation; "
            "source ordinal is batch-local only; sha256 is the global identity. "
            "Originals were never modified. "
            "16 unknown-magic samples removed 2026-11-23 (header self-report only, "
            "Rust unsupported); see docs/BRD_VERSION_MAGIC_RESEARCH.md and the "
            "EXCLUDED_SHA256 guard in scripts/sample_intake.py."
        ),
        "batch": args.batch,
        "samples": entries,
    }
    INTAKE_MANIFEST.write_text(
        json.dumps(intake_manifest, ensure_ascii=False, indent=2) + "\n",
        encoding="utf-8",
    )
    # Remove the previous copy under data/ if an earlier run left one there.
    stale = INTAKE_ROOT / "manifest.json"
    if stale.exists():
        stale.unlink()
    print("intake manifest:", INTAKE_MANIFEST)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
