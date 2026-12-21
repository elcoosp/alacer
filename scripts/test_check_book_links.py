#!/usr/bin/env python3
"""Unit suite for `check_book_links.py`.

Each tamper is a minimal book in a temporary directory: a valid link, a
broken one, an external one, an anchor-only one, a link inside a fence, a
Rust fence that must compile, an ignored fence with and without a reason.
The cargo step itself is not unit-tested (it is the integration gate the
milestone's exit criteria run); the planning around it is.

Run with ``python3 -m unittest scripts.test_check_book_links`` from the repo
root, or ``python3 scripts/test_check_book_links.py`` directly.
"""

from __future__ import annotations

import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))

import check_book_links as book  # noqa: E402


def make_book(chapters: dict[str, str]) -> Path:
    """Write a minimal `src` tree and return its root."""
    root = Path(tempfile.mkdtemp(prefix="book-unit-"))
    for name, text in chapters.items():
        path = root / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text, encoding="utf-8")
    return root


class CheckLinksTest(unittest.TestCase):
    def test_resolves_relative_and_skips_external(self) -> None:
        src = make_book(
            {
                "a.md": "# A\n\n[good](b.md) [ext](https://example.com/x.md) [anchor](#a)\n",
                "b.md": "# B\n",
            }
        )
        self.assertEqual(book.check_links(src), [])

    def test_reports_a_broken_link(self) -> None:
        src = make_book({"a.md": "# A\n\n[gone](missing.md)\n"})
        errors = book.check_links(src)
        self.assertEqual(len(errors), 1)
        self.assertIn("missing.md", errors[0])

    def test_ignores_links_inside_fences(self) -> None:
        src = make_book({"a.md": "# A\n\n```text\n[not a link](missing.md)\n```\n"})
        self.assertEqual(book.check_links(src), [])

    def test_fragment_does_not_hide_a_missing_file(self) -> None:
        src = make_book({"a.md": "# A\n\n[gone](missing.md#part)\n"})
        self.assertEqual(len(book.check_links(src)), 1)

    def test_summary_is_not_a_chapter(self) -> None:
        src = make_book({"SUMMARY.md": "# Summary\n", "a.md": "# A\n"})
        self.assertEqual([p.name for p in book.chapter_files(src)], ["a.md"])


class RustBlocksTest(unittest.TestCase):
    def test_collects_only_rust_fences(self) -> None:
        src = make_book(
            {
                "a.md": (
                    "# A\n\n```sh\ncargo test\n```\n\n"
                    "```rust\nlet x = 1;\n```\n\n"
                    "```rust,ignore\n// ignore: needs a window\n```\n"
                )
            }
        )
        blocks = list(book.rust_blocks(src))
        self.assertEqual([info for _, _, info, _ in blocks], ["rust", "rust,ignore"])

    def test_hidden_lines_and_wrapping(self) -> None:
        prepared = book.prepare(["# let hidden = 1;", "let shown = hidden;"])
        self.assertIn("let hidden = 1;", prepared)
        self.assertIn("fn main()", prepared)

    def test_hidden_escape(self) -> None:
        prepared = book.prepare(["##[allow(unused)]", "let x = 1;"])
        self.assertIn("#[allow(unused)]", prepared)

    def test_existing_main_is_not_wrapped(self) -> None:
        prepared = book.prepare(["fn main() {}", "fn helper() {}"])
        self.assertEqual(prepared.count("fn main()"), 1)

    def test_inner_attributes_are_hoisted(self) -> None:
        prepared = book.prepare(["#![allow(deprecated)]", "let x = 1;"])
        self.assertTrue(prepared.startswith("#![allow(deprecated)]"))
        self.assertLess(
            prepared.index("#![allow(deprecated)]"), prepared.index("fn main()")
        )


class PlanTest(unittest.TestCase):
    def test_ignore_needs_a_reason(self) -> None:
        src = make_book(
            {
                "a.md": (
                    "# A\n\n```rust,ignore\nlet x = 1;\n```\n\n"
                    "```rust,ignore\n// ignore: opens a window\nlet y = 2;\n```\n"
                )
            }
        )
        units, errors = book.plan_code_blocks(src)
        self.assertEqual(units, [])
        self.assertEqual(len(errors), 1)
        self.assertIn("rust,ignore", errors[0])

    def test_ignored_blocks_are_not_units(self) -> None:
        src = make_book(
            {"a.md": "# A\n\n```rust,ignore\n// ignore: it needs a GPU\nlet x = 1;\n```\n"}
        )
        units, errors = book.plan_code_blocks(src)
        self.assertEqual((units, errors), ([], []))

    def test_plain_blocks_become_units(self) -> None:
        src = make_book({"a.md": "# A\n\n```rust\nlet x = 1;\n```\n"})
        units, errors = book.plan_code_blocks(src)
        self.assertEqual(errors, [])
        self.assertEqual(len(units), 1)
        self.assertIn("fn main()", units[0][2])


class ExpectedOutputTest(unittest.TestCase):
    def test_markers_are_extracted_and_trimmed(self) -> None:
        body = ['println!("x");', "// => x", "//=>  y  "]
        self.assertEqual(book.expected_outputs(body), ["x", "y"])

    def test_empty_marker_is_not_an_assertion(self) -> None:
        self.assertEqual(book.expected_outputs(["// =>", "let x = 1;"]), [])

    def test_marked_block_is_a_unit_with_expected_output(self) -> None:
        src = make_book(
            {"a.md": '# A\n\n```rust\nprintln!("x");\n// => x\n```\n'}
        )
        units, errors = book.plan_code_blocks(src)
        self.assertEqual(errors, [])
        self.assertEqual(units[0][3], ["x"])

    def test_unmarked_block_asserts_nothing(self) -> None:
        src = make_book({"a.md": "# A\n\n```rust\nlet x = 1;\n```\n"})
        units, _ = book.plan_code_blocks(src)
        self.assertEqual(units[0][3], [])

    def test_marked_units_are_also_written_as_binaries(self) -> None:
        project = Path(tempfile.mkdtemp(prefix="book-project-"))
        units = [(Path("a.md"), 1, "fn main() {}", ["x"])]
        book.cargo_project(units, project)
        self.assertTrue((project / "src" / "bin" / "block_000.rs").is_file())
        self.assertTrue((project / "tests" / "block_000.rs").is_file())


if __name__ == "__main__":
    unittest.main()
