#!/usr/bin/env python3
"""Checks the public API against the accepted semver baseline (G15, M190).

The baseline is the **last accepted API state**, not the last release tag.
`docs/production/api/<crate>.txt` holds the normalized `cargo public-api
--simplified` listing for each workspace crate; this script regenerates the
current surface and fails when a baseline item is gone.

Why not compare against `v0.17.0` directly? The pre-1.0 architecture work
after that tag removed and renamed items on purpose (the M162 report records
them), so a tag-based gate would fail on day one. `docs/production/semver.md`
records those as accepted history; the baseline is re-accepted only by an
explicit PR that runs `--accept` and reviews the file diff.

What a baseline diff can see:

- a removed or renamed public item (the baseline line is gone);
- a changed signature (the old line is gone, a new one appears);
- a removed enum variant, struct field, trait method or impl.

What it cannot see on its own: whether a *newly added* trait method has a
default body, and whether a *newly added* enum variant lands on an exhaustive
enum. Those are policy classes in `semver.md`, caught by review and by the
`cargo semver-checks` report job. Additions are reported but never fail.

Usage (from the repository root):

    python3 scripts/check_semver.py            # gate: fail on a new break
    python3 scripts/check_semver.py --accept   # re-baseline (explicit PR)
    python3 scripts/check_semver.py --from-dir <dir>   # offline/test surfaces
"""

from __future__ import annotations

import argparse
import re
import subprocess
import sys
from pathlib import Path

try:
    import tomllib
except ModuleNotFoundError:  # Python < 3.11 (the local macOS default)
    tomllib = None  # type: ignore[assignment]

ROOT = Path(__file__).resolve().parent.parent
DEFAULT_BASELINE = ROOT / "docs" / "production" / "api"
DEFAULT_MANIFEST = ROOT / "Cargo.toml"

#: The documented generator. Pinned by the report in `semver.md`.
GENERATOR = ("cargo", "public-api", "--simplified")


def workspace_crates(manifest: Path = DEFAULT_MANIFEST) -> list[str]:
    """Every workspace member's package name, sorted."""
    text = manifest.read_text(encoding="utf-8")
    if tomllib is not None:
        members = tomllib.loads(text)["workspace"]["members"]
    else:
        block = re.search(r"members\s*=\s*\[(.*?)\]", text, re.S)
        members = re.findall(r'"([^"]+)"', block.group(1) if block else "")
    return sorted(member.rsplit("/", 1)[-1] for member in members)


def normalize(text: str) -> list[str]:
    """One sorted, de-duplicated entry per public item.

    Trailing whitespace and blank lines are dropped; the order
    `cargo public-api` emits is not stable across runs, the set is.
    """
    return sorted({line.rstrip() for line in text.splitlines() if line.strip()})


def read_surface(path: Path) -> list[str]:
    return normalize(path.read_text(encoding="utf-8"))


def write_surface(path: Path, lines: list[str]) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    body = "\n".join(lines)
    path.write_text(body + ("\n" if body else ""), encoding="utf-8")


def generate_surface(crate: str, root: Path = ROOT) -> list[str]:
    """Run the documented generator for one crate."""
    command = [*GENERATOR, "-p", crate]
    result = subprocess.run(
        command, cwd=root, capture_output=True, text=True, check=False
    )
    if result.returncode != 0:
        raise RuntimeError(
            f"{' '.join(command)} failed for {crate}:\n{result.stderr}"
        )
    return normalize(result.stdout)


def load_surfaces(
    crates: list[str], from_dir: Path | None, root: Path = ROOT
) -> dict[str, list[str]]:
    """The current surface: read pre-generated files or run the generator."""
    if from_dir is not None:
        return {crate: read_surface(from_dir / f"{crate}.txt") for crate in crates}
    return {crate: generate_surface(crate, root) for crate in crates}


def diff(baseline: list[str], current: list[str]) -> tuple[list[str], list[str]]:
    """Return ``(removed, added)``. A changed signature is one of each."""
    base, cur = set(baseline), set(current)
    return sorted(base - cur), sorted(cur - base)


def compare(
    baseline_dir: Path, surfaces: dict[str, list[str]]
) -> list[str]:
    """Every break, as report lines; an empty list means the gate passes."""
    breaks: list[str] = []
    for crate in sorted(surfaces):
        path = baseline_dir / f"{crate}.txt"
        if not path.exists():
            breaks.append(
                f"{crate}: no baseline at {path} (run --accept to record one)"
            )
            continue
        removed, added = diff(read_surface(path), surfaces[crate])
        if removed:
            breaks.append(f"{crate}: {len(removed)} removed or changed item(s)")
            breaks.extend(f"  - {item}" for item in removed)
        for item in added:
            print(f"{crate}: + {item}")
    return breaks


def accept(baseline_dir: Path, surfaces: dict[str, list[str]]) -> int:
    """Write the current surface as the new baseline; return changed files."""
    changed = 0
    for crate in sorted(surfaces):
        path = baseline_dir / f"{crate}.txt"
        old = read_surface(path) if path.exists() else []
        if old != surfaces[crate]:
            changed += 1
            removed, added = diff(old, surfaces[crate])
            print(
                f"{crate}: re-baselined ({len(removed)} removed, "
                f"{len(added)} added)"
            )
        write_surface(path, surfaces[crate])
    return changed


def parse_args(argv: list[str] | None) -> argparse.Namespace:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument(
        "--baseline-dir",
        type=Path,
        default=DEFAULT_BASELINE,
        help="directory of per-crate baseline listings",
    )
    parser.add_argument(
        "--from-dir",
        type=Path,
        default=None,
        help="read pre-generated surfaces from this directory instead of cargo",
    )
    parser.add_argument(
        "--crates",
        default=None,
        help="comma-separated crate subset (default: every workspace member)",
    )
    parser.add_argument(
        "--accept",
        action="store_true",
        help="write the current surface as the new baseline",
    )
    return parser.parse_args(argv)


def main(argv: list[str] | None = None) -> int:
    args = parse_args(argv)
    crates = (
        [crate.strip() for crate in args.crates.split(",") if crate.strip()]
        if args.crates
        else workspace_crates()
    )
    surfaces = load_surfaces(crates, args.from_dir)
    if args.accept:
        changed = accept(args.baseline_dir, surfaces)
        print(f"baseline: {changed} crate(s) re-accepted under {args.baseline_dir}")
        return 0
    breaks = compare(args.baseline_dir, surfaces)
    if breaks:
        print("semver gate: BREAK against the accepted baseline", file=sys.stderr)
        for line in breaks:
            print(line, file=sys.stderr)
        print(
            "If the break is intended, deprecate for >= 1 minor or re-baseline "
            "explicitly with --accept in a reviewed PR (docs/production/semver.md).",
            file=sys.stderr,
        )
        return 1
    print(f"semver gate: OK ({len(crates)} crate(s), no new break)")
    return 0


if __name__ == "__main__":
    sys.exit(main())
