#!/usr/bin/env python3
"""Unit suite for the metadata rules in `check_metadata.py` (M193)."""

from __future__ import annotations

import unittest

import check_metadata


class MetadataRulesTest(unittest.TestCase):
    def test_a_good_keyword_set_is_clean(self) -> None:
        self.assertEqual(check_metadata.keyword_errors(["gui", "widgets", "a11y"]), [])

    def test_keywords_are_lowercase_bounded_and_unique(self) -> None:
        self.assertTrue(check_metadata.keyword_errors(["GUI"]))
        self.assertTrue(check_metadata.keyword_errors(["x" * 21]))
        self.assertTrue(check_metadata.keyword_errors(["gui", "gui"]))
        self.assertTrue(check_metadata.keyword_errors([]))
        self.assertTrue(check_metadata.keyword_errors(["a", "b", "c", "d", "e", "f"]))
        self.assertTrue(check_metadata.keyword_errors(["bad space"]))

    def test_categories_follow_the_crates_io_shape(self) -> None:
        self.assertEqual(
            check_metadata.category_errors(["gui", "development-tools::debugging"]), []
        )
        self.assertTrue(check_metadata.category_errors(["Gui"]))
        self.assertTrue(check_metadata.category_errors(["Gui::Debugging"]))
        self.assertTrue(check_metadata.category_errors(["not-a-slug"]))

    def test_inherited_reads_the_workspace_shape(self) -> None:
        self.assertTrue(check_metadata.inherited({"workspace": True}))
        self.assertFalse(check_metadata.inherited({"workspace": False}))
        self.assertFalse(check_metadata.inherited("MIT"))


if __name__ == "__main__":
    unittest.main()
