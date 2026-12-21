#!/usr/bin/env python3
"""Check the Alacer book: relative links resolve, Rust fences compile.

The book is `docs/book` (mdBook). Two rules are enforced:

1. **Links.** Every inline link or image in a chapter that is not external
   (`http:`, `https:`, `mailto:`, ...) and not a bare `#fragment` must
   resolve, relative to the chapter that contains it. Links inside fenced
   code blocks are not links and are ignored. A leading `/` resolves against
   the book's `src/` root (mdBook's own convention).
2. **Code.** Every ```rust fence compiles as a doctest-equivalent: the block
   is wrapped in `fn main` unless it already declares one, rustdoc's hidden
   lines (`# ...`, `## ...`) are honored, inner attributes are hoisted, and
   the whole set is checked in one throwaway cargo project that depends on
   the workspace crates by path. A fence marked ```rust,ignore is skipped
   only when its first line is a comment documenting why: `// ignore: <reason>`.

Run from the repo root: ``python3 scripts/check_book_links.py``.
"""

from __future__ import annotations

import argparse
import os
import re
import subprocess
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
BOOK = ROOT / "docs" / "book"
SRC = BOOK / "src"

# `[text](target)` and `![alt](target "title")`.
LINK = re.compile(r"!?\[[^\]]*\]\(([^)\s]+)(?:\s+\"[^\"]*\")?\)")
FENCE = re.compile(r"^(\s*)```(.*)$")
SCHEME = re.compile(r"^[a-zA-Z][a-zA-Z0-9+.-]*:")
IGNORE_REASON = re.compile(r"^//\s*ignore:\s*\S")


def display(path: Path) -> str:
    """`path` relative to the repo when it is inside it, else absolute."""
    try:
        return str(path.relative_to(ROOT))
    except ValueError:
        return str(path)


def chapter_files(src: Path = SRC) -> list[Path]:
    """Every chapter: all markdown under `src`, minus the summary itself."""
    return sorted(path for path in src.rglob("*.md") if path.name != "SUMMARY.md")


def strip_fences(text: str) -> str:
    """Blank out fenced code blocks so their contents are never parsed."""
    kept: list[str] = []
    in_fence = False
    for line in text.splitlines():
        if FENCE.match(line):
            in_fence = not in_fence
            kept.append("")
        elif in_fence:
            kept.append("")
        else:
            kept.append(line)
    return "\n".join(kept)


def check_links(src: Path = SRC) -> list[str]:
    """Every relative link in every chapter must resolve."""
    errors: list[str] = []
    for path in chapter_files(src):
        text = strip_fences(path.read_text(encoding="utf-8"))
        for target in LINK.findall(text):
            if target.startswith("#") or SCHEME.match(target):
                continue
            location = target.split("#", 1)[0].split("?", 1)[0]
            if not location:
                continue
            if location.startswith("/"):
                resolved = (src / location.lstrip("/")).resolve()
            else:
                resolved = (path.parent / location).resolve()
            if not resolved.exists():
                errors.append(
                    f"{display(path)}: broken link {target!r} -> {resolved}"
                )
    return errors


def rust_blocks(src: Path = SRC):
    """Yield `(path, line, info, body)` for every ```rust fence."""
    for path in chapter_files(src):
        lines = path.read_text(encoding="utf-8").splitlines()
        index = 0
        while index < len(lines):
            match = FENCE.match(lines[index])
            if not match:
                index += 1
                continue
            info = match.group(2).strip()
            start = index + 2  # 1-based line of the first body line
            body: list[str] = []
            index += 1
            while index < len(lines) and not FENCE.match(lines[index]):
                body.append(lines[index])
                index += 1
            if info.split(",")[0].strip() == "rust":
                yield path, start, info, body
            index += 1


def prepare(body: list[str]) -> str:
    """Turn a fence body into a doctest-equivalent compilation unit.

    - inner attributes (`#![...]`) are hoisted to the top of the file;
    - rustdoc hidden lines are honored (`# ` hides, `##` escapes);
    - a block without `fn main` is wrapped in one.
    """
    inner: list[str] = []
    code: list[str] = []
    for line in body:
        if line.startswith("#![") and not code:
            inner.append(line)
        else:
            code.append(line)

    visible: list[str] = []
    for line in code:
        stripped = line.lstrip()
        indent = line[: len(line) - len(stripped)]
        if stripped.startswith("##"):
            visible.append(indent + stripped[1:])
        elif stripped.startswith("# "):
            visible.append(indent + stripped[2:])
        else:
            visible.append(line)

    text = "\n".join(visible)
    if re.search(r"\bfn\s+main\s*\(", text):
        unit = text
    else:
        unit = f"fn main() {{\n{text}\n}}"
    return "\n".join([*inner, "", unit, ""])


def plan_code_blocks(src: Path = SRC) -> tuple[list[tuple[Path, int, str]], list[str]]:
    """Split the Rust fences into compilable units and `ignore` diagnostics.

    Returns `(units, errors)` where a unit is `(path, line, code)`. An
    ignored fence is allowed only with a documented reason.
    """
    units: list[tuple[Path, int, str]] = []
    errors: list[str] = []
    for path, line, info, body in rust_blocks(src):
        attributes = {part.strip() for part in info.split(",")}
        if "ignore" in attributes:
            reason = next((row.strip() for row in body if row.strip().startswith("//")), "")
            if not IGNORE_REASON.match(reason):
                errors.append(
                    f"{display(path)}:{line}: rust,ignore without a documented "
                    "reason (first line must read `// ignore: <reason>`)"
                )
            continue
        units.append((path, line, prepare(body)))
    return units, errors


def cargo_project(units: list[tuple[Path, int, str]], project: Path) -> None:
    """Write one integration-test file per unit into a throwaway crate."""
    (project / "src").mkdir(parents=True)
    (project / "src" / "lib.rs").write_text("", encoding="utf-8")
    (project / "tests").mkdir()
    for index, (_, _, code) in enumerate(units):
        (project / "tests" / f"block_{index:03}.rs").write_text(code, encoding="utf-8")
    (project / "Cargo.toml").write_text(
        "\n".join(
            [
                "[package]",
                'name = "book-doctests"',
                'version = "0.0.0"',
                'edition = "2024"',
                "",
                "[workspace]",
                "",
                "[dependencies]",
                f'alacer = {{ path = "{ROOT / "crates" / "alacer"}" }}',
                f'alacer-core = {{ path = "{ROOT / "crates" / "alacer-core"}" }}',
                f'alacer-view = {{ path = "{ROOT / "crates" / "alacer-view"}" }}',
                'reactive_graph = "0.2.16"',
                "",
            ]
        ),
        encoding="utf-8",
    )


def check_code(src: Path = SRC, cargo: str = "cargo") -> list[str]:
    """Compile every non-ignored Rust fence in one cargo check."""
    units, errors = plan_code_blocks(src)
    if not units:
        return errors
    with tempfile.TemporaryDirectory(prefix="alacer-book-") as temp:
        project = Path(temp)
        cargo_project(units, project)
        manifest = "\n".join(
            f"  block_{index:03}.rs -> {display(path)}:{line}"
            for index, (path, line, _) in enumerate(units)
        )
        result = subprocess.run(  # noqa: S603 - fixed argv, no shell
            [cargo, "check", "--tests", "--quiet"],
            cwd=project,
            capture_output=True,
            text=True,
            check=False,
            env={**os.environ, "CARGO_TARGET_DIR": str(ROOT / "target")},
        )
        if result.returncode != 0:
            errors.append(
                "the book's Rust blocks do not compile:\n"
                f"{manifest}\n{result.stderr.strip()}"
            )
    return errors


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "--links-only",
        action="store_true",
        help="skip compiling Rust fences",
    )
    args = parser.parse_args(argv)
    errors = check_links()
    if not args.links_only:
        errors += check_code()
    if errors:
        print("\n\n".join(errors), file=sys.stderr)
        return 1
    print(f"book ok: {len(chapter_files())} chapters, links and Rust fences clean")
    return 0


if __name__ == "__main__":
    sys.exit(main())
