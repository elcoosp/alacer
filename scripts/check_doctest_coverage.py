#!/usr/bin/env python3
"""Enforces the doctest-coverage ratchet (M191).

Counts the public items that carry a ```rust example in their doc comment
against the total public items per crate, from a source scan of
``pub fn | pub struct | pub enum | pub trait`` declarations under each
crate's ``src``. The committed floor file records, per crate, the floor
(the count the ratchet holds), the measured count it was taken from, and
the total public items at that measurement. The check fails when a crate's
measured count drops below its floor; ``--update`` re-measures and
**refuses to lower** an existing floor: the ratchet only turns up.

Run from the repo root::

    python3 scripts/check_doctest_coverage.py
    python3 scripts/check_doctest_coverage.py --update
"""

from __future__ import annotations

import argparse
import json
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
DEFAULT_FLOOR = ROOT / "docs" / "production" / "doctest-coverage.json"
DEFAULT_CRATES = ROOT / "crates"

# A public item declaration: the four shapes the ratchet counts. `pub(crate)`
# and friends never match (`pub` must be followed by whitespace).
PUBLIC_ITEM = re.compile(
    r"^\s*pub\s+(?:const\s+)?(?:async\s+)?(?:unsafe\s+)?(fn|struct|enum|trait)\b"
)
# Any item-like declaration, public or not: it ends the doc block a pending
# example belonged to, so a private item's example never carries forward.
DECLARATION = re.compile(
    r"^\s*(?:pub(?:\([^)]*\))?\s+)?(?:default\s+)?(?:const\s+)?(?:async\s+)?"
    r"(?:unsafe\s+)?(?:extern\s+\"[^\"]+\"\s+)?"
    r"(fn|struct|enum|trait|impl|mod|type|union)\b"
)
# A doc-comment line opening a Rust doctest fence.
RUST_FENCE = re.compile(r"^\s*///.*```rust\b")


def scan_source(source: str) -> tuple[int, int]:
    """(items with a ```rust example, public items) in one source file."""
    covered = 0
    total = 0
    pending_example = False
    for line in source.splitlines():
        stripped = line.strip()
        if stripped.startswith("///"):
            if RUST_FENCE.match(line):
                pending_example = True
            continue
        if stripped.startswith("#["):
            # Attributes sit between a doc comment and its item; they neither
            # carry nor end the pending example.
            continue
        if DECLARATION.match(line):
            if PUBLIC_ITEM.match(line):
                total += 1
                if pending_example:
                    covered += 1
            pending_example = False
            continue
        if not stripped:
            # A blank line ends the doc block (a blank *doc* line is `///`).
            pending_example = False
            continue
        pending_example = False
    return covered, total


def scan_crate(src: Path) -> tuple[int, int]:
    """(items with a ```rust example, public items) across a crate's src."""
    covered = 0
    total = 0
    for path in sorted(src.rglob("*.rs")):
        crate_covered, crate_total = scan_source(path.read_text(encoding="utf-8"))
        covered += crate_covered
        total += crate_total
    return covered, total


def crate_dirs(crates_root: Path) -> list[str]:
    """Every workspace member, by its directory name, sorted."""
    return sorted(
        path.parent.name
        for path in crates_root.glob("*/Cargo.toml")
        if (path.parent / "src").is_dir()
    )


def measure(crates_root: Path) -> dict[str, tuple[int, int]]:
    """(covered, total) per crate from the source scan."""
    return {
        crate: scan_crate(crates_root / crate / "src")
        for crate in crate_dirs(crates_root)
    }


def check(measured: dict[str, tuple[int, int]], crates: dict[str, dict]) -> list[str]:
    """Every crate's measured count at or above its floor."""
    errors: list[str] = []
    for crate in sorted(crates):
        floor = int(crates[crate]["floor"])
        if crate not in measured:
            errors.append(f"{crate}: no source found (is the crate in the scan?)")
            continue
        covered, total = measured[crate]
        if covered < floor:
            errors.append(
                f"{crate}: {covered} public items with a ```rust doctest < floor "
                f"{floor} ({total} public items total)"
            )
    return errors


def ratchet(measured: dict[str, tuple[int, int]], crates: dict[str, dict]) -> dict[str, dict]:
    """New floor entries, never lowering an existing floor."""
    updated: dict[str, dict] = dict(crates)
    for crate, (covered, total) in measured.items():
        floor = int(crates.get(crate, {}).get("floor", 0))
        if covered < floor:
            raise SystemExit(
                f"refusing to lower {crate}'s doctest floor {floor} -> {covered}: "
                "the ratchet only turns up"
            )
        updated[crate] = {"floor": covered, "measured": covered, "total": total}
    return updated


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--floor", type=Path, default=DEFAULT_FLOOR)
    parser.add_argument("--crates-root", type=Path, default=DEFAULT_CRATES)
    parser.add_argument("--update", action="store_true", help="raise floors from the scan")
    args = parser.parse_args()
    try:
        document = json.loads(args.floor.read_text(encoding="utf-8"))
    except (OSError, json.JSONDecodeError) as exc:
        print(f"error: {exc}", file=sys.stderr)
        return 1
    crates: dict[str, dict] = document["crates"]
    measured = measure(args.crates_root)
    if args.update:
        document["crates"] = ratchet(measured, crates)
        args.floor.write_text(json.dumps(document, indent=2) + "\n", encoding="utf-8")
        print(f"doctest floors ratcheted up in {args.floor}")
        return 0
    errors = check(measured, crates)
    if errors:
        for error in errors:
            print(f"error: {error}", file=sys.stderr)
        return 1
    covered = sum(measured[crate][0] for crate in crates if crate in measured)
    total = sum(measured[crate][1] for crate in crates if crate in measured)
    print(f"doctest coverage green ({len(crates)} crates, {covered}/{total} public items exemplified)")
    return 0


if __name__ == "__main__":
    sys.exit(main())
