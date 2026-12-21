#!/usr/bin/env python3
"""Unit suite for `check_doctest_coverage.py` (M191).

Synthetic sources: an example-bearing public item counts, a private item's
example never carries to the next public one, only ```rust fences count,
and the ratchet raises a floor but refuses to lower one.

Run with `python3 -m unittest scripts.test_check_doctest_coverage` from the
repo root, or `python3 scripts/test_check_doctest_coverage.py` directly.
"""

from __future__ import annotations

import sys
import unittest
from pathlib import Path

# The checker lives beside this test; make the sibling import work under
# both `python3 -m unittest scripts.…` and a direct run.
sys.path.insert(0, str(Path(__file__).resolve().parent))

import check_doctest_coverage as coverage  # noqa: E402


SOURCE = '''\
/// A documented item.
///
/// ```rust
/// let x = 1;
/// ```
pub struct Counted;

/// A bare fence is not a Rust doctest.
///
/// ```
/// text
/// ```
pub fn uncounted() {}

/// A private item's example.
///
/// ```rust
/// let hidden = true;
/// ```
fn private() {}

/// The next public item inherits nothing.
pub enum Next {}

#[derive(Debug)]
pub trait AlsoCounted {}
'''


class ScanTest(unittest.TestCase):
    def test_counts_only_public_items_with_a_rust_example(self) -> None:
        covered, total = coverage.scan_source(SOURCE)
        # Counted (example), uncounted (bare fence), Next (none),
        # AlsoCounted (none) are the four public items; one is covered.
        self.assertEqual((covered, total), (1, 4))

    def test_a_private_items_example_does_not_carry_forward(self) -> None:
        source = '''\
/// ```rust
/// let private = true;
/// ```
fn private() {}

pub fn public() {}
'''
        self.assertEqual(coverage.scan_source(source), (0, 1))

    def test_attributes_between_docs_and_item_keep_the_example(self) -> None:
        source = '''\
/// ```rust
/// let attributed = true;
/// ```
#[derive(Debug)]
#[must_use]
pub struct Attributed;
'''
        self.assertEqual(coverage.scan_source(source), (1, 1))


class RatchetTest(unittest.TestCase):
    def test_above_the_floors_passes(self) -> None:
        measured = {"alacer-core": (7, 621), "alacer": (0, 7)}
        crates = {
            "alacer-core": {"floor": 7},
            "alacer": {"floor": 0},
        }
        self.assertEqual(coverage.check(measured, crates), [])

    def test_below_a_floor_fails(self) -> None:
        errors = coverage.check({"alacer-core": (6, 621)}, {"alacer-core": {"floor": 7}})
        self.assertEqual(len(errors), 1)
        self.assertIn("6 public items with a ```rust doctest < floor 7", errors[0])

    def test_a_crate_without_a_measurement_fails(self) -> None:
        errors = coverage.check({}, {"alacer-core": {"floor": 0}})
        self.assertTrue(any("no source found" in error for error in errors))

    def test_the_ratchet_raises_a_floor_and_records_the_measurement(self) -> None:
        updated = coverage.ratchet(
            {"alacer-core": (8, 621)},
            {"alacer-core": {"floor": 7, "measured": 7, "total": 620}},
        )
        self.assertEqual(updated["alacer-core"], {"floor": 8, "measured": 8, "total": 621})

    def test_the_ratchet_refuses_to_lower_a_floor(self) -> None:
        with self.assertRaises(SystemExit) as caught:
            coverage.ratchet({"alacer-core": (6, 621)}, {"alacer-core": {"floor": 7}})
        self.assertIn("refusing to lower", str(caught.exception))


if __name__ == "__main__":
    unittest.main()
