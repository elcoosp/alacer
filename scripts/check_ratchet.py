#!/usr/bin/env python3
"""Validates the production roadmap ratchet (G12, M158).

`docs/roadmap-production.toml` is the single source of session state for
`docs/roadmap-production.md`. This script enforces the contract §4 of the
roadmap declares:

- the schema version, the base commit and the corpus pin are present;
- milestone ids are unique and follow ``M###``;
- every dependency exists, is not self, and the dependency graph is acyclic
  (a dependency below ``history_through`` is pre-roadmap history and
  counts as done);
- a row that is ``in_progress`` or ``done`` has all its dependencies ``done``;
- every ``done`` row carries non-empty evidence;
- every ``blocked`` row carries the exact human/hardware ask;
- the status block is contiguous: ``done*`` then at most one
  ``in_progress`` then ``pending*`` (``blocked`` rows are parked with an
  ask and skipped by the ordering rule);
- ``corpus_pin`` equals the benchmark corpus total in
  ``benchmarks/baselines/baselines.json``.

Run from the repo root: ``python3 scripts/check_ratchet.py``.
"""

from __future__ import annotations

import argparse
import re
import sys
import tomllib
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
DEFAULT_RATCHET = ROOT / "docs" / "roadmap-production.toml"
DEFAULT_BASELINES = ROOT / "benchmarks" / "baselines" / "baselines.json"

ID = re.compile(r"^M\d{3}$")
KINDS = {"agent", "human", "hardware", "mixed"}
STATUSES = {"pending", "in_progress", "done", "blocked"}
FIELDS: dict[str, type] = {
    "id": str,
    "release": str,
    "title": str,
    "crates": list,
    "deps": list,
    "agent_days": int,
    "kind": str,
    "status": str,
    "evidence": list,
    "corpus_added": int,
    "adr": str,
    "block": str,
}


def load(path: Path) -> dict:
    with path.open("rb") as handle:
        return tomllib.load(handle)


def corpus_total(baselines: Path) -> int:
    import json

    data = json.loads(baselines.read_text())
    if "bench_count" in data:
        return int(data["bench_count"])
    return len(data.get("benches", {}))


def check(data: dict, baseline_total: int) -> list[str]:
    errors: list[str] = []
    schema = data.get("schema")
    if schema != 1:
        errors.append(f"schema must be 1, got {schema!r}")
    base = data.get("base_commit")
    if not isinstance(base, str) or not base:
        errors.append("base_commit is missing")
    history = data.get("history_through", "")
    if not isinstance(history, str) or (history and not ID.match(history)):
        errors.append(f"history_through must be '' or M###, got {history!r}")
        history = ""
    pin = data.get("corpus_pin")
    if not isinstance(pin, int):
        errors.append(f"corpus_pin must be an integer, got {pin!r}")
    elif pin != baseline_total:
        errors.append(f"corpus_pin {pin} != baselines total {baseline_total}")

    rows = data.get("milestone")
    if not isinstance(rows, list) or not rows:
        errors.append("no [[milestone]] rows")
        return errors

    by_id: dict[str, dict] = {}
    for index, row in enumerate(rows):
        where = f"row {index}"
        if not isinstance(row, dict):
            errors.append(f"{where}: not a table")
            continue
        mid = row.get("id")
        if not isinstance(mid, str) or not ID.match(mid):
            errors.append(f"{where}: bad id {mid!r}")
            continue
        where = mid
        if mid in by_id:
            errors.append(f"{where}: duplicate id")
        by_id[mid] = row
        for field, kind in FIELDS.items():
            if field not in row:
                errors.append(f"{where}: missing field {field!r}")
                continue
            value = row[field]
            if not isinstance(value, kind) or isinstance(value, bool) and kind is int:
                errors.append(f"{where}: {field} must be {kind.__name__}")
            elif kind is list and not all(isinstance(item, str) for item in value):
                errors.append(f"{where}: {field} must be a list of strings")
        if row.get("status") not in STATUSES:
            errors.append(f"{where}: bad status {row.get('status')!r}")
        if row.get("kind") not in KINDS:
            errors.append(f"{where}: bad kind {row.get('kind')!r}")
        if isinstance(row.get("agent_days"), int) and row["agent_days"] < 0:
            errors.append(f"{where}: negative agent_days")
        if isinstance(row.get("corpus_added"), int) and row["corpus_added"] < 0:
            errors.append(f"{where}: negative corpus_added")

    # Dependencies: exist, not self, acyclic.
    graph: dict[str, list[str]] = {}
    for mid, row in by_id.items():
        deps = row.get("deps")
        if not isinstance(deps, list):
            continue
        clean: list[str] = []
        for dep in deps:
            if dep == mid:
                errors.append(f"{mid}: depends on itself")
            elif dep in by_id:
                clean.append(dep)
            elif not (history and dep <= history):
                errors.append(f"{mid}: dependency {dep} does not exist")
        graph[mid] = clean
        if row.get("status") in {"in_progress", "done"}:
            for dep in clean:
                if by_id[dep].get("status") != "done":
                    errors.append(
                        f"{mid}: is {row['status']} but dependency {dep} is "
                        f"{by_id[dep].get('status')}"
                    )

    state: dict[str, int] = {}

    def visit(node: str) -> bool:
        state[node] = 1
        for nxt in graph.get(node, []):
            if state.get(nxt) == 1:
                return False
            if state.get(nxt, 0) == 0 and not visit(nxt):
                return False
        state[node] = 2
        return True

    for mid in graph:
        if state.get(mid, 0) == 0 and not visit(mid):
            errors.append(f"{mid}: dependency cycle")
            break

    for mid, row in by_id.items():
        status = row.get("status")
        if status == "done" and not row.get("evidence"):
            errors.append(f"{mid}: done without evidence")
        if status == "blocked" and not str(row.get("block", "")).strip():
            errors.append(f"{mid}: blocked without the exact ask in `block`")

    # Contiguous block: ignoring parked (blocked) rows, done* then at most
    # one in_progress, then pending*.
    phase = 0  # 0 = done prefix, 1 = in progress, 2 = pending
    seen_progress = False
    for row in rows:
        status = row.get("status")
        if status == "blocked":
            continue
        if status == "done":
            if phase > 0:
                errors.append(f"{row.get('id')}: done row after a non-done row (non-contiguous block)")
        elif status == "in_progress":
            if phase > 1:
                errors.append(f"{row.get('id')}: in_progress after pending (non-contiguous block)")
            if seen_progress:
                errors.append(f"{row.get('id')}: more than one in_progress row")
            seen_progress = True
            phase = 1
        elif status == "pending":
            phase = 2
    return errors


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--ratchet", type=Path, default=DEFAULT_RATCHET)
    parser.add_argument("--baselines", type=Path, default=DEFAULT_BASELINES)
    args = parser.parse_args()
    try:
        data = load(args.ratchet)
        total = corpus_total(args.baselines)
    except (OSError, tomllib.TOMLDecodeError) as exc:
        print(f"error: {exc}", file=sys.stderr)
        return 1
    errors = check(data, total)
    if errors:
        for error in errors:
            print(f"error: {error}", file=sys.stderr)
        return 1
    rows = data.get("milestone", [])
    done = sum(1 for row in rows if row.get("status") == "done")
    print(f"ratchet green: {len(rows)} milestones, {done} done, corpus pin {total}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
