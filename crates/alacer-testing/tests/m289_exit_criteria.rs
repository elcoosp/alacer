#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]
//! M289 exit-criteria integration tests (ADR-0218): the app author's a11y
//! guide is not prose that can rot.
//!
//! Three claims, each executable:
//!
//! - **The checklist is a manifest.** Every `- [ ]` item in
//!   `docs/production/a11y-guide.md` ends with a `Proof:` naming an API or a
//!   test. This suite resolves every proof: a symbol must appear in the
//!   embedded source files, a path must exist in the repository. An item
//!   added without a proof, or a proof whose symbol is renamed away, fails.
//! - **The WCAG matrix is covered.** The nine criterion ids in M280's
//!   table (`docs/production/a11y/wcag.md`) must equal
//!   [`alacer_testing::wcag::Criterion::ALL`], and each must have a guide
//!   section or a row in the guide's documented not-applicable table.
//! - **The book is wired.** The chapter is in `SUMMARY.md`, the chapter
//!   file exists, it links the guide, and the scope ADR exists.
//!
//! The guide is the artifact under test; nothing here re-judges the widgets.

use std::path::{Path, PathBuf};

use alacer_testing::wcag::Criterion;

/// The published guide: the document whose checklist is the manifest.
const GUIDE: &str = include_str!("../../../docs/production/a11y-guide.md");

/// M280's mapping: its criterion table is the coverage source.
const WCAG: &str = include_str!("../../../docs/production/a11y/wcag.md");

/// The book's table of contents.
const SUMMARY: &str = include_str!("../../../docs/book/src/SUMMARY.md");

/// The book chapter that links the guide.
const BOOK_CHAPTER: &str = include_str!("../../../docs/book/src/accessibility/app-authors.md");

/// The scope ADR this milestone owes.
const SCOPE_ADR: &str = include_str!("../../../docs/adr/ADR-0218-m289-scope.md");

/// The sources a checklist proof may name, embedded so the symbol check is a
/// grep with no filesystem dependence. Paths are checked on disk separately.
const SOURCES: &[&str] = &[
    include_str!("../../alacer-core/src/widget.rs"),
    include_str!("../../alacer-core/src/announce.rs"),
    include_str!("../../alacer-core/src/passes.rs"),
    include_str!("../../alacer-core/src/threading.rs"),
    include_str!("../../alacer-testing/src/lib.rs"),
    include_str!("../../alacer-testing/src/at_loop.rs"),
    include_str!("../../alacer-testing/src/monkey.rs"),
    include_str!("../../alacer-testing/src/wcag.rs"),
    include_str!("m156_exit_criteria.rs"),
    include_str!("m280_exit_criteria.rs"),
    include_str!("m283_exit_criteria.rs"),
    include_str!("m285_exit_criteria.rs"),
    include_str!("m286_exit_criteria.rs"),
];

/// The repository root, from the crate manifest.
fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..")
}

/// Whether `relative` names an existing file or directory in the repository.
fn exists_in_repo(relative: &str) -> bool {
    repo_root().join(relative).exists()
}

/// One checklist item: its text and the proofs it names after `Proof:`.
struct Item<'a> {
    text: &'a str,
    proofs: Vec<&'a str>,
}

/// Every span inside backticks, in order: the odd pieces of a backtick split.
fn backticked(text: &str) -> Vec<&str> {
    text.split('`').skip(1).step_by(2).collect()
}

/// The `- [ ]` items of the guide, each with its `Proof:` spans (empty when
/// the item names none).
fn checklist_items(guide: &str) -> Vec<Item<'_>> {
    guide
        .lines()
        .filter_map(|line| {
            let text = line.trim_start().strip_prefix("- [ ] ")?;
            let proofs = text
                .rsplit_once("Proof:")
                .map(|(_, tail)| backticked(tail))
                .unwrap_or_default();
            Some(Item { text, proofs })
        })
        .collect()
}

/// Whether a proof resolves: a path exists on disk, a symbol appears in the
/// embedded sources. The last `::` segment is the symbol a source declares.
fn proof_resolves(proof: &str) -> bool {
    let token = proof.trim();
    if token.is_empty() {
        return false;
    }
    let looks_like_path = token.contains('/')
        || Path::new(token)
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("rs") || ext.eq_ignore_ascii_case("md"));
    if looks_like_path {
        return exists_in_repo(token);
    }
    let symbol = token.rsplit("::").next().unwrap_or(token);
    SOURCES.iter().any(|source| source.contains(symbol))
}

/// Whether a line is a WCAG id cell: digits and exactly two dots.
fn is_criterion_id(cell: &str) -> bool {
    let cell = cell.trim();
    cell.matches('.').count() == 2
        && cell.chars().all(|c| c.is_ascii_digit() || c == '.')
        && cell.chars().next().is_some_and(|c| c.is_ascii_digit())
}

/// The criterion ids in M280's tables, in first-seen order.
fn documented_criteria(doc: &str) -> Vec<&str> {
    let mut ids = Vec::new();
    for line in doc.lines() {
        let Some(cell) = line.split('|').nth(1) else {
            continue;
        };
        let cell = cell.trim();
        if is_criterion_id(cell) && !ids.contains(&cell) {
            ids.push(cell);
        }
    }
    ids
}

/// Whether the guide has a section headed by `id` (`### 1.4.3 …`).
fn guide_has_section(id: &str) -> bool {
    GUIDE.lines().any(|line| {
        line.strip_prefix("### ").is_some_and(|heading| {
            heading
                .strip_prefix(id)
                .is_some_and(|rest| rest.starts_with(' '))
        })
    })
}

/// Whether the guide's not-applicable table lists `id`.
fn guide_marks_not_applicable(id: &str) -> bool {
    let mut inside = false;
    for line in GUIDE.lines() {
        if line.contains("wcag-not-applicable:start") {
            inside = true;
            continue;
        }
        if line.contains("wcag-not-applicable:end") {
            break;
        }
        if inside
            && let Some(cell) = line.split('|').nth(1)
            && cell.trim() == id
        {
            return true;
        }
    }
    false
}

/// The manifest claim: every checklist item names a proof, and every proof
/// resolves to real source.
#[test]
fn m289_every_checklist_item_names_an_existing_proof() {
    let items = checklist_items(GUIDE);
    assert!(
        items.len() >= 12,
        "the checklist shrank to {} items: the guide must keep the shipping set",
        items.len()
    );
    for item in &items {
        assert!(
            !item.proofs.is_empty(),
            "checklist item names no `Proof:`: {:?}",
            item.text
        );
        for proof in &item.proofs {
            assert!(
                proof_resolves(proof),
                "checklist proof {proof:?} does not resolve (item {:?})",
                item.text
            );
        }
    }
}

/// The coverage claim: every criterion M280 maps has a guide section or a
/// documented not-applicable reason, and the guide's set is the matrix's.
#[test]
fn m289_every_mapped_wcag_criterion_is_covered() {
    let documented = documented_criteria(WCAG);
    let expected: Vec<&str> = Criterion::ALL
        .iter()
        .map(|criterion| criterion.id())
        .collect();
    assert_eq!(
        documented, expected,
        "M280's criterion table and alacer_testing::wcag::Criterion disagree"
    );
    for id in documented {
        assert!(
            guide_has_section(id) || guide_marks_not_applicable(id),
            "criterion {id} has no guide section and no not-applicable reason"
        );
    }
}

/// The wiring claim: the chapter is in the summary, on disk, and links the
/// guide; the scope ADR exists and the guide names it.
#[test]
fn m289_the_book_chapter_and_the_scope_adr_are_wired() {
    assert!(
        SUMMARY.contains("accessibility/app-authors.md"),
        "the chapter is missing from SUMMARY.md"
    );
    assert!(exists_in_repo("docs/book/src/accessibility/app-authors.md"));
    assert!(
        BOOK_CHAPTER.contains("a11y-guide.md"),
        "the chapter does not link the guide"
    );
    assert!(exists_in_repo("docs/adr/ADR-0218-m289-scope.md"));
    assert!(
        GUIDE.contains("ADR-0218"),
        "the guide does not name its scope ADR"
    );
    assert!(
        SCOPE_ADR.contains("m289_exit_criteria.rs"),
        "the scope ADR does not name its companion suite"
    );
}
