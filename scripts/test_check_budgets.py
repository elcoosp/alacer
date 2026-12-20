#!/usr/bin/env python3
"""Unit suite for `check_budgets.py` (G23's tamper test, M165).

Builds a minimal valid ledger in memory and tampers with one rule at a
time: a duplicate id, a missing §13.5 id, a measured row without a command
or value, an unmeasured row without a reason (or carrying a value), a wrong
unit or enforcement class, an over-target hard budget on the declared rig
(and the same row advisory on a foreign host), a non-integral line count, an
insane value, and a bad schema. Each tamper must be refused (or, for the
anchor and foreign-host cases, reported but not failed).

Run with `python3 -m unittest scripts.test_check_budgets` from the repo
root, or `python3 scripts/test_check_budgets.py` directly.
"""

from __future__ import annotations

import copy
import json
import sys
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))

import check_budgets  # noqa: E402  (local import by design)

HOST = "7318e385163e60b2"
RIG = "ee37c3efc5995352"
LEDGER = Path(__file__).resolve().parent.parent / "benchmarks" / "budgets.json"


def row(budget_id: str, **overrides: object) -> dict:
    unit, enforcement = check_budgets.REQUIRED[budget_id]
    base = {
        "id": budget_id,
        "target": 1,
        "unit": unit,
        "value": 5 if unit == "lines" else 0.5,
        "host": HOST,
        "command": f"measure {budget_id}",
        "status": "measured",
        "enforcement": enforcement,
        "cite": "architecture §13.5",
        "reason": None,
        "detail": None,
    }
    base.update(overrides)
    return base


def ledger(*rows: dict) -> dict:
    return {
        "schema": 1,
        "description": "test ledger",
        "generated_at": "2026-12-20T00:00:00Z",
        "host": {
            "os": "Darwin 25.6.0",
            "arch": "arm64",
            "cpu_model": "arm",
            "cpu_count": "10",
            "fingerprint": HOST,
        },
        "budgets": list(rows),
    }


def valid(*overrides: dict) -> dict:
    """A valid ledger with every canonical id, altered per override."""
    by_id = {entry["id"]: entry for entry in overrides}
    return ledger(
        *[
            copy.deepcopy(by_id.get(budget_id, row(budget_id)))
            for budget_id in check_budgets.REQUIRED
        ]
    )


class CheckBudgetsTest(unittest.TestCase):
    def assert_refused(
        self,
        data: dict,
        needle: str,
        *,
        strict_host: bool = False,
        rig_fingerprint: str | None = None,
    ) -> None:
        errors = check_budgets.check(
            data, strict_host=strict_host, rig_fingerprint=rig_fingerprint
        )
        self.assertTrue(errors, "expected the tamper to be refused")
        self.assertTrue(
            any(needle in error for error in errors),
            f"{needle!r} not in {errors}",
        )

    def test_valid(self) -> None:
        self.assertEqual(check_budgets.check(valid()), [])

    def test_the_committed_ledger_is_valid(self) -> None:
        data = json.loads(LEDGER.read_text(encoding="utf-8"))
        self.assertEqual(check_budgets.check(data, rig_fingerprint=RIG), [])

    def test_duplicate_id_refused(self) -> None:
        data = valid()
        data["budgets"].append(copy.deepcopy(data["budgets"][0]))
        self.assert_refused(data, "appears 2 times")

    def test_missing_id_refused(self) -> None:
        data = valid()
        data["budgets"].pop()
        self.assert_refused(data, "missing §13.5 budget")

    def test_measured_row_without_command_refused(self) -> None:
        self.assert_refused(
            valid(row("cold_build_counter", command=None)), "must carry the command"
        )

    def test_measured_row_without_value_refused(self) -> None:
        self.assert_refused(valid(row("cold_build_counter", value=None)), "positive finite value")

    def test_unmeasured_row_without_reason_refused(self) -> None:
        self.assert_refused(
            valid(
                row(
                    "w4_input_to_paint_p99",
                    status="unmeasured",
                    value=None,
                    command=None,
                    reason="  ",
                )
            ),
            "must carry a reason",
        )

    def test_unmeasured_row_with_value_refused(self) -> None:
        self.assert_refused(
            valid(
                row(
                    "w4_input_to_paint_p99",
                    status="unmeasured",
                    reason="not driven",
                )
            ),
            "value null",
        )

    def test_measured_row_with_reason_refused(self) -> None:
        self.assert_refused(
            valid(row("cold_build_counter", reason="why?")), "must not carry a reason"
        )

    def test_over_target_hard_budget_fails_on_the_declared_rig(self) -> None:
        data = valid(row("cold_build_counter", target=60, value=113))
        self.assert_refused(data, "exceeds", rig_fingerprint=HOST)
        self.assert_refused(data, "exceeds", strict_host=True)

    def test_over_target_hard_budget_is_advisory_on_a_foreign_host(self) -> None:
        data = valid(row("cold_build_counter", target=60, value=113))
        self.assertEqual(check_budgets.check(data, rig_fingerprint=RIG), [])
        errors, advisories = check_budgets.evaluate(data, rig_fingerprint=RIG)
        self.assertEqual(errors, [])
        self.assertTrue(any("advisory" in note for note in advisories))

    def test_anchor_over_target_never_fails(self) -> None:
        data = valid(row("example_gallery_counter_loc", target=30, value=43))
        self.assertEqual(
            check_budgets.check(data, strict_host=True, rig_fingerprint=HOST), []
        )

    def test_wrong_unit_refused(self) -> None:
        self.assert_refused(valid(row("idle_rss", unit="s")), "unit must be 'MB'")

    def test_wrong_enforcement_refused(self) -> None:
        self.assert_refused(
            valid(row("cold_build_counter", enforcement="anchor")), "enforcement must be 'hard'"
        )

    def test_bad_host_fingerprint_refused(self) -> None:
        self.assert_refused(valid(row("cold_build_counter", host="nope")), "16-hex")

    def test_bad_status_refused(self) -> None:
        self.assert_refused(valid(row("cold_build_counter", status="maybe")), "status")

    def test_bad_schema_refused(self) -> None:
        data = valid()
        data["schema"] = 2
        self.assert_refused(data, "schema must be 1")

    def test_non_integral_line_count_refused(self) -> None:
        self.assert_refused(
            valid(row("example_gallery_todo_loc", value=12.5)), "must be integral"
        )

    def test_insane_value_refused(self) -> None:
        self.assert_refused(valid(row("cold_build_counter", value=1e9)), "not sane")

    def test_negative_target_refused(self) -> None:
        self.assert_refused(valid(row("cold_build_counter", target=-1)), "positive number")

    def test_unknown_id_is_advisory_not_a_failure(self) -> None:
        data = valid()
        data["budgets"].append(
            {
                "id": "future_budget",
                "target": None,
                "unit": "ms",
                "value": None,
                "host": HOST,
                "command": None,
                "status": "unmeasured",
                "enforcement": "anchor",
                "cite": "M999",
                "reason": "not yet declared",
                "detail": None,
            }
        )
        self.assertEqual(check_budgets.check(data), [])


if __name__ == "__main__":
    unittest.main()
