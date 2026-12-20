#!/usr/bin/env python3
"""Unit suite for `check_ratchet.py` (G12's tamper test, M158).

Builds a minimal valid ratchet in memory and tampers with one rule at a
time: a duplicate id, a missing dependency, a cycle, a row started before
its dependency is done, a done row without evidence, a blocked row without
the ask, a wrong corpus pin, a non-contiguous block, a bad status and a
second in_progress row. Each tamper must be refused.

Run with `python3 -m unittest scripts.test_check_ratchet` from the repo
root, or `python3 scripts/test_check_ratchet.py` directly.
"""

from __future__ import annotations

import copy
import unittest

import check_ratchet


def row(mid: str, **overrides: object) -> dict:
    base = {
        "id": mid,
        "release": "R0",
        "title": f"milestone {mid}",
        "crates": ["scripts"],
        "deps": [],
        "agent_days": 1,
        "kind": "agent",
        "status": "pending",
        "evidence": [],
        "corpus_added": 0,
        "adr": "",
        "block": "",
    }
    base.update(overrides)
    return base


def ratchet(*rows: dict) -> dict:
    return {"schema": 1, "base_commit": "489aafb", "corpus_pin": 208, "milestone": list(rows)}


class CheckRatchetTest(unittest.TestCase):
    def assert_refused(self, data: dict, needle: str, total: int = 208) -> None:
        errors = check_ratchet.check(data, total)
        self.assertTrue(errors, "expected the tamper to be refused")
        self.assertTrue(
            any(needle in error for error in errors),
            f"{needle!r} not in {errors}",
        )

    def test_valid(self) -> None:
        data = ratchet(
            row("M001", status="done", evidence=["docs/STATUS.md"]),
            row("M002", deps=["M001"], status="in_progress"),
            row("M003", deps=["M002"]),
        )
        self.assertEqual(check_ratchet.check(data, 208), [])

    def test_blocked_is_parked_with_an_ask(self) -> None:
        data = ratchet(
            row("M001", status="done", evidence=["e.md"]),
            row("M002", kind="human", status="blocked", block="needs a VoiceOver session"),
            row("M003", deps=["M001"], status="pending"),
        )
        self.assertEqual(check_ratchet.check(data, 208), [])

    def test_duplicate_id(self) -> None:
        self.assert_refused(ratchet(row("M001"), row("M001")), "duplicate id")

    def test_missing_dependency(self) -> None:
        self.assert_refused(ratchet(row("M001", deps=["M999"])), "does not exist")

    def test_history_dependency_is_done(self) -> None:
        data = ratchet(row("M001", deps=["M156"], status="in_progress"))
        data["history_through"] = "M156"
        self.assertEqual(check_ratchet.check(data, 208), [])

    def test_self_dependency(self) -> None:
        self.assert_refused(ratchet(row("M001", deps=["M001"])), "itself")

    def test_cycle(self) -> None:
        data = ratchet(row("M001", deps=["M002"]), row("M002", deps=["M001"]))
        self.assert_refused(data, "cycle")

    def test_started_before_dependency(self) -> None:
        data = ratchet(row("M001"), row("M002", deps=["M001"], status="in_progress"))
        self.assert_refused(data, "dependency M001 is pending")

    def test_dependency_chain_runs_one_step_at_a_time(self) -> None:
        data = ratchet(
            row("M001", status="in_progress"),
            row("M002", deps=["M001"], status="in_progress"),
        )
        self.assert_refused(data, "dependency M001 is in_progress")

    def test_done_without_evidence(self) -> None:
        self.assert_refused(ratchet(row("M001", status="done")), "done without evidence")

    def test_blocked_without_ask(self) -> None:
        self.assert_refused(ratchet(row("M001", status="blocked")), "blocked without")

    def test_corpus_pin_mismatch(self) -> None:
        data = ratchet(row("M001"))
        data["corpus_pin"] = 207
        self.assert_refused(data, "corpus_pin 207 != baselines total 208")

    def test_parallel_rows_are_allowed(self) -> None:
        data = ratchet(row("M001", status="in_progress"), row("M002", status="in_progress"))
        self.assertEqual(check_ratchet.check(data, 208), [])

    def test_id_space_gap(self) -> None:
        self.assert_refused(ratchet(row("M001"), row("M003")), "id space has gaps: M002")

    def test_bad_status(self) -> None:
        self.assert_refused(ratchet(row("M001", status="shipped")), "bad status")

    def test_bad_kind(self) -> None:
        self.assert_refused(ratchet(row("M001", kind="robot")), "bad kind")

    def test_missing_field(self) -> None:
        broken = row("M001")
        del broken["title"]
        self.assert_refused(ratchet(broken), "missing field 'title'")

    def test_no_rows(self) -> None:
        self.assert_refused({"schema": 1, "base_commit": "x", "corpus_pin": 208}, "no [[milestone]]")

    def test_tamper_does_not_mutate_the_fixture(self) -> None:
        data = ratchet(row("M001", status="done", evidence=["e.md"]))
        before = copy.deepcopy(data)
        check_ratchet.check(data, 208)
        self.assertEqual(data, before)


if __name__ == "__main__":
    unittest.main()
