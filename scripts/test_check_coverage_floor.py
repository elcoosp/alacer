#!/usr/bin/env python3
"""Unit suite for `check_coverage_floor.py` (G13, M178).

Synthetic llvm-cov exports: per-crate aggregation, the longest-crate-name
rule, a below-floor refusal, a crate with no data, and the ratchet that
only turns up (a measurement below an existing floor is refused, a better
one raises it).

Run with `python3 -m unittest scripts.test_check_coverage_floor` from the
repo root, or `python3 scripts/test_check_coverage_floor.py` directly.
"""

from __future__ import annotations

import unittest

import check_coverage_floor as floors


def export(*files: tuple[str, int, int]) -> dict:
    return {
        "data": [
            {
                "files": [
                    {
                        "filename": name,
                        "summary": {"lines": {"count": total, "covered": covered}},
                    }
                    for name, covered, total in files
                ]
            }
        ]
    }


CRATES = ["alacer", "alacer-core", "alacer-widgets"]


class CoverageFloorTest(unittest.TestCase):
    def test_aggregates_per_crate_and_matches_the_longest_name(self) -> None:
        measured = floors.per_crate_lines(
            export(
                ("/repo/crates/alacer-core/src/lib.rs", 95, 100),
                ("/repo/crates/alacer-core/src/mask.rs", 91, 100),
                ("/repo/crates/alacer/src/lib.rs", 5, 10),
                ("/usr/lib/rustc/std.rs", 1, 10),  # outside the workspace
            ),
            CRATES,
        )
        self.assertEqual(measured["alacer-core"], (186, 200))
        self.assertEqual(measured["alacer"], (5, 10))
        self.assertEqual(measured["alacer-widgets"], (0, 0))

    def test_above_the_floors_passes(self) -> None:
        measured = {"alacer-core": (93, 100), "alacer": (80, 100)}
        self.assertEqual(floors.check(measured, {"alacer-core": 92, "alacer": 80}), [])

    def test_below_a_floor_fails(self) -> None:
        errors = floors.check({"alacer-core": (91, 100)}, {"alacer-core": 92})
        self.assertEqual(len(errors), 1)
        self.assertIn("91.00% lines < floor 92%", errors[0])

    def test_a_crate_without_data_fails(self) -> None:
        errors = floors.check({"alacer-core": (93, 100)}, {"alacer-core": 92, "alacer": 77})
        self.assertTrue(any("no coverage data" in error for error in errors))

    def test_the_ratchet_raises_a_floor(self) -> None:
        updated = floors.ratchet({"alacer-core": (96, 100)}, {"alacer-core": 92}, headroom=2)
        self.assertEqual(updated["alacer-core"], 94)

    def test_the_ratchet_refuses_to_lower_a_floor(self) -> None:
        with self.assertRaises(SystemExit) as caught:
            floors.ratchet({"alacer-core": (93, 100)}, {"alacer-core": 92}, headroom=2)
        self.assertIn("refusing to lower", str(caught.exception))

    def test_percent_of_nothing_is_zero(self) -> None:
        self.assertEqual(floors.percent(0, 0), 0.0)


if __name__ == "__main__":
    unittest.main()
