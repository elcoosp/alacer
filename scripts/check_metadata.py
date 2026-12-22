#!/usr/bin/env python3
"""Checks the twelve crate manifests' publish metadata (M193, ADR-0262).

Each workspace member must inherit the shared identity (license, authors,
repository, keywords, categories, readme) from `[workspace.package]`,
declare its own description, and carry a `[package.metadata.docs.rs]`
block with `all-features = true` and the `docsrs` rustdoc cfg. A crate
whose sources branch on `cfg(target_os)` must also list the platforms it
documents in `targets` - docs.rs builds each listed target, so the list is
the set of platforms the crate claims to support, never a decoration.

Usage: ``python3 scripts/check_metadata.py``
"""

from __future__ import annotations

import sys
import tomllib
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
CRATES = ROOT / "crates"


def manifest(path: Path) -> dict:
    with path.open("rb") as handle:
        return tomllib.load(handle)


def inherited(value: object) -> bool:
    return isinstance(value, dict) and value.get("workspace") is True


def keyword_errors(keywords: list[str]) -> list[str]:
    errors = []
    if not 1 <= len(keywords) <= 5:
        errors.append(f"{len(keywords)} keywords (crates.io allows 1-5)")
    for keyword in keywords:
        if keyword != keyword.lower():
            errors.append(f"keyword {keyword!r} is not lowercase")
        if len(keyword) > 20:
            errors.append(f"keyword {keyword!r} is over 20 characters")
        if not all(c.isalnum() or c in "-_" for c in keyword):
            errors.append(f"keyword {keyword!r} has an invalid character")
    if len(set(keywords)) != len(keywords):
        errors.append("duplicate keyword")
    return errors


def category_errors(categories: list[str]) -> list[str]:
    known_prefixes = {
        "development-tools",
        "graphics",
        "gui",
        "accessibility",
        "rendering",
        "text-processing",
        "internationalization",
        "science",
        "parser-implementations",
    }
    errors = []
    for category in categories:
        parts = category.split("::")
        if not all(parts):
            errors.append(f"category {category!r} has an empty segment")
            continue
        if parts[0] != parts[0].lower():
            errors.append(f"category {category!r}: the top-level slug is lowercase")
        for part in parts:
            if part != part.lower():
                errors.append(f"category {category!r}: slugs are lowercase")
                break
        if parts[0] not in known_prefixes:
            errors.append(f"category {category!r} is not a crates.io category slug")
    return errors


def docs_targets(path: Path) -> list[str]:
    """The targets a crate must document: the OSes its source branches on."""
    source = "\n".join(
        file.read_text(errors="ignore") for file in (path / "src").glob("**/*.rs")
    )
    found = set()
    for os_name in ("linux", "macos", "windows"):
        if f'target_os = "{os_name}"' in source:
            found.add(os_name)
    return sorted(found)


TARGET_OS = {
    "x86_64-unknown-linux-gnu": "linux",
    "aarch64-apple-darwin": "macos",
    "x86_64-pc-windows-msvc": "windows",
}


def crate_errors(path: Path, workspace: dict) -> list[str]:
    data = manifest(path / "Cargo.toml")
    package = data.get("package", {})
    name = package.get("name", path.name)
    errors: list[str] = []
    if not package.get("description"):
        errors.append(f"{name}: no description")
    for field in ("license", "authors", "repository", "keywords", "categories"):
        if not inherited(package.get(field)):
            errors.append(f"{name}: {field} is not inherited from the workspace")
    if not (inherited(package.get("readme")) or package.get("readme")):
        errors.append(f"{name}: no readme")
    docs = package.get("metadata", {}).get("docs", {}).get("rs", {})
    if docs.get("all-features") is not True:
        errors.append(f"{name}: docs.rs metadata lacks all-features = true")
    args = docs.get("rustdoc-args", [])
    if "docsrs" not in " ".join(args):
        errors.append(f"{name}: docs.rs metadata lacks the docsrs rustdoc cfg")
    wanted = docs_targets(path)
    listed = {TARGET_OS.get(target, target) for target in docs.get("targets", [])}
    if wanted and not set(wanted).issubset(listed):
        errors.append(f"{name}: source branches on {wanted} but docs targets are {sorted(listed)}")
    keyword_errors(workspace.get("keywords", []))
    errors.extend(f"{name}: {error}" for error in keyword_errors(package.get("keywords", workspace.get("keywords", []))) if inherited(package.get("keywords")))
    return errors


def main() -> int:
    workspace = manifest(ROOT / "Cargo.toml").get("workspace", {}).get("package", {})
    shared = workspace
    errors: list[str] = []
    errors.extend(keyword_errors(shared.get("keywords", [])))
    errors.extend(category_errors(shared.get("categories", [])))
    if not shared.get("readme"):
        errors.append("workspace: no readme")
    for path in sorted(CRATES.iterdir()):
        if (path / "Cargo.toml").is_file():
            errors.extend(crate_errors(path, shared))
    if errors:
        for error in errors:
            print(f"error: {error}", file=sys.stderr)
        return 1
    print(f"metadata green: {len(list(CRATES.glob('*/Cargo.toml')))} crates")
    return 0


if __name__ == "__main__":
    sys.exit(main())
