#!/usr/bin/env python3
"""Generates the repository's NOTICE (M202, ADR-0264).

Reads `cargo metadata` (the resolved workspace and its whole dependency
graph) and emits:

- the project's own dual-license statement;
- one section per license expression, listing the crates that declare it;
- the provenance table: the adopted cores whose algorithms the project
  composes (A2) and the upstream whose idea a file carries (A5's
  upstream-first rule), each with its license.

Usage::

    python3 scripts/gen_notice.py            # print
    python3 scripts/gen_notice.py --write    # rewrite NOTICE
    python3 scripts/gen_notice.py --check    # fail on drift
"""

from __future__ import annotations

import argparse
import json
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
NOTICE = ROOT / "NOTICE"

HEADER = """Alacer
=====

Copyright the Alacer developers.

Alacer is dual-licensed under the MIT License OR the Apache License,
Version 2.0 (see LICENSE-MIT and LICENSE-APACHE). Each file is available
under both, at your option.

This product includes software developed by third parties. Every crate
below is an unmodified dependency from crates.io, grouped by the license
it declares; no third-party source is copied into this repository (the
clean-room rule, architecture A2/A5). The provenance table at the end
names the upstream projects Alacer composes or takes an idea from.

Third-party crates
------------------
"""

PROVENANCE = [
    ("reactive_graph", "MIT OR Apache-2.0", "the reactive owner and effect machinery (ADR-6)"),
    ("taffy", "MIT", "the layout tree and flexbox/grid solver"),
    ("parley", "MIT OR Apache-2.0", "text shaping and line breaking"),
    ("swash", "MIT OR Apache-2.0", "glyph outlines and rasterization"),
    ("accesskit", "MIT OR Apache-2.0", "the accessibility tree vocabulary"),
    ("accesskit_winit", "MIT OR Apache-2.0", "the platform AT adapters"),
    ("winit", "Apache-2.0", "the window and event loop"),
    ("wgpu", "MIT OR Apache-2.0", "the GPU present path"),
    ("tiny-skia", "BSD-3-Clause", "the software rasterizer"),
    ("softbuffer", "MIT OR Apache-2.0", "the software present path"),
    ("arboard", "MIT OR Apache-2.0", "the clipboard engine"),
    ("muda", "MIT OR Apache-2.0", "the native menu model"),
    ("rfd", "MIT", "the native dialogs"),
    ("tray-icon", "MIT OR Apache-2.0", "the tray icon"),
    ("usvg", "MPL-2.0", "SVG parsing"),
    ("resvg", "MPL-2.0", "SVG rasterization"),
    ("image", "MIT OR Apache-2.0", "raster decoding"),
    ("unicode-bidi", "MIT OR Apache-2.0", "bidi resolution (UAX #9)"),
    ("icu_segmenter", "Unicode-3.0", "UAX #29 segmentation"),
    ("icu_plurals", "Unicode-3.0", "CLDR plural categories"),
    ("icu_decimal", "Unicode-3.0", "locale number formatting"),
    ("icu_datetime", "Unicode-3.0", "locale date formatting"),
    ("any_spawner", "MIT OR Apache-2.0", "the async executor contract"),
]


def metadata() -> dict:
    out = subprocess.run(
        ["cargo", "metadata", "--format-version", "1", "--all-features"],
        cwd=ROOT,
        check=True,
        capture_output=True,
        text=True,
    ).stdout
    return json.loads(out)


def render() -> str:
    data = metadata()
    workspace = {package["name"] for package in data["packages"] if package["source"] is None}
    groups: dict[str, list[str]] = {}
    for package in data["packages"]:
        if package["name"] in workspace:
            continue
        license = package.get("license") or "UNKNOWN"
        groups.setdefault(license, []).append(f'{package["name"]} {package["version"]}')
    lines = [HEADER]
    for license in sorted(groups, key=lambda key: (-len(groups[key]), key)):
        lines.append(f"\n{license}\n{'-' * len(license)}")
        lines.extend(f"  {crate}" for crate in sorted(groups[license]))
    lines.append("\n\nProvenance\n----------\n")
    lines.append("The upstream projects this framework composes (adopted cores, A2) or\n"
                 "takes a documented idea from (A5, upstream-first):\n")
    for name, license, why in PROVENANCE:
        lines.append(f"  {name:<18} {license:<22} {why}")
    lines.append("")
    return "\n".join(lines)


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--write", action="store_true")
    parser.add_argument("--check", action="store_true")
    args = parser.parse_args()
    rendered = render()
    if args.write:
        NOTICE.write_text(rendered)
        print(f"wrote {NOTICE}")
        return 0
    if args.check:
        if not NOTICE.is_file():
            print("error: NOTICE is missing", file=sys.stderr)
            return 1
        if NOTICE.read_text() != rendered:
            print("error: NOTICE is stale; run python3 scripts/gen_notice.py --write", file=sys.stderr)
            return 1
        print("NOTICE is current")
        return 0
    print(rendered, end="")
    return 0


if __name__ == "__main__":
    sys.exit(main())
