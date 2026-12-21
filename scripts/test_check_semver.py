#!/usr/bin/env python3
"""Unit suite for `check_semver.py` (G15's tamper test, M190).

The gate's one job is the set difference: a baseline item that is gone is a
break, a new item is not. These tests pin that on tiny synthetic surfaces,
then exercise the CLI end to end (check, refuse, accept) without touching
`cargo` or the real baseline.

Run with `python3 -m unittest scripts.test_check_semver` from the repo root,
or `python3 scripts/test_check_semver.py` directly.
"""

from __future__ import annotations

import io
import sys
import tempfile
import unittest
from contextlib import redirect_stderr, redirect_stdout
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))

import check_semver as semver  # noqa: E402  (after the path insert)


BASELINE = """\
pub fn demo::Widget::width(&self) -> u32
pub enum demo::Color
pub enum demo::Color::Red
pub enum demo::Color::Blue
"""


def run_cli(*args: str) -> tuple[int, str, str]:
    """Call `main` with captured streams; return (code, stdout, stderr)."""
    out, err = io.StringIO(), io.StringIO()
    with redirect_stdout(out), redirect_stderr(err):
        code = semver.main(list(args))
    return code, out.getvalue(), err.getvalue()


class NormalizeTest(unittest.TestCase):
    def test_sorted_deduplicated_and_blank_lines_dropped(self) -> None:
        text = "b\n\na\nb\n  \n"
        self.assertEqual(semver.normalize(text), ["a", "b"])

    def test_trailing_whitespace_is_not_an_item(self) -> None:
        self.assertEqual(semver.normalize("a  \na\t\n"), ["a"])


class DiffTest(unittest.TestCase):
    def test_an_identical_surface_has_no_break(self) -> None:
        items = semver.normalize(BASELINE)
        self.assertEqual(semver.diff(items, items), ([], []))

    def test_a_removed_item_is_a_break(self) -> None:
        baseline = semver.normalize(BASELINE)
        current = [item for item in baseline if "Color::Blue" not in item]
        removed, added = semver.diff(baseline, current)
        self.assertEqual(removed, ["pub enum demo::Color::Blue"])
        self.assertEqual(added, [])

    def test_a_changed_signature_is_a_removal_plus_an_addition(self) -> None:
        baseline = ["pub fn demo::Widget::width(&self) -> u32"]
        current = ["pub fn demo::Widget::width(&self) -> u64"]
        removed, added = semver.diff(baseline, current)
        self.assertEqual(removed, baseline)
        self.assertEqual(added, current)

    def test_a_new_item_is_not_a_break(self) -> None:
        baseline = ["pub fn demo::Widget::width(&self) -> u32"]
        current = [*baseline, "pub fn demo::Widget::height(&self) -> u32"]
        self.assertEqual(semver.diff(baseline, current), ([], [current[-1]]))


class WorkspaceTest(unittest.TestCase):
    def test_the_twelve_crates_are_discovered_from_the_manifest(self) -> None:
        crates = semver.workspace_crates()
        self.assertEqual(len(crates), 12)
        self.assertIn("alacer-core", crates)
        self.assertIn("alacer-testing", crates)
        self.assertEqual(crates, sorted(crates))


class CliTest(unittest.TestCase):
    def setUp(self) -> None:
        self.tmp = tempfile.TemporaryDirectory()
        self.root = Path(self.tmp.name)
        self.baseline = self.root / "baseline"
        self.surface = self.root / "surface"
        self.baseline.mkdir()
        self.surface.mkdir()
        (self.baseline / "demo.txt").write_text(BASELINE, encoding="utf-8")
        (self.surface / "demo.txt").write_text(BASELINE, encoding="utf-8")

    def tearDown(self) -> None:
        self.tmp.cleanup()

    def _run(self, *extra: str) -> tuple[int, str, str]:
        return run_cli(
            "--baseline-dir",
            str(self.baseline),
            "--from-dir",
            str(self.surface),
            "--crates",
            "demo",
            *extra,
        )

    def test_an_identical_surface_passes(self) -> None:
        code, out, err = self._run()
        self.assertEqual(code, 0, err)
        self.assertIn("OK", out)

    def test_a_synthetic_break_is_refused(self) -> None:
        (self.surface / "demo.txt").write_text(
            "pub enum demo::Color\npub enum demo::Color::Red\n", encoding="utf-8"
        )
        code, _, err = self._run()
        self.assertEqual(code, 1)
        self.assertIn("BREAK", err)
        self.assertIn("pub enum demo::Color::Blue", err)

    def test_a_missing_baseline_is_refused_not_ignored(self) -> None:
        (self.baseline / "demo.txt").unlink()
        code, _, err = self._run()
        self.assertEqual(code, 1)
        self.assertIn("no baseline", err)

    def test_accept_rebaselines_and_then_passes(self) -> None:
        changed_surface = "pub fn demo::Widget::width(&self) -> u64\n"
        (self.surface / "demo.txt").write_text(changed_surface, encoding="utf-8")
        self.assertEqual(self._run()[0], 1)
        code, out, err = self._run("--accept")
        self.assertEqual(code, 0, err)
        self.assertIn("re-baselined", out)
        self.assertEqual(
            (self.baseline / "demo.txt").read_text(encoding="utf-8"),
            changed_surface,
        )
        self.assertEqual(self._run()[0], 0)


if __name__ == "__main__":
    unittest.main()
