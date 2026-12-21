#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]
//! M164 exit-criteria integration tests (G17, ADR-0167): the `rsx!`
//! compile-fail UI corpus.
//!
//! The macro's diagnostics are part of its contract the same way its
//! expansion is: a user who writes a malformed view reads the error, not
//! the source. Until this cut nothing pinned that text — the error classes
//! were exercised only indirectly by unit tests asserting `is_err()`, so a
//! message could be reworded, a span moved onto the wrong token, or a class
//! quietly lost without a red test. The corpus at
//! `crates/alacer-macro/tests/ui/` now holds one case per class, each with
//! a reviewed `.stderr`, and `alacer-macro`'s `ui` test diffs rustc's real
//! output against it.
//!
//! Two things are checkable headlessly and are what this suite proves:
//!
//! - **the corpus is complete and paired** — every `.rs` case has its
//!   `.stderr`, and the case set is exactly the class table
//!   [`ERROR_CLASSES`] the ADR documents (no orphan case, no undocumented
//!   class);
//! - **the mapping is the ADR's** — each case name, class id and
//!   diagnostic substring appears in `ADR-0167`, and the pinned stderr
//!   still carries that diagnostic.
//!
//! The last test is the positive half of a compile-fail suite: valid
//! `rsx!` usage still expands and builds the tree it always built. A
//! corpus of failures alone would pass even if the macro rejected
//! everything.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use alacer_macro::rsx;
use alacer_view::PropValue;

/// The documented error classes: `(class id, UI case stem, diagnostic)`.
///
/// One row per distinct class the macro emits, enumerated from
/// `crates/alacer-macro/src/lib.rs`. The class id is the ADR's handle, the
/// stem names `tests/ui/<stem>.rs` (and its `.stderr`), and the diagnostic
/// is the stable substring a user reads in the pinned stderr.
const ERROR_CLASSES: &[(&str, &str, &str)] = &[
    (
        "RSX-ROOT-01",
        "rsx_root_not_element",
        "rsx! expects one root element",
    ),
    (
        "RSX-ROOT-02",
        "rsx_multiple_roots",
        "rsx! takes exactly one root element",
    ),
    (
        "RSX-SYNTAX-01",
        "rsx_root_missing_body",
        "expected curly braces",
    ),
    (
        "RSX-BODY-01",
        "rsx_malformed_body",
        "rsx! expected an element",
    ),
    (
        "RSX-BODY-02",
        "rsx_element_misspelled",
        "did you mean `label { ... }`",
    ),
    ("RSX-PROP-01", "rsx_prop_missing_colon", "expected `:`"),
    (
        "RSX-PROP-02",
        "rsx_prop_missing_value",
        "expected an expression",
    ),
    (
        "RSX-PROP-03",
        "rsx_prop_misspelled",
        "did you mean `text: <expression>`",
    ),
    (
        "RSX-FOR-01",
        "rsx_for_body_cardinality",
        "a `for` body must contain exactly one element",
    ),
    ("RSX-FOR-02", "rsx_for_missing_in", "expected `in`"),
    (
        "RSX-FOR-03",
        "rsx_for_missing_pattern",
        "expected one of: identifier",
    ),
    (
        "RSX-FOR-04",
        "rsx_for_missing_iterable",
        "expected an expression",
    ),
    ("RSX-IF-01", "rsx_if_missing_else", "needs an `else` branch"),
    (
        "RSX-IF-02",
        "rsx_if_branch_cardinality",
        "an `if` branch must contain exactly one element",
    ),
    (
        "RSX-IF-03",
        "rsx_else_branch_cardinality",
        "an `else` branch must contain exactly one element",
    ),
    (
        "RSX-IF-04",
        "rsx_if_missing_condition",
        "expected an expression",
    ),
    (
        "RSX-TEXT-01",
        "rsx_text_prop_and_children",
        "either a `text:` prop or string children",
    ),
    (
        "RSX-TEXT-02",
        "rsx_text_unterminated_interpolation",
        "unterminated `{`",
    ),
    (
        "RSX-TEXT-03",
        "rsx_text_interpolation_not_expression",
        "is not an expression",
    ),
    (
        "RSX-TEXT-04",
        "rsx_text_unmatched_brace_close",
        "unmatched `}`",
    ),
];

/// The workspace root, two levels above this crate.
fn workspace_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .expect("the workspace root is reachable from the testing crate")
}

/// The UI corpus directory.
fn ui_dir() -> PathBuf {
    workspace_root().join("crates/alacer-macro/tests/ui")
}

/// Every file in `dir` with `extension`, by stem.
fn stems_with(dir: &Path, extension: &str) -> BTreeSet<String> {
    fs::read_dir(dir)
        .unwrap_or_else(|error| panic!("{} is readable: {error}", dir.display()))
        .map(|entry| entry.expect("a readable directory entry").path())
        .filter(|path| path.extension().is_some_and(|ext| ext == extension))
        .map(|path| {
            path.file_stem()
                .expect("a file with an extension has a stem")
                .to_string_lossy()
                .into_owned()
        })
        .collect()
}

/// The ADR text: the M164 table plus M189's extension of it.
///
/// M189 added cases for the new labels and did-you-mean suggestions and
/// recorded their classes in ADR-0198; the table above stays the one
/// class→case map, so the documentation check reads both ADRs.
fn adr() -> String {
    let mut text = String::new();
    for relative in [
        "docs/adr/ADR-0167-m164-scope.md",
        "docs/adr/ADR-0198-m189-scope.md",
    ] {
        let path = workspace_root().join(relative);
        text.push_str(
            &fs::read_to_string(&path)
                .unwrap_or_else(|error| panic!("{} is readable: {error}", path.display())),
        );
        text.push('\n');
    }
    text
}

#[test]
fn m164_every_ui_case_is_paired_with_its_stderr() {
    let dir = ui_dir();
    assert!(dir.is_dir(), "the UI corpus exists at {}", dir.display());
    let cases = stems_with(&dir, "rs");
    let expectations = stems_with(&dir, "stderr");
    assert!(!cases.is_empty(), "the UI corpus is not empty");
    let unpaired: Vec<&String> = cases.difference(&expectations).collect();
    let orphaned: Vec<&String> = expectations.difference(&cases).collect();
    assert!(
        unpaired.is_empty(),
        "every UI case has a .stderr expectation; missing: {unpaired:?}"
    );
    assert!(
        orphaned.is_empty(),
        "every .stderr belongs to a UI case; orphaned: {orphaned:?}"
    );
    let harness = fs::read_to_string(workspace_root().join("crates/alacer-macro/tests/ui.rs"))
        .expect("the trybuild harness is readable");
    assert!(
        harness.contains("compile_fail(\"tests/ui/*.rs\")"),
        "the harness compiles the corpus in compile-fail mode"
    );
}

#[test]
fn m164_the_corpus_is_exactly_the_documented_error_classes() {
    let documented: BTreeSet<String> = ERROR_CLASSES
        .iter()
        .map(|(_, case, _)| (*case).to_owned())
        .collect();
    assert_eq!(
        documented.len(),
        ERROR_CLASSES.len(),
        "the class table names each case once"
    );
    let present = stems_with(&ui_dir(), "rs");
    assert_eq!(
        present, documented,
        "the UI corpus is exactly the ADR's class table: no orphan case, no undocumented class"
    );
}

#[test]
fn m164_every_case_maps_onto_its_documented_class() {
    let adr = adr();
    for (class, case, diagnostic) in ERROR_CLASSES {
        assert!(
            adr.contains(class),
            "the ADR documents class {class} (case {case})"
        );
        assert!(
            adr.contains(case),
            "the ADR names the UI case {case} for {class}"
        );
        assert!(
            adr.contains(diagnostic),
            "the ADR quotes {class}'s diagnostic: {diagnostic:?}"
        );
        let stderr_path = ui_dir().join(format!("{case}.stderr"));
        let stderr = fs::read_to_string(&stderr_path)
            .unwrap_or_else(|error| panic!("{} is readable: {error}", stderr_path.display()));
        assert!(
            stderr.contains(diagnostic),
            "{case} still emits {class}'s diagnostic {diagnostic:?}; got:\n{stderr}"
        );
    }
}

#[test]
fn m164_valid_rsx_still_compiles() {
    // The positive half: the corpus above only proves the macro refuses
    // malformed input, not that it accepts well-formed input. This is a
    // compile-time proof first (the `rsx!` invocation must expand), then a
    // structural one (the tree is the one the DSL describes).
    let view = rsx! {
        column { gap: 4.0,
            label { text: "Hello {1 + 1}" }
            for item in [10_u64, 20].into_iter() {
                label { key: item, text: "Item {item}" }
            }
        }
    };
    assert_eq!(view.element, "column", "the root element is the named one");
    assert_eq!(
        view.children.len(),
        3,
        "one literal child plus the two the `for` loop yields"
    );
    match view.children[0].props_map().get("text") {
        Some(PropValue::Text(text)) => {
            assert_eq!(text, "Hello 2", "interpolation evaluates in a text prop");
        }
        other => panic!("the label's text prop is text, got {other:?}"),
    }
    assert_eq!(
        view.children[1].key,
        Some(10),
        "the loop's key prop lands on the node identity"
    );
    assert_eq!(
        view.children[2].key,
        Some(20),
        "the second iteration keeps its own key"
    );
}
