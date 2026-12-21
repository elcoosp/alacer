#!/usr/bin/env python3
"""Checks the Alacer §13.5 budget ledger (G23, M165).

`benchmarks/budgets.json` carries one row per budget architecture §13.5
publishes (cold build, incremental rebuild, stripped binary size, idle RSS,
the example gallery anchors) plus startup-to-first-frame and W4, which G23
names beside them. This checker:

- validates the ledger's schema (one host, one row shape, one row per id);
- requires every budget id exactly once, with its canonical unit and
  enforcement class;
- requires a measured row to carry its value, host fingerprint and the
  command that produced it, and an unmeasured row to carry its reason;
- reports every measured **hard** budget that exceeds its target as OVER,
  and fails on one only when `--strict` is set and the row was measured on
  the host whose targets bind.

**Host scope.** The §13.5 targets are the declared benchmark rig's
(`benchmarks/rig.json`), selected by `--host <fingerprint>` when given.
Absolute seconds, megabytes and milliseconds from another host are that
host's evidence, never the rig's numbers, so an over-target row measured
elsewhere stays an advisory OVER, not a failure: exactly the `same-host`
rule `check_perf_contracts.py` applies to regression gates. `--strict`
turns the OVER into a failure only for rows measured on the selected host;
without it every over-target row is advisory. `--strict-host` is kept as an
alias of `--strict`. `anchor` rows are §13.5's approximate numbers
(`~ 30 LOC`) and are always advisory; the startup row M256 budgeted is
`hard` but host-local (its target is the measuring host's, not the rig's).

Exit codes: 0 = ledger valid and no binding budget exceeded, 1 = any
failure, 2 = missing or invalid data.
"""

from __future__ import annotations

import argparse
import json
import math
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
BUDGETS = ROOT / "benchmarks" / "budgets.json"
RIG = ROOT / "benchmarks" / "rig.json"

# The canonical §13.5 (+ G23) budget set: id -> (unit, enforcement).
# `hard` rows are budgets with a declared number; `anchor` rows are
# §13.5's approximate or not-yet-declared numbers.
REQUIRED: dict[str, tuple[str, str]] = {
    "cold_build_counter": ("s", "hard"),
    "incremental_rebuild": ("s", "hard"),
    "stripped_binary_size": ("MB", "hard"),
    "idle_rss": ("MB", "hard"),
    "startup_to_first_frame": ("ms", "hard"),
    "example_gallery_counter_loc": ("lines", "anchor"),
    "example_gallery_todo_loc": ("lines", "anchor"),
    "w4_input_to_paint_p99": ("ms", "hard"),
}
STATUSES = ("measured", "unmeasured")
FINGERPRINT = re.compile(r"^[0-9a-f]{16}$")
# A sane value per unit: positive, finite, below an absurdity ceiling.
UNIT_CEILING = {"s": 86_400.0, "ms": 86_400_000.0, "MB": 1_000_000.0, "lines": 1_000_000.0}


def load_json(path: Path) -> dict:
    try:
        return json.loads(path.read_text(encoding="utf-8"))
    except FileNotFoundError:
        print(f"missing required file: {path}", file=sys.stderr)
        raise SystemExit(2) from None
    except json.JSONDecodeError as error:
        print(f"invalid JSON in {path}: {error}", file=sys.stderr)
        raise SystemExit(2) from None


def is_number(value: object) -> bool:
    return isinstance(value, (int, float)) and not isinstance(value, bool)


def _row_errors(index: int, row: object, host: str) -> list[str]:
    """One row's schema errors, before the per-id contract."""
    where = f"budget #{index}"
    if not isinstance(row, dict):
        return [f"{where}: not an object"]
    errors: list[str] = []
    for field in ("id", "target", "unit", "value", "host", "command", "status", "enforcement", "cite"):
        if field not in row:
            errors.append(f"{where}: missing field {field!r}")
    if errors:
        return errors
    row_id = row["id"]
    where = f"budget {row_id!r}"
    if not isinstance(row_id, str) or not row_id:
        return [f"{where}: id must be a non-empty string"]
    if row["status"] not in STATUSES:
        errors.append(f"{where}: status {row['status']!r} not in {STATUSES}")
    if row["unit"] not in UNIT_CEILING:
        errors.append(f"{where}: unit {row['unit']!r} not in {sorted(UNIT_CEILING)}")
    if not isinstance(row["host"], str) or not FINGERPRINT.match(row["host"]):
        errors.append(f"{where}: host must be a 16-hex fingerprint, got {row['host']!r}")
    elif row["host"] != host:
        errors.append(
            f"{where}: host {row['host']} is not the ledger host {host}"
        )
    if not isinstance(row["cite"], str) or not row["cite"]:
        errors.append(f"{where}: cite must name the architecture section")
    target = row["target"]
    if target is not None and (not is_number(target) or not target > 0):
        errors.append(f"{where}: target must be null or a positive number, got {target!r}")
    value = row["value"]
    if row["status"] == "measured":
        if not is_number(value) or not math.isfinite(value) or not value > 0:
            errors.append(f"{where}: measured rows need a positive finite value, got {value!r}")
        elif row["unit"] in UNIT_CEILING and value >= UNIT_CEILING[row["unit"]]:
            errors.append(f"{where}: value {value} is not sane in {row['unit']}")
        if row["unit"] == "lines" and is_number(value) and int(value) != value:
            errors.append(f"{where}: a line count must be integral, got {value}")
        if not isinstance(row["command"], str) or not row["command"]:
            errors.append(f"{where}: measured rows must carry the command that produced the value")
        if row.get("reason") not in (None, ""):
            errors.append(f"{where}: measured rows must not carry a reason")
    elif row["status"] == "unmeasured":
        if value is not None:
            errors.append(f"{where}: unmeasured rows must have value null, got {value!r}")
        if not isinstance(row.get("reason"), str) or not row["reason"].strip():
            errors.append(f"{where}: unmeasured rows must carry a reason")
    return errors


def evaluate(
    data: dict, *, strict: bool = False, host: str | None = None
) -> tuple[list[str], list[str]]:
    """(errors, advisories) for a ledger. Pure: the CLI supplies the host.

    ``host`` is the fingerprint whose §13.5 targets bind (the declared rig
    unless ``--host`` selects another). An over-target hard row is an error
    only when ``strict`` is set *and* the row was measured on that host;
    otherwise it is an advisory OVER. ``anchor`` rows never fail.
    """
    errors: list[str] = []
    advisories: list[str] = []
    if data.get("schema") != 1:
        errors.append(f"schema must be 1, got {data.get('schema')!r}")
    if not isinstance(data.get("description"), str) or not data["description"]:
        errors.append("a non-empty description is required")
    generated_at = data.get("generated_at")
    if not isinstance(generated_at, str) or "T" not in generated_at or not generated_at.endswith("Z"):
        errors.append(f"generated_at must be a UTC RFC3339 stamp, got {generated_at!r}")
    host_info = data.get("host")
    if not isinstance(host_info, dict):
        return errors + ["host must be an object"], advisories
    for field in ("os", "arch", "cpu_model", "cpu_count", "fingerprint"):
        if not isinstance(host_info.get(field), str) or not host_info[field]:
            errors.append(f"host.{field} must be a non-empty string")
    fingerprint = host_info.get("fingerprint", "")
    if not isinstance(fingerprint, str) or not FINGERPRINT.match(fingerprint):
        errors.append(f"host.fingerprint must be 16 lowercase hex, got {fingerprint!r}")
    rows = data.get("budgets")
    if not isinstance(rows, list) or not rows:
        return errors + ["budgets must be a non-empty list"], advisories

    seen: dict[str, int] = {}
    for index, row in enumerate(rows):
        errors.extend(_row_errors(index, row, fingerprint))
        if not isinstance(row, dict) or not isinstance(row.get("id"), str):
            continue
        row_id = row["id"]
        seen[row_id] = seen.get(row_id, 0) + 1
        contract = REQUIRED.get(row_id)
        if contract is None:
            advisories.append(f"budget {row_id!r}: not in the §13.5 canonical set (kept, not required)")
            continue
        unit, enforcement = contract
        if row.get("unit") != unit:
            errors.append(f"budget {row_id!r}: unit must be {unit!r}, got {row.get('unit')!r}")
        if row.get("enforcement") != enforcement:
            errors.append(
                f"budget {row_id!r}: enforcement must be {enforcement!r}, got {row.get('enforcement')!r}"
            )
        if row.get("status") != "measured" or row.get("target") is None:
            continue
        value, target = row["value"], row["target"]
        if not (is_number(value) and is_number(target)) or value <= target:
            continue
        over = (
            f"budget {row_id!r}: {value:g} {unit} exceeds the target {target:g} {unit} "
            f"(host scope: measured on {row['host']}; the target is"
            + (f" {host}" if host else " undeclared")
            + ")"
        )
        binding = strict and host is not None and row["host"] == host
        if enforcement == "hard" and binding:
            errors.append(over)
        else:
            why = (
                "anchor row, never binding"
                if enforcement == "anchor"
                else (
                    "foreign host"
                    if host is not None and row["host"] != host
                    else "advisory; pass --strict to bind"
                )
            )
            advisories.append(f"{over} [advisory: {why}]")

    for row_id in REQUIRED:
        count = seen.get(row_id, 0)
        if count == 0:
            errors.append(f"missing §13.5 budget {row_id!r}")
        elif count > 1:
            errors.append(f"§13.5 budget {row_id!r} appears {count} times, exactly once required")
    return errors, advisories


def check(
    data: dict, *, strict: bool = False, host: str | None = None
) -> list[str]:
    """The ledger's failures alone (the unit suite's door)."""
    return evaluate(data, strict=strict, host=host)[0]


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--budgets", type=Path, default=BUDGETS, help="the ledger JSON")
    parser.add_argument(
        "--strict",
        "--strict-host",
        dest="strict",
        action="store_true",
        help=(
            "fail an over-target hard budget measured on the selected host "
            "(--strict-host is kept as an alias)"
        ),
    )
    parser.add_argument(
        "--host",
        default=None,
        metavar="FINGERPRINT",
        help=(
            "the 16-hex host whose §13.5 targets bind "
            "(default: the declared rig in benchmarks/rig.json)"
        ),
    )
    args = parser.parse_args()

    data = load_json(args.budgets)
    host = args.host
    if host is None and RIG.is_file():
        try:
            host = json.loads(RIG.read_text(encoding="utf-8"))["host"]["fingerprint"]
        except (json.JSONDecodeError, KeyError, TypeError):
            host = None
    if host is not None and not FINGERPRINT.match(host):
        parser.error(f"--host must be a 16-hex fingerprint, got {host!r}")

    errors, advisories = evaluate(data, strict=args.strict, host=host)

    ledger_host = data.get("host", {}) if isinstance(data.get("host"), dict) else {}
    print(
        f"host: {ledger_host.get('fingerprint')} ({ledger_host.get('os')} {ledger_host.get('arch')}, "
        f"{ledger_host.get('cpu_model')} x{ledger_host.get('cpu_count')})"
    )
    print(
        f"target host: {host or 'unknown'} -> "
        f"{'same host' if host == ledger_host.get('fingerprint') else 'FOREIGN host (targets advisory)'}"
        f"; mode: {'strict' if args.strict else 'advisory'}"
    )
    print()
    for row in data.get("budgets", []):
        if not isinstance(row, dict):
            continue
        target = "none" if row.get("target") is None else f"{row['target']:g} {row.get('unit')}"
        value = "none" if row.get("value") is None else f"{row['value']:g} {row.get('unit')}"
        status = row.get("status")
        verdict = status
        if status == "measured" and row.get("target") is not None:
            verdict = "PASS" if row["value"] <= row["target"] else "OVER"
        print(f"  {row.get('id', '?'):<32} {value:>14}  target {target:>10}   {verdict}")

    for advisory in advisories:
        print(f"\n  note: {advisory}")

    if errors:
        print(f"\n{len(errors)} budget failure(s):", file=sys.stderr)
        for error in errors:
            print(f"  - {error}", file=sys.stderr)
        return 1
    print("\nbudgets OK: every §13.5 row present, measured with evidence or labelled")
    return 0


if __name__ == "__main__":
    sys.exit(main())
