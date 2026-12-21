#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]
//! M293 exit criteria (ADR-0223): the concept guide is deep and whole.
//!
//! The guide's five core chapters are contracts, not prose:
//!
//! 1. **Present and reachable.** Each of the five chapters exists under
//!    `docs/book/src/concepts` and `SUMMARY.md` lists it.
//! 2. **A diagram, a real example.** Each chapter carries at least one
//!    ```mermaid fence (a known diagram kind, closed) and at least one
//!    ```rust fence that asserts something. The Rust fences are compiled by
//!    `scripts/check_book_links.py`; the Mermaid syntax is checked for shape
//!    here and rendered by hand in review.
//! 3. **The teaching shape.** Each chapter has a `## Common mistakes`
//!    section and links the architecture section that is its specification.
//! 4. **Words are defined once.** Every term on a chapter's `Terms:` line is
//!    a term in `docs/production/glossary.md`; the guide never invents a word
//!    the project's own glossary does not carry.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

/// The five chapters the guide is built around, in reading order.
const CHAPTERS: [&str; 5] = [
    "concepts/invalidation-currency.md",
    "concepts/pass-contract.md",
    "concepts/flux.md",
    "concepts/arena.md",
    "concepts/paint-and-journal.md",
];

/// The Mermaid diagram kinds the book may use. A fence must open with one of
/// them to be a diagram rather than a code block wearing the wrong label.
const MERMAID_KINDS: [&str; 10] = [
    "flowchart",
    "graph",
    "sequenceDiagram",
    "stateDiagram",
    "classDiagram",
    "erDiagram",
    "journey",
    "gantt",
    "pie",
    "timeline",
];

/// The repository root, from this crate's manifest directory.
fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn src() -> PathBuf {
    root().join("docs/book/src")
}

fn read(path: &Path) -> String {
    fs::read_to_string(path).unwrap_or_else(|error| panic!("read {}: {error}", path.display()))
}

/// The bodies of every closed fenced block labelled `info` in `content`.
fn fenced_blocks(content: &str, info: &str) -> Vec<String> {
    let opener = format!("```{info}");
    let mut blocks = Vec::new();
    let mut current: Option<Vec<&str>> = None;
    for line in content.lines() {
        if let Some(body) = current.as_mut() {
            if line.trim_start().starts_with("```") {
                blocks.push(body.join("\n"));
                current = None;
            } else {
                body.push(line);
            }
        } else if line.trim_start().starts_with(&opener) {
            current = Some(Vec::new());
        }
    }
    assert!(current.is_none(), "unclosed ```{info} fence");
    blocks
}

/// The glossary's defined terms, read from the `| **Term** | ... |` rows.
fn glossary_terms() -> BTreeSet<String> {
    let glossary = read(&root().join("docs/production/glossary.md"));
    glossary
        .lines()
        .filter_map(|line| {
            let rest = line.trim().strip_prefix("| **")?;
            let end = rest.find("**")?;
            Some(rest[..end].trim().to_string())
        })
        .collect()
}

/// The comma-separated terms a chapter's `Terms:` line declares.
fn chapter_terms(chapter: &str, content: &str) -> Vec<String> {
    content
        .lines()
        .find_map(|line| line.strip_prefix("Terms:"))
        .unwrap_or_else(|| panic!("{chapter}: no `Terms:` line"))
        .split(',')
        .map(|term| term.trim().trim_matches('`').trim().to_string())
        .filter(|term| !term.is_empty())
        .collect()
}

#[test]
fn m293_the_five_concept_chapters_exist_and_summary_lists_them() {
    let summary = read(&src().join("SUMMARY.md"));
    for chapter in CHAPTERS {
        let path = src().join(chapter);
        assert!(path.is_file(), "missing concept chapter: {chapter}");
        assert!(
            summary.contains(&format!("({chapter})")),
            "SUMMARY.md does not list {chapter}"
        );
    }
}

#[test]
fn m293_every_chapter_has_a_renderable_mermaid_diagram() {
    for chapter in CHAPTERS {
        let content = read(&src().join(chapter));
        let diagrams = fenced_blocks(&content, "mermaid");
        assert!(!diagrams.is_empty(), "{chapter}: no ```mermaid diagram");
        for diagram in &diagrams {
            let first = diagram
                .lines()
                .find(|line| !line.trim().is_empty())
                .unwrap_or_else(|| panic!("{chapter}: empty mermaid block"))
                .trim();
            assert!(
                MERMAID_KINDS.iter().any(|kind| first.starts_with(kind)),
                "{chapter}: mermaid block opens with {first:?}, not a known diagram kind"
            );
            assert!(
                diagram.lines().count() > 1,
                "{chapter}: a one-line mermaid block is not a diagram"
            );
        }
    }
}

#[test]
fn m293_every_chapter_has_a_runnable_rust_example() {
    for chapter in CHAPTERS {
        let content = read(&src().join(chapter));
        let examples = fenced_blocks(&content, "rust");
        assert!(!examples.is_empty(), "{chapter}: no ```rust example");
        assert!(
            examples.iter().any(|example| example.contains("assert")),
            "{chapter}: the Rust example asserts nothing, so it proves nothing"
        );
    }
}

#[test]
fn m293_every_chapter_teaches_mistakes_and_links_its_spec() {
    for chapter in CHAPTERS {
        let content = read(&src().join(chapter));
        assert!(
            content
                .lines()
                .any(|line| line.trim() == "## Common mistakes"),
            "{chapter}: no `## Common mistakes` section"
        );
        assert!(
            content.contains("architecture.md#"),
            "{chapter}: no anchored link to the architecture specification"
        );
    }
}

#[test]
fn m293_every_declared_term_is_defined_in_the_glossary() {
    let glossary = glossary_terms();
    assert!(
        glossary.contains("Change"),
        "the glossary reader found no known term; the table shape changed"
    );
    for chapter in CHAPTERS {
        let terms = chapter_terms(chapter, &read(&src().join(chapter)));
        assert!(!terms.is_empty(), "{chapter}: empty `Terms:` line");
        for term in terms {
            assert!(
                glossary.contains(&term),
                "{chapter}: term {term:?} is not defined in docs/production/glossary.md"
            );
        }
    }
}
