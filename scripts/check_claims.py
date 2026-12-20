#!/usr/bin/env python3
"""Validates the claims register (`docs/production/CLAIMS.md`, M157).

The register is the honesty ledger for the README: every product claim the
project makes is one row that names where it is written, whether it is
proven, and what proves it. This script checks the ledger's schema, that
each claim quote still appears in its source (so the ledger cannot drift
from the prose it audits), that every evidence path exists, that an
unproven claim is labelled with a reason instead of a path, and that every
README section is covered by at least one row.

Ledger columns::

    | ID | Claim | Source | Status | Evidence |

- ``ID``: ``C###``, unique.
- ``Claim``: the exact substring of ``Source`` being claimed.
- ``Source``: ``path`` or ``path#L<line>`` (repo-relative).
- ``Status``: ``verified`` | ``unmeasured`` | ``unverified``.
- ``Evidence``: for ``verified``, one or more existing repo paths,
  optionally followed by ``; a note``. For ``unmeasured``/``unverified``,
  ``UNMEASURED: reason`` / ``UNVERIFIED: reason`` (the reason is required:
  an unproven claim must say why).

Coverage columns::

    | Source | Section | Claims |

Every ``##`` heading of a covered source must appear, with at least one
existing claim id (ranges like ``C001–C005`` allowed).

Run from the repo root: ``python3 scripts/check_claims.py``.
"""

from __future__ import annotations

import argparse
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
DEFAULT_CLAIMS = ROOT / "docs" / "production" / "CLAIMS.md"

STATUSES = {"verified", "unmeasured", "unverified"}
ID = re.compile(r"^C\d{3}$")
RANGE = re.compile(r"^(C\d{3})[–-](C\d{3})$")
LINE = re.compile(r"^(.*)#L(\d+)$")
SEPARATOR = re.compile(r"^:?-{3,}:?$")
LABELS = {"unmeasured": "UNMEASURED", "unverified": "UNVERIFIED"}


def tables(text: str) -> list[list[list[str]]]:
    """Every markdown pipe table in ``text``, as rows of stripped cells."""
    found: list[list[list[str]]] = []
    lines = text.splitlines()
    i = 0
    while i < len(lines):
        if not lines[i].strip().startswith("|"):
            i += 1
            continue
        block: list[str] = []
        while i < len(lines) and lines[i].strip().startswith("|"):
            block.append(lines[i])
            i += 1
        rows = []
        for line in block:
            cells = [
                cell.strip().replace("\\|", "|")
                for cell in re.split(r"(?<!\\)\|", line.strip().strip("|"))
            ]
            if cells and all(SEPARATOR.match(cell) for cell in cells if cell):
                continue
            rows.append(cells)
        found.append(rows)
    return found


def expand_ids(spec: str) -> list[str]:
    ids: list[str] = []
    for part in spec.split(","):
        part = part.strip()
        if not part:
            continue
        match = RANGE.match(part)
        if match:
            lo, hi = int(match.group(1)[1:]), int(match.group(2)[1:])
            ids.extend(f"C{n:03d}" for n in range(lo, hi + 1))
        elif ID.match(part):
            ids.append(part)
        else:
            raise ValueError(f"unparseable claim id {part!r}")
    return ids


def source_text(root: Path, source: str) -> tuple[Path, str | None]:
    match = LINE.match(source)
    if match:
        path, line = root / match.group(1), int(match.group(2))
        if not path.is_file():
            raise ValueError(f"source {match.group(1)!r} does not exist")
        lines = path.read_text().splitlines()
        if not 1 <= line <= len(lines):
            raise ValueError(f"{source}: line {line} out of range")
        return path, lines[line - 1]
    path = root / source
    if not path.is_file():
        raise ValueError(f"source {source!r} does not exist")
    return path, None


def check(claims_file: Path, root: Path) -> list[str]:
    errors: list[str] = []
    text = claims_file.read_text()
    ids: dict[str, int] = {}
    covered: dict[str, set[str]] = {}

    for rows in tables(text):
        if not rows:
            continue
        header = [cell.lower() for cell in rows[0]]
        if header[:5] == ["id", "claim", "source", "status", "evidence"]:
            for row in rows[1:]:
                if len(row) < 5:
                    errors.append(f"malformed ledger row: {row}")
                    continue
                cid, claim, source, status, evidence = row[:5]
                if not ID.match(cid):
                    errors.append(f"{cid}: bad id")
                    continue
                if cid in ids:
                    errors.append(f"{cid}: duplicate id")
                ids[cid] = 0
                if not claim:
                    errors.append(f"{cid}: empty claim")
                    continue
                try:
                    _, line = source_text(root, source)
                except ValueError as exc:
                    errors.append(f"{cid}: {exc}")
                    continue
                path = (root / LINE.match(source).group(1)) if LINE.match(source) else root / source
                if line is not None:
                    ok = claim in line
                else:
                    ok = claim in path.read_text(errors="ignore")
                if not ok:
                    errors.append(f"{cid}: quote not found in {source}: {claim[:60]!r}")
                if status not in STATUSES:
                    errors.append(f"{cid}: bad status {status!r}")
                    continue
                label = LABELS.get(status)
                if label:
                    if not evidence.startswith(label + ":"):
                        errors.append(f"{cid}: {status} claim needs {label}: reason, got {evidence!r}")
                    elif len(evidence[len(label) + 1 :].strip()) < 3:
                        errors.append(f"{cid}: {label} needs a reason")
                else:
                    paths = evidence.split(";", 1)[0].split()
                    if not paths:
                        errors.append(f"{cid}: verified claim needs an evidence path")
                    for item in paths:
                        if not (root / item).exists():
                            errors.append(f"{cid}: evidence path {item!r} does not exist")
        elif header[:3] == ["source", "section", "claims"]:
            for row in rows[1:]:
                if len(row) < 3:
                    errors.append(f"malformed coverage row: {row}")
                    continue
                source, section, claim_spec = row[:3]
                path = root / source
                if not path.is_file():
                    errors.append(f"coverage: source {source!r} does not exist")
                    continue
                headings = [
                    line[3:].strip()
                    for line in path.read_text().splitlines()
                    if line.startswith("## ")
                ]
                if section not in headings:
                    errors.append(f"coverage: {source} has no section {section!r}")
                try:
                    wanted = expand_ids(claim_spec)
                except ValueError as exc:
                    errors.append(f"coverage row {section}: {exc}")
                    continue
                if not wanted:
                    errors.append(f"coverage: {section} lists no claims")
                covered.setdefault(source, set()).update(wanted)

    if not ids:
        errors.append("no ledger rows found")
    for source, wanted in covered.items():
        headings = [
            line[3:].strip()
            for line in (root / source).read_text().splitlines()
            if line.startswith("## ")
        ]
        missing = [cid for cid in sorted(wanted) if cid not in ids]
        for cid in missing:
            errors.append(f"coverage references unknown claim {cid}")
        rows_seen = set()
        for rows in tables(text):
            if rows and [c.lower() for c in rows[0]][:3] == ["source", "section", "claims"]:
                rows_seen.update(row[1] for row in rows[1:] if len(row) >= 3 and row[0] == source)
        for heading in headings:
            if heading not in rows_seen:
                errors.append(f"coverage: README section {heading!r} has no row")

    print(f"{claims_file}: {len(ids)} claims checked")
    return errors


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--claims", type=Path, default=DEFAULT_CLAIMS)
    parser.add_argument("--root", type=Path, default=ROOT)
    args = parser.parse_args()
    try:
        errors = check(args.claims, args.root)
    except FileNotFoundError as exc:
        print(f"error: {exc}", file=sys.stderr)
        return 1
    if errors:
        for error in errors:
            print(f"error: {error}", file=sys.stderr)
        return 1
    print("claims register green")
    return 0


if __name__ == "__main__":
    sys.exit(main())
