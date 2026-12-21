#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]
//! M281 exit-criteria integration tests (ADR-0229): the EN 301 549 /
//! Section 508 accessibility statement and the app-author template.
//!
//! The documents are the deliverable, so the suite checks their shape:
//!
//! - **coverage** — every WCAG criterion in M280's matrix has exactly one
//!   conformance row in the statement, and its status is from the fixed
//!   vocabulary;
//! - **standards** — every row names an EN 301 549 clause and a Revised
//!   Section 508 clause, and the statement names both standards;
//! - **template** — every required author field is a section, and the
//!   template points at the M289 checklist;
//! - **book** — the chapter is in `SUMMARY.md` and links both documents.

use std::collections::BTreeSet;

/// The published WCAG 2.2 AA mapping: the source of the criterion set.
const WCAG_DOC: &str = include_str!("../../../docs/production/a11y/wcag.md");

/// The framework accessibility statement under test.
const STATEMENT: &str = include_str!("../../../docs/production/a11y/statement.md");

/// The app-author template under test.
const TEMPLATE: &str = include_str!("../../../docs/production/a11y/statement-template.md");

/// The book's table of contents.
const SUMMARY: &str = include_str!("../../../docs/book/src/SUMMARY.md");

/// The book chapter that links the statement and the template.
const BOOK_CHAPTER: &str = include_str!("../../../docs/book/src/accessibility/statement.md");

/// The only allowed conformance statuses.
const STATUS_VOCABULARY: [&str; 5] = [
    "Supports",
    "Partially supports",
    "Does not support",
    "Not applicable",
    "Not assessed",
];

/// The sections an app author must fill in.
const REQUIRED_TEMPLATE_FIELDS: [&str; 12] = [
    "Product name",
    "Product version",
    "Date",
    "Standards and conformance target",
    "Conformance status",
    "Platform and assistive technology",
    "Scope",
    "Known issues and limitations",
    "Accessibility features",
    "Assessment method",
    "Contact and feedback",
    "Review",
];

/// One row of the statement's conformance table.
struct ConformanceRow {
    criterion: &'static str,
    status: &'static str,
    en: &'static str,
    section508: &'static str,
}

/// A WCAG criterion id: starts with a digit and contains a dot (`1.4.3`).
fn is_criterion(token: &str) -> bool {
    token.starts_with(|c: char| c.is_ascii_digit()) && token.contains('.')
}

/// The criterion ids in M280's matrix header, in column order.
fn matrix_criteria() -> Vec<&'static str> {
    let mut inside = false;
    for line in WCAG_DOC.lines() {
        if line.contains("matrix:start") {
            inside = true;
            continue;
        }
        if line.contains("matrix:end") {
            break;
        }
        if inside && line.starts_with("| element |") {
            return line
                .split('|')
                .filter_map(|cell| cell.split_whitespace().next())
                .filter(|token| is_criterion(token))
                .collect();
        }
    }
    Vec::new()
}

/// The rows of the statement's `conformance` block.
fn conformance_rows() -> Vec<ConformanceRow> {
    let mut inside = false;
    let mut rows = Vec::new();
    for line in STATEMENT.lines() {
        if line.contains("conformance:start") {
            inside = true;
            continue;
        }
        if line.contains("conformance:end") {
            break;
        }
        if !inside || !line.trim_start().starts_with('|') {
            continue;
        }
        let cells: Vec<&str> = line
            .trim()
            .trim_matches('|')
            .split('|')
            .map(str::trim)
            .collect();
        if cells.len() < 4 || !is_criterion(cells[0]) {
            continue;
        }
        rows.push(ConformanceRow {
            criterion: cells[0],
            status: cells[1],
            en: cells[2],
            section508: cells[3],
        });
    }
    rows
}

/// Every criterion in M280's matrix has exactly one statement row, and
/// every status is from the vocabulary.
#[test]
fn every_matrix_criterion_has_exactly_one_status() {
    let criteria = matrix_criteria();
    assert!(
        !criteria.is_empty(),
        "the WCAG matrix header parsed no criteria"
    );

    let rows = conformance_rows();
    let documented: BTreeSet<&str> = rows.iter().map(|row| row.criterion).collect();
    let expected: BTreeSet<&str> = criteria.iter().copied().collect();
    assert_eq!(
        documented, expected,
        "the statement and the WCAG matrix name different criteria"
    );

    for row in &rows {
        assert!(
            STATUS_VOCABULARY.contains(&row.status),
            "{}: {:?} is not in the status vocabulary",
            row.criterion,
            row.status
        );
    }
}

/// Both standards are named, and every criterion names a clause of each.
#[test]
fn every_criterion_names_en_and_section_508_clauses() {
    assert!(STATEMENT.contains("EN 301 549"), "EN 301 549 is not named");
    assert!(
        STATEMENT.contains("Section 508"),
        "Section 508 is not named"
    );

    let rows = conformance_rows();
    assert!(!rows.is_empty(), "the conformance table parsed empty");
    for row in &rows {
        assert!(
            row.en.contains("11."),
            "{}: {:?} names no EN 301 549 clause 11 requirement",
            row.criterion,
            row.en
        );
        assert!(
            row.section508.contains("502.")
                || row.section508.contains("602.")
                || row.section508.contains("302."),
            "{}: {:?} names no Section 508 clause",
            row.criterion,
            row.section508
        );
    }
}

/// The statement carries its version, date, contact route and the pointer
/// to the author template.
#[test]
fn the_statement_names_its_version_date_and_contact() {
    for needle in [
        "Document version",
        "21 December 2026",
        "https://github.com/elcoosp/alacer/issues",
        "statement-template.md",
    ] {
        assert!(
            STATEMENT.contains(needle),
            "the statement is missing {needle:?}"
        );
    }
}

/// The template has one section per required field and points at the
/// M289 checklist.
#[test]
fn the_template_has_every_required_field() {
    let headings: BTreeSet<&str> = TEMPLATE
        .lines()
        .filter_map(|line| line.trim().strip_prefix("## "))
        .collect();
    for field in REQUIRED_TEMPLATE_FIELDS {
        assert!(
            headings.contains(field),
            "the template is missing the {field:?} section"
        );
    }
    assert!(
        TEMPLATE.contains("a11y-guide.md"),
        "the template must point at the M289 checklist"
    );
}

/// The book chapter is in the summary and links the statement, the
/// template and the guide.
#[test]
fn the_book_chapter_is_in_the_summary_and_links_both_documents() {
    assert!(
        SUMMARY
            .lines()
            .any(|line| line.contains("accessibility/statement.md")),
        "the book chapter is not in SUMMARY.md"
    );
    for needle in ["statement.md", "statement-template.md", "a11y-guide.md"] {
        assert!(
            BOOK_CHAPTER.contains(needle),
            "the book chapter does not link {needle:?}"
        );
    }
}
