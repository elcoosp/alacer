#!/usr/bin/env python3
"""Assemble the versioned GitHub Pages site for the Alacer book.

The book is deployed under a version path, never at the site root:

```text
_site/
├── index.html                 redirect -> book/latest/
└── book/
    ├── index.html             the versions index
    ├── latest/index.html      redirect -> ../<newest>/
    ├── 0.29.0/index.html      one mdBook build per release
    └── 0.30.0/index.html
```

The version of a build is **derived**, never hardcoded:

- on a release tag (`GITHUB_REF_TYPE=tag`, `GITHUB_REF_NAME=v0.29.0`) it is the
  tag, normalized to `0.29.0`;
- on a branch push it is the workspace version, read from
  `[workspace.package] version` in `Cargo.toml`.

With `--tags` every release tag whose tree contains `docs/book/book.toml` is
rebuilt as well, so each deploy is a complete site and does not depend on
what a previous deploy left behind (the Pages artifact replaces the site
whole). A tag that fails to build is reported and skipped; the version being
released is always fatal.

Run from the repo root: ``python3 scripts/build_book.py --out _site --tags``.
"""

from __future__ import annotations

import argparse
import io
import os
import re
import shutil
import subprocess
import sys
import tarfile
import tempfile
from pathlib import Path
from typing import Dict, List, Optional

ROOT = Path(__file__).resolve().parent.parent
BOOK = ROOT / "docs" / "book"
DEFAULT_PREFIX = "book"
VERSION_LINE = re.compile(r'^version\s*=\s*"([^"]+)"', re.MULTILINE)


def workspace_version(root: Path = ROOT) -> str:
    """The `[workspace.package] version`, without a `v` prefix."""
    manifest = (root / "Cargo.toml").read_text(encoding="utf-8")
    _, separator, package = manifest.partition("[workspace.package]")
    if not separator:
        raise SystemExit("Cargo.toml has no [workspace.package] section")
    match = VERSION_LINE.search(package)
    if not match:
        raise SystemExit("[workspace.package] declares no version")
    return normalize(match.group(1))


def normalize(version: str) -> str:
    """`v0.29.0` -> `0.29.0`; anything else is stripped and kept."""
    version = version.strip()
    return version[1:] if version.startswith("v") else version


def version_key(version: str) -> List[int]:
    """Sort key for versions: the numeric components, padded together."""
    parts = [int(part) for part in re.findall(r"\d+", version)]
    return parts + [0] * (4 - len(parts))


def resolved_version(explicit: Optional[str]) -> str:
    """The version this run publishes: explicit, else the tag, else the workspace."""
    if explicit:
        return normalize(explicit)
    if os.environ.get("GITHUB_REF_TYPE") == "tag":
        return normalize(os.environ["GITHUB_REF_NAME"])
    return workspace_version()


def git(root: Path, *args: str) -> subprocess.CompletedProcess:
    return subprocess.run(
        ["git", *args], cwd=root, capture_output=True, text=True, check=True
    )


def tagged_books(root: Path) -> List[str]:
    """Release tags whose tree contains the book, newest first."""
    tags = git(root, "tag", "-l", "v*").stdout.split()
    present = []
    for tag in tags:
        exists = subprocess.run(
            ["git", "cat-file", "-e", f"{tag}:docs/book/book.toml"],
            cwd=root,
            capture_output=True,
            check=False,
        )
        if exists.returncode == 0:
            present.append(tag)
    return sorted(present, key=version_key, reverse=True)


def extract_tag(root: Path, tag: str, dest: Path) -> Path:
    """Extract `docs/book` at `tag` into `dest`, refusing paths that escape it."""
    archive = subprocess.run(
        ["git", "archive", "--format=tar", tag, "docs/book"],
        cwd=root,
        capture_output=True,
        check=True,
    )
    with tarfile.open(fileobj=io.BytesIO(archive.stdout)) as tar:
        for member in tar.getmembers():
            target = (dest / member.name).resolve()
            if dest.resolve() not in target.parents and target != dest.resolve():
                raise SystemExit(f"refusing unsafe path in {tag}: {member.name}")
        tar.extractall(dest)  # noqa: S202 - membership checked above
    return dest / "docs" / "book"


def build(source: Path, dest: Path) -> None:
    """Run mdBook for `source` into the absolute `dest` directory."""
    dest.parent.mkdir(parents=True, exist_ok=True)
    subprocess.run(
        ["mdbook", "build", str(source), "--dest-dir", str(dest.resolve())],
        check=True,
    )


def built_versions(out: Path, prefix: str) -> List[str]:
    """Every version directory with a rendered index, newest first."""
    root = out / prefix
    if not root.is_dir():
        return []
    versions = [
        entry.name
        for entry in root.iterdir()
        if entry.is_dir() and (entry / "index.html").is_file()
    ]
    return sorted(versions, key=version_key, reverse=True)


def redirect_page(target: str) -> str:
    """A meta-refresh redirect with a readable fallback link."""
    return f"""<!DOCTYPE html>
<html lang="en">
  <head>
    <meta charset="utf-8">
    <title>The Alacer Book</title>
    <meta http-equiv="refresh" content="0; url={target}">
    <link rel="canonical" href="{target}">
  </head>
  <body>
    <p>Redirecting to <a href="{target}">{target}</a>…</p>
  </body>
</html>
"""


def versions_index(versions: List[str], latest: str, current: str) -> str:
    """The versions index: one link per deployed build."""
    rows = []
    for version in versions:
        marks = []
        if version == latest:
            marks.append("latest")
        if version == current:
            marks.append("current")
        suffix = f" <em>({', '.join(marks)})</em>" if marks else ""
        rows.append(f'      <li><a href="{version}/">{version}</a>{suffix}</li>')
    items = "\n".join(rows)
    return f"""<!DOCTYPE html>
<html lang="en">
  <head>
    <meta charset="utf-8">
    <meta name="viewport" content="width=device-width, initial-scale=1">
    <title>The Alacer Book</title>
    <style>
      body {{ font-family: system-ui, sans-serif; margin: 4rem auto; max-width: 40rem; }}
      li {{ line-height: 1.8; }}
    </style>
  </head>
  <body>
    <h1>The Alacer Book</h1>
    <p>Every published version, newest first. The <a href="latest/">latest</a> build is the current release.</p>
    <ul>
{items}
    </ul>
  </body>
</html>
"""


def assemble(out: Path, prefix: str, current: str) -> List[str]:
    """Write the root redirect, the latest redirect and the versions index."""
    versions = built_versions(out, prefix)
    if not versions:
        raise SystemExit(f"no built versions under {out / prefix}")
    if current not in versions:
        raise SystemExit(f"version {current} is not among the built versions {versions}")
    latest = versions[0]
    root = out / prefix
    (root / "latest").mkdir(parents=True, exist_ok=True)
    (root / "latest" / "index.html").write_text(
        redirect_page(f"../{latest}/"), encoding="utf-8"
    )
    (root / "index.html").write_text(
        versions_index(versions, latest, current), encoding="utf-8"
    )
    out.mkdir(parents=True, exist_ok=True)
    (out / "index.html").write_text(
        redirect_page(f"{prefix}/latest/"), encoding="utf-8"
    )
    return versions


def main(argv: Optional[List[str]] = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--out", default="_site", help="the site directory")
    parser.add_argument("--prefix", default=DEFAULT_PREFIX, help="the book's path")
    parser.add_argument(
        "--version",
        default=None,
        help="release tag or version; defaults to the tag or workspace version",
    )
    parser.add_argument(
        "--tags",
        action="store_true",
        help="also rebuild every release tag that contains the book",
    )
    parser.add_argument(
        "--no-build",
        action="store_true",
        help="only assemble the index from version directories already built",
    )
    parser.add_argument(
        "--print-version",
        action="store_true",
        help="print the resolved version and exit",
    )
    args = parser.parse_args(argv)

    if args.print_version:
        print(resolved_version(args.version))
        return 0

    current = resolved_version(args.version)
    out = Path(args.out).resolve()

    if not args.no_build:
        if args.tags:
            for tag in tagged_books(ROOT):
                version = normalize(tag)
                if version == current:
                    continue
                dest = out / args.prefix / version
                with tempfile.TemporaryDirectory(prefix="alacer-book-") as temp:
                    try:
                        source = extract_tag(ROOT, tag, Path(temp))
                        build(source, dest)
                        print(f"built {version} from {tag}")
                    except (subprocess.CalledProcessError, SystemExit) as error:
                        shutil.rmtree(dest, ignore_errors=True)
                        print(f"skipped {tag}: {error}", file=sys.stderr)
        build(BOOK, out / args.prefix / current)
        print(f"built {current} from the working tree")

    versions = assemble(out, args.prefix, current)
    print(
        f"book site: {len(versions)} version(s) {', '.join(versions)} "
        f"-> {out} (latest {current})"
    )
    return 0


if __name__ == "__main__":
    sys.exit(main())
