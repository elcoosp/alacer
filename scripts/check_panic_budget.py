#!/usr/bin/env python3
"""Checks the per-crate lib-path panic budget (G18, M167).

The panic-freedom audit (ADR-0172) classifies every `unwrap`/`expect`/`panic!`
in crate `src` trees. Clippy's `unwrap_used`/`expect_used`/`panic` lints are
denied for library code, and this script is the ratchet that keeps the total
from creeping back: `benchmarks/panic-budget.json` records a ceiling per
workspace crate, and a crate that exceeds its ceiling fails.

What counts, and the heuristic (documented, not a Rust parser):

- only `.rs` files under `crates/*/src` (the library paths; `tests/`,
  `benches/` and `examples/` are not library code);
- the token set is ``.unwrap()``, ``.expect(`` and ``panic!(`` (the same
  three shapes the clippy lints name; ``panic_any`` and the ``assert!``
  family are outside the budget and covered by the lint alone);
- ``#[cfg(test)]`` items are masked out first: the attribute is assumed to
  begin a braced item (``mod tests { ... }``, ``fn helper() { ... }``) or a
  statement ending in ``;``, and braces are matched naively. A brace inside
  a string literal in a test module can confuse the masker;
- a line whose first non-space characters are ``//`` is a comment and is
  skipped, so a doc example does not spend budget.

The heuristic can miss an occurrence hidden in a string or macro payload and
can count one written in a non-comment string. That is why it is a ratchet
over a trend, not the proof layer: the clippy deny is the proof, the budget
is the tripwire.

Run from the repo root: ``python3 scripts/check_panic_budget.py``. Pass
``--update`` to write the current counts as the new ceilings (ratchet down
only: raise a ceiling by hand-editing the JSON and justifying it in review).
"""

from __future__ import annotations

import argparse
import json
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
DEFAULT_BUDGET = ROOT / "benchmarks" / "panic-budget.json"
DEFAULT_CRATES = ROOT / "crates"

# The token set: the three shapes clippy's unwrap_used / expect_used / panic
# name. `.unwrap()` requires the empty argument list so `.unwrap_or(...)`
# does not count; `.expect(` names the method whatever its message.
TOKENS = (re.compile(r"\.unwrap\(\)"), re.compile(r"\.expect\("), re.compile(r"panic!\("))
TOKEN_NAMES = [".unwrap()", ".expect(", "panic!("]


def mask_test_items(source: str) -> str:
    """Blanks ``#[cfg(test)]`` items, keeping every newline in place.

    The attribute is expected to begin an item (a braced ``mod``/``fn``/…)
    or a statement ending in ``;``; the item is blanked so line numbers are
    unchanged for everything that follows.
    """
    chars = list(source)
    cursor = 0
    while True:
        found = source.find("#[cfg(test)]", cursor)
        if found < 0:
            break
        end = found + len("#[cfg(test)]")
        # Scan to the first top-level `;` (a statement item) or `{` (a braced
        # item); other attributes between are skipped naturally.
        scan = end
        depth = 0
        while scan < len(source):
            char = source[scan]
            if char == "{" and depth == 0:
                break
            if char == ";" and depth == 0:
                break
            scan += 1
        if scan >= len(source):
            end = scan
        elif source[scan] == ";":
            end = scan + 1
        else:
            depth = 0
            while scan < len(source):
                if source[scan] == "{":
                    depth += 1
                elif source[scan] == "}":
                    depth -= 1
                    if depth == 0:
                        scan += 1
                        break
                scan += 1
            end = scan
        for index in range(found, end):
            if chars[index] != "\n":
                chars[index] = " "
        cursor = end
    return "".join(chars)


def count_source(source: str) -> int:
    """Counts budget tokens in one source, test items and comment lines out."""
    total = 0
    for line in mask_test_items(source).splitlines():
        if line.lstrip().startswith("//"):
            continue
        total += sum(len(token.findall(line)) for token in TOKENS)
    return total


def collect(crates_dir: Path = DEFAULT_CRATES) -> dict[str, int]:
    """Counts each workspace crate's library paths, keyed by crate name."""
    counts: dict[str, int] = {}
    for crate in sorted(crates_dir.iterdir()):
        src = crate / "src"
        if not src.is_dir():
            continue
        counts[crate.name] = sum(
            count_source(path.read_text()) for path in sorted(src.rglob("*.rs"))
        )
    return counts


def load(path: Path = DEFAULT_BUDGET) -> dict:
    return json.loads(path.read_text())


def write_budget(counts: dict[str, int], path: Path = DEFAULT_BUDGET) -> dict:
    """Writes ``counts`` as the ceilings and returns the document."""
    document = {
        "schema": 1,
        "tokens": TOKEN_NAMES,
        "crates": dict(sorted(counts.items())),
        "total": sum(counts.values()),
    }
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(json.dumps(document, indent=2) + "\n")
    return document


def check(budget: dict, counts: dict[str, int]) -> list[str]:
    """Compares counts against the ceilings; returns one message per breach."""
    errors: list[str] = []
    if budget.get("schema") != 1:
        errors.append(f"schema must be 1, got {budget.get('schema')!r}")
    ceilings = budget.get("crates")
    if not isinstance(ceilings, dict):
        return [*errors, "the budget carries no crates object"]
    for name, count in counts.items():
        ceiling = ceilings.get(name)
        if not isinstance(ceiling, int) or isinstance(ceiling, bool):
            errors.append(f"{name}: no integer ceiling in the budget (got {ceiling!r})")
        elif ceiling < 0:
            errors.append(f"{name}: negative ceiling {ceiling}")
        elif count > ceiling:
            errors.append(
                f"{name}: {count} lib-path panic tokens exceed the ceiling {ceiling} "
                "— remove the panic or annotate the seam and ratchet with --update"
            )
    for name in ceilings:
        if name not in counts:
            errors.append(f"{name}: the budget names a crate the workspace does not have")
    total = budget.get("total")
    if isinstance(total, int) and total != sum(v for v in ceilings.values() if isinstance(v, int)):
        errors.append(
            f"total {total} does not equal the sum of the ceilings "
            f"{sum(v for v in ceilings.values() if isinstance(v, int))}"
        )
    return errors


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--budget", type=Path, default=DEFAULT_BUDGET)
    parser.add_argument("--crates", type=Path, default=DEFAULT_CRATES)
    parser.add_argument(
        "--update",
        action="store_true",
        help="write the current counts as the new ceilings (ratchet down)",
    )
    args = parser.parse_args(argv)
    counts = collect(args.crates)
    if args.update:
        document = write_budget(counts, args.budget)
        print(f"panic budget written: total {document['total']} across {len(counts)} crates")
        return 0
    try:
        budget = load(args.budget)
    except (OSError, json.JSONDecodeError) as exc:
        print(f"error: {exc}", file=sys.stderr)
        return 1
    errors = check(budget, counts)
    if errors:
        for error in errors:
            print(f"error: {error}", file=sys.stderr)
        return 1
    print(f"panic budget green: total {sum(counts.values())} across {len(counts)} crates")
    return 0


if __name__ == "__main__":
    sys.exit(main())
