#!/usr/bin/env python3
"""Unit suite for `check_claims.py` (M157).

Builds tiny synthetic roots: a source document and a claims register,
then tampers with one rule at a time (drifted quote, missing evidence
path, unproven claim without its label, duplicate id, bad status,
uncovered section, unknown coverage id). Each tamper must be refused.

Run with `python3 -m unittest scripts.test_check_claims` from the repo
root, or `python3 scripts/test_check_claims.py` directly.
"""

from __future__ import annotations

import tempfile
import unittest
from pathlib import Path

import check_claims

SOURCE = """# Doc

## Alpha

The widget is fast.

## Beta

The widget is accessible.
"""


def register(*rows: str, coverage: str | None = None) -> str:
    cover = coverage or (
        "| Source | Section | Claims |\n"
        "| --- | --- | --- |\n"
        "| README.md | Alpha | C001 |\n"
        "| README.md | Beta | C002 |\n"
    )
    body = "\n".join(rows)
    return (
        "# Claims\n\n## Coverage\n\n"
        + cover
        + "\n## Ledger\n\n"
        + "| ID | Claim | Source | Status | Evidence |\n"
        + "| --- | --- | --- | --- | --- |\n"
        + body
        + "\n"
    )


class CheckClaimsTest(unittest.TestCase):
    def setUp(self) -> None:
        self._tmp = tempfile.TemporaryDirectory()
        self.root = Path(self._tmp.name)
        (self.root / "README.md").write_text(SOURCE)
        (self.root / "proves.md").write_text("proof\n")

    def tearDown(self) -> None:
        self._tmp.cleanup()

    def check(self, text: str) -> list[str]:
        claims = self.root / "CLAIMS.md"
        claims.write_text(text)
        return check_claims.check(claims, self.root)

    def assert_refused(self, text: str, needle: str) -> None:
        errors = self.check(text)
        self.assertTrue(errors, "expected the tamper to be refused")
        self.assertTrue(
            any(needle in error for error in errors), f"{needle!r} not in {errors}"
        )

    def test_valid(self) -> None:
        text = register(
            "| C001 | The widget is fast. | README.md | verified | proves.md |",
            "| C002 | The widget is accessible. | README.md | unverified | UNVERIFIED: needs a live AT session |",
        )
        self.assertEqual(self.check(text), [])

    def test_drifted_quote(self) -> None:
        text = register(
            "| C001 | The widget is blazing. | README.md | verified | proves.md |",
            "| C002 | The widget is accessible. | README.md | unverified | UNVERIFIED: needs a live AT session |",
        )
        self.assert_refused(text, "quote not found")

    def test_missing_source(self) -> None:
        text = register(
            "| C001 | The widget is fast. | NOPE.md | verified | proves.md |",
            "| C002 | The widget is accessible. | README.md | unverified | UNVERIFIED: needs a live AT session |",
        )
        self.assert_refused(text, "does not exist")

    def test_missing_evidence_path(self) -> None:
        text = register(
            "| C001 | The widget is fast. | README.md | verified | missing.md |",
            "| C002 | The widget is accessible. | README.md | unverified | UNVERIFIED: needs a live AT session |",
        )
        self.assert_refused(text, "evidence path")

    def test_unproven_without_label(self) -> None:
        text = register(
            "| C001 | The widget is fast. | README.md | verified | proves.md |",
            "| C002 | The widget is accessible. | README.md | unverified | it is not |",
        )
        self.assert_refused(text, "needs UNVERIFIED: reason")

    def test_unproven_with_empty_reason(self) -> None:
        text = register(
            "| C001 | The widget is fast. | README.md | verified | proves.md |",
            "| C002 | The widget is accessible. | README.md | unmeasured | UNMEASURED: |",
        )
        self.assert_refused(text, "needs a reason")

    def test_duplicate_id(self) -> None:
        text = register(
            "| C001 | The widget is fast. | README.md | verified | proves.md |",
            "| C001 | The widget is accessible. | README.md | unverified | UNVERIFIED: needs a live AT session |",
        )
        self.assert_refused(text, "duplicate id")

    def test_bad_status(self) -> None:
        text = register(
            "| C001 | The widget is fast. | README.md | probably | proves.md |",
            "| C002 | The widget is accessible. | README.md | unverified | UNVERIFIED: needs a live AT session |",
        )
        self.assert_refused(text, "bad status")

    def test_uncovered_section(self) -> None:
        text = register(
            "| C001 | The widget is fast. | README.md | verified | proves.md |",
            "| C002 | The widget is accessible. | README.md | unverified | UNVERIFIED: needs a live AT session |",
            coverage=(
                "| Source | Section | Claims |\n"
                "| --- | --- | --- |\n"
                "| README.md | Alpha | C001 |\n"
            ),
        )
        self.assert_refused(text, "section 'Beta' has no row")

    def test_unknown_coverage_id(self) -> None:
        text = register(
            "| C001 | The widget is fast. | README.md | verified | proves.md |",
            "| C002 | The widget is accessible. | README.md | unverified | UNVERIFIED: needs a live AT session |",
            coverage=(
                "| Source | Section | Claims |\n"
                "| --- | --- | --- |\n"
                "| README.md | Alpha | C001 |\n"
                "| README.md | Beta | C002, C099 |\n"
            ),
        )
        self.assert_refused(text, "unknown claim C099")

    def test_line_pinned_source(self) -> None:
        text = register(
            "| C001 | The widget is fast. | README.md#L5 | verified | proves.md |",
            "| C002 | The widget is accessible. | README.md | unverified | UNVERIFIED: needs a live AT session |",
        )
        self.assertEqual(self.check(text), [])

    def test_line_pinned_source_out_of_range(self) -> None:
        text = register(
            "| C001 | The widget is fast. | README.md#L999 | verified | proves.md |",
            "| C002 | The widget is accessible. | README.md | unverified | UNVERIFIED: needs a live AT session |",
        )
        self.assert_refused(text, "out of range")

    def test_escaped_pipe_in_claim(self) -> None:
        (self.root / "README.md").write_text("masks `A | B` here\n")
        text = (
            "# Claims\n\n"
            "| ID | Claim | Source | Status | Evidence |\n"
            "| --- | --- | --- | --- | --- |\n"
            "| C001 | masks `A \\| B` here | README.md | verified | proves.md |\n"
        )
        self.assertEqual(self.check(text), [])


if __name__ == "__main__":
    unittest.main()
