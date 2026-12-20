#!/usr/bin/env python3
"""Unit suite for `check_panic_budget.py` (G18's tamper test, M167).

The heuristic is exercised on small sources: a `#[cfg(test)]` module is
masked, a comment line is skipped, and the three budget tokens count while
`.unwrap_or(...)` does not. Then a minimal workspace in a temporary
directory is budgeted, tampered past its ceiling, refused, and ratcheted
back down with `--update`.

Run with `python3 -m unittest scripts.test_check_panic_budget` from the repo
root, or `python3 scripts/test_check_panic_budget.py` directly.
"""

from __future__ import annotations

import io
import json
import sys
import tempfile
import unittest
from contextlib import redirect_stderr, redirect_stdout
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))

import check_panic_budget as budget  # noqa: E402  (after the path insert)


LIB = """\
pub fn live(node: usize) -> usize {
    let slot = SLOTS.get(node).expect("the node is live");
    if slot == 0 { panic!("empty slot"); }
    let other = node.unwrap_or_default();
    let value = OTHER.unwrap();
    let _ = other;
    value
}
"""

TESTS = """\
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_works() {
        let x = Some(1).unwrap();
        assert_eq!(x.expect("value"), 1);
        if x == 0 { panic!("never"); }
    }
}
"""


class MaskTestItemsTest(unittest.TestCase):
    def test_the_test_module_is_masked_and_the_library_kept(self) -> None:
        masked = budget.mask_test_items(LIB + TESTS)
        self.assertIn('expect("the node is live")', masked)
        self.assertNotIn("Some(1).unwrap()", masked)
        self.assertNotIn('x.expect("value")', masked)
        self.assertEqual(masked.count("\n"), (LIB + TESTS).count("\n"))

    def test_a_cfg_test_fn_is_masked(self) -> None:
        source = "#[cfg(test)]\nfn helper() -> u32 { 1u32.unwrap() }\nfn live() -> u32 { 2 }\n"
        masked = budget.mask_test_items(source)
        self.assertNotIn("unwrap", masked)
        self.assertIn("fn live", masked)

    def test_a_cfg_test_statement_is_masked_to_its_semicolon(self) -> None:
        source = "#[cfg(test)]\nuse super::*;\nfn live() { Some(1).unwrap(); }\n"
        masked = budget.mask_test_items(source)
        self.assertNotIn("use super", masked)
        self.assertIn("Some(1).unwrap()", masked)


class CountSourceTest(unittest.TestCase):
    def test_the_three_tokens_count_and_unwrap_or_does_not(self) -> None:
        # expect, panic! and .unwrap() are three; .unwrap_or_default() is none.
        self.assertEqual(budget.count_source(LIB), 3)

    def test_test_modules_do_not_spend_budget(self) -> None:
        self.assertEqual(budget.count_source(LIB), budget.count_source(LIB + TESTS))

    def test_comment_lines_are_skipped(self) -> None:
        source = "// foo.unwrap()\n/// bar.expect(\"x\")\nfn live() { 1 }\n"
        self.assertEqual(budget.count_source(source), 0)


class BudgetTest(unittest.TestCase):
    def setUp(self) -> None:
        self.tmp = tempfile.TemporaryDirectory()
        self.root = Path(self.tmp.name)
        self.crates = self.root / "crates"
        for name, source in (("alpha", LIB), ("beta", "fn b() { 1 }\n")):
            src = self.crates / name / "src"
            src.mkdir(parents=True)
            (src / "lib.rs").write_text(source)
        self.budget_path = self.root / "benchmarks" / "panic-budget.json"

    def tearDown(self) -> None:
        self.tmp.cleanup()

    def test_collect_counts_each_crate(self) -> None:
        self.assertEqual(budget.collect(self.crates), {"alpha": 3, "beta": 0})

    def test_update_then_check_is_green(self) -> None:
        document = budget.write_budget(budget.collect(self.crates), self.budget_path)
        self.assertEqual(document["total"], 3)
        loaded = budget.load(self.budget_path)
        self.assertEqual(budget.check(loaded, budget.collect(self.crates)), [])

    def test_a_crate_over_its_ceiling_is_refused(self) -> None:
        budget.write_budget(budget.collect(self.crates), self.budget_path)
        (self.crates / "alpha" / "src" / "lib.rs").write_text(LIB + LIB)
        errors = budget.check(budget.load(self.budget_path), budget.collect(self.crates))
        self.assertTrue(any("alpha" in error and "exceed" in error for error in errors), errors)

    def test_a_missing_crate_row_is_refused(self) -> None:
        document = {
            "schema": 1,
            "crates": {"alpha": 3},
            "total": 3,
        }
        errors = budget.check(document, budget.collect(self.crates))
        self.assertTrue(any("beta" in error for error in errors), errors)

    def test_a_negative_ceiling_is_refused(self) -> None:
        document = {"schema": 1, "crates": {"alpha": -1, "beta": 0}, "total": -1}
        errors = budget.check(document, budget.collect(self.crates))
        self.assertTrue(any("negative ceiling" in error for error in errors), errors)

    def test_main_updates_and_then_checks(self) -> None:
        argv = ["--budget", str(self.budget_path), "--crates", str(self.crates)]
        with redirect_stdout(io.StringIO()):
            self.assertEqual(budget.main([*argv, "--update"]), 0)
        with redirect_stdout(io.StringIO()):
            self.assertEqual(budget.main(argv), 0)
        written = json.loads(self.budget_path.read_text())
        self.assertEqual(written["crates"], {"alpha": 3, "beta": 0})

    def test_main_fails_over_budget(self) -> None:
        argv = ["--budget", str(self.budget_path), "--crates", str(self.crates)]
        with redirect_stdout(io.StringIO()):
            budget.main([*argv, "--update"])
        (self.crates / "alpha" / "src" / "lib.rs").write_text(LIB + LIB)
        with redirect_stderr(io.StringIO()), redirect_stdout(io.StringIO()):
            self.assertEqual(budget.main(argv), 1)

    def test_main_reports_a_missing_budget(self) -> None:
        argv = ["--budget", str(self.budget_path), "--crates", str(self.crates)]
        with redirect_stderr(io.StringIO()):
            self.assertEqual(budget.main(argv), 1)


if __name__ == "__main__":
    unittest.main()
