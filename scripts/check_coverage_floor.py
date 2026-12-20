#!/usr/bin/env python3
"""Enforces the per-crate coverage floors (G13, M178).

Reads the `cargo llvm-cov` JSON export and `benchmarks/coverage-floors.json`,
aggregates line coverage per workspace crate (by source path), and fails when
a crate drops below its floor. With ``--update`` it recomputes every floor
from the measurement (integer percentage minus the documented headroom) and
**refuses to lower** an existing floor: the ratchet only turns up.

Run from the repo root::

    cargo llvm-cov --workspace --all-features --json --output-path /tmp/coverage.json
    python3 scripts/check_coverage_floor.py --coverage /tmp/coverage.json
"""

from __future__ import annotations

import argparse
import json
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
DEFAULT_FLOORS = ROOT / "benchmarks" / "coverage-floors.json"


def crate_of(filename: str, crates: list[str]) -> str | None:
    """The crate a source file belongs to, longest crate name first."""
    normalized = filename.replace("\\", "/")
    for crate in sorted(crates, key=len, reverse=True):
        if f"/crates/{crate}/" in normalized or normalized.startswith(f"crates/{crate}/"):
            return crate
    return None


def per_crate_lines(coverage: dict, crates: list[str]) -> dict[str, tuple[int, int]]:
    """(covered, total) line counts per crate from a llvm-cov JSON export."""
    totals: dict[str, list[int]] = {crate: [0, 0] for crate in crates}
    for export in coverage.get("data", []):
        for entry in export.get("files", []):
            crate = crate_of(entry.get("filename", ""), crates)
            if crate is None:
                continue
            lines = entry.get("summary", {}).get("lines", {})
            totals[crate][0] += int(lines.get("covered", 0))
            totals[crate][1] += int(lines.get("count", 0))
    return {crate: (cov, total) for crate, (cov, total) in totals.items()}


def percent(covered: int, total: int) -> float:
    return 100.0 * covered / total if total else 0.0


def check(measured: dict[str, tuple[int, int]], floors: dict[str, int]) -> list[str]:
    errors: list[str] = []
    for crate in sorted(floors):
        covered, total = measured.get(crate, (0, 0))
        if total == 0:
            errors.append(f"{crate}: no coverage data (is the crate in the measurement?)")
            continue
        value = percent(covered, total)
        if value + 1e-9 < floors[crate]:
            errors.append(f"{crate}: {value:.2f}% lines < floor {floors[crate]}%")
    return errors


def ratchet(measured: dict[str, tuple[int, int]], floors: dict[str, int], headroom: int) -> dict[str, int]:
    """New floors, rounded down, never lower than the current ones."""
    updated = dict(floors)
    for crate, (covered, total) in measured.items():
        if total == 0 or crate not in floors:
            continue
        candidate = max(0, int(percent(covered, total)) - headroom)
        if candidate < floors[crate]:
            raise SystemExit(
                f"refusing to lower {crate}'s floor {floors[crate]} -> {candidate}: the ratchet only turns up"
            )
        updated[crate] = candidate
    return updated


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--coverage", type=Path, required=True, help="cargo llvm-cov JSON export")
    parser.add_argument("--floors", type=Path, default=DEFAULT_FLOORS)
    parser.add_argument("--update", action="store_true", help="raise floors from the measurement")
    args = parser.parse_args()
    try:
        floors_doc = json.loads(args.floors.read_text())
        coverage = json.loads(args.coverage.read_text())
    except (OSError, json.JSONDecodeError) as exc:
        print(f"error: {exc}", file=sys.stderr)
        return 1
    floors: dict[str, int] = floors_doc["floors"]
    measured = per_crate_lines(coverage, list(floors))
    if args.update:
        floors_doc["floors"] = ratchet(measured, floors, int(floors_doc.get("headroom_points", 2)))
        args.floors.write_text(json.dumps(floors_doc, indent=2) + "\n")
        print(f"floors ratcheted up in {args.floors}")
        return 0
    errors = check(measured, floors)
    if errors:
        for error in errors:
            print(f"error: {error}", file=sys.stderr)
        return 1
    worst = min(
        ((percent(*measured[crate]), crate) for crate in floors if measured.get(crate, (0, 0))[1]),
        default=(0.0, "-"),
    )
    print(f"coverage floors green ({len(floors)} crates, worst {worst[1]} {worst[0]:.2f}%)")
    return 0


if __name__ == "__main__":
    sys.exit(main())
