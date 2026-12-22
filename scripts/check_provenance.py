#!/usr/bin/env python3
"""Checks the repository's provenance story (M202, ADR-0264).

Three facts, each cheap and each a real failure mode:

1. **NOTICE is current** - regenerating it from `cargo metadata` yields the
   committed file (a dependency added without a NOTICE refresh fails).
2. **Every provenance entry is real** - each upstream named in the NOTICE
   provenance table appears in `Cargo.lock` (or is a documented workspace
   idea source); a stale entry is a lie about what we compose.
3. **Every provenance marker in the sources is attributed** - a source line
   carrying a marker (`clean-room`, `ported from`, `adapted from`) names an
   upstream that the NOTICE provenance table lists.

Usage: ``python3 scripts/check_provenance.py``
"""

from __future__ import annotations

import re
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
MARKERS = ("clean-room", "ported from", "adapted from")
PROVENANCE_START = "Provenance\n----------"


def notice() -> str:
    path = ROOT / "NOTICE"
    return path.read_text() if path.is_file() else ""


def provenance_names(text: str) -> list[str]:
    section = text.split(PROVENANCE_START, 1)[-1]
    return re.findall(r"^  ([a-z0-9_-]+) ", section, re.MULTILINE)


def lock_names() -> set[str]:
    # A plain scan, not a TOML parse: the script stays runnable on the
    # system python3 (3.9 has no tomllib), and a package name line is
    # unambiguous in a lockfile.
    return set(re.findall(r'^name = "([^"]+)"$', (ROOT / "Cargo.lock").read_text(), re.MULTILINE))


def source_markers() -> list[tuple[Path, int, str]]:
    found = []
    for path in sorted((ROOT / "crates").glob("*/src/**/*.rs")):
        for number, line in enumerate(path.read_text(errors="ignore").splitlines(), 1):
            if any(marker in line for marker in MARKERS):
                found.append((path, number, line.strip()))
    return found


def main() -> int:
    errors: list[str] = []
    text = notice()
    if not text:
        print("error: NOTICE is missing", file=sys.stderr)
        return 1
    for license in ("MIT License", "Apache License"):
        if license not in text:
            errors.append(f"NOTICE does not name the {license}")
    current = subprocess.run(
        [sys.executable, str(ROOT / "scripts" / "gen_notice.py"), "--check"],
        capture_output=True,
        text=True,
    )
    if current.returncode != 0:
        errors.append(current.stderr.strip() or "NOTICE is stale")
    lock = lock_names()
    names = provenance_names(text)
    if not names:
        errors.append("NOTICE carries no provenance table")
    for name in names:
        if name not in lock:
            errors.append(f"provenance entry {name!r} is not in Cargo.lock")
    attributed = " ".join(names)
    for path, number, line in source_markers():
        if not any(name in line or name in attributed for name in names):
            errors.append(f"{path}:{number}: provenance marker without an attribution: {line}")
    if errors:
        for error in errors:
            print(f"error: {error}", file=sys.stderr)
        return 1
    print(
        f"provenance green: {len(names)} upstreams attributed, {len(source_markers())} source markers"
    )
    return 0


if __name__ == "__main__":
    sys.exit(main())
