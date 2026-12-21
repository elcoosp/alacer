#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]
//! M189 exit-criteria integration tests (ADR-0198): the `rsx!` grammar is
//! frozen, and its three written halves stay in step.
//!
//! The freeze is a promise with three halves, each checked here:
//!
//! - **the grammar document matches the parser** — every production row in
//!   `docs/production/rsx-grammar.md` names a symbol that exists in
//!   `crates/alacer-macro/src/lib.rs`;
//! - **every UI case maps to a documented class** — the table in ADR-0198
//!   names each `tests/ui` and `tests/ui_widget` case, and each pinned
//!   `.stderr` still carries that class's diagnostic;
//! - **every suggestion is in its vocabulary** — the element mirror equals
//!   the default registry's registrations, the reserved props are the
//!   parser's own, the derive's role words are `Role::name`'s, and no
//!   `did you mean` in any pinned stderr names a word outside them.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

const MACRO_SOURCE: &str = "crates/alacer-macro/src/lib.rs";
const GRAMMAR_DOC: &str = "docs/production/rsx-grammar.md";
const ADR: &str = "docs/adr/ADR-0198-m189-scope.md";
const WIDGET_REGISTRY: &str = "crates/alacer-widgets/src/registry.rs";
const CORE_WIDGET: &str = "crates/alacer-core/src/widget.rs";
const CUSTOM_WIDGETS_DOC: &str = "docs/production/custom-widgets.md";

fn workspace_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .expect("the workspace root resolves from the testing crate")
}

fn read(relative: &str) -> String {
    let path = workspace_root().join(relative);
    fs::read_to_string(&path)
        .unwrap_or_else(|error| panic!("{} is readable: {error}", path.display()))
}

/// Every `.rs` stem in a directory.
fn case_stems(relative: &str) -> BTreeSet<String> {
    let dir = workspace_root().join(relative);
    fs::read_dir(&dir)
        .unwrap_or_else(|error| panic!("{} is readable: {error}", dir.display()))
        .map(|entry| entry.expect("a readable directory entry").path())
        .filter(|path| path.extension().is_some_and(|extension| extension == "rs"))
        .map(|path| {
            path.file_stem()
                .expect("a file with an extension has a stem")
                .to_string_lossy()
                .into_owned()
        })
        .collect()
}

/// The quoted words of the first array literal declared after `marker`.
fn array_words(source: &str, marker: &str) -> Vec<String> {
    let start = source
        .find(marker)
        .unwrap_or_else(|| panic!("the source declares {marker}"));
    let rest = &source[start..];
    let open = rest.find("= &[").expect("the declaration is an array") + "= ".len();
    let close = rest[open..].find(']').expect("the array literal closes");
    rest[open..open + close]
        .split('"')
        .skip(1)
        .step_by(2)
        .map(str::to_owned)
        .collect()
}

/// One row of ADR-0198's class table: `| Class | case | diagnostic | ... |`.
struct ClassRow {
    class: String,
    case: String,
    diagnostic: String,
}

fn class_rows() -> Vec<ClassRow> {
    read(ADR)
        .lines()
        .filter(|line| line.starts_with("| RSX-") || line.starts_with("| WIDGET-"))
        .map(|line| {
            let cells: Vec<&str> = line.split('|').map(str::trim).collect();
            assert!(
                cells.len() >= 4,
                "a class row names class, case and diagnostic: {line}"
            );
            ClassRow {
                class: cells[1].to_owned(),
                case: cells[2].to_owned(),
                diagnostic: cells[3].to_owned(),
            }
        })
        .collect()
}

#[test]
fn the_grammar_document_names_only_real_parser_symbols() {
    let doc = read(GRAMMAR_DOC);
    let section = doc
        .split("### Production → parser")
        .nth(1)
        .expect("the grammar document has the production table")
        .split("## ")
        .next()
        .expect("the table ends before the next section");
    let mut rows = 0;
    let source = read(MACRO_SOURCE);
    for line in section.lines().filter(|line| line.starts_with("| `")) {
        let cells: Vec<&str> = line.split('|').map(str::trim).collect();
        let production = cells[1].trim_matches('`');
        let symbol = cells[2].trim_matches('`');
        assert!(
            source.contains(symbol),
            "production `{production}` names `{symbol}`, which the parser declares"
        );
        rows += 1;
    }
    assert!(
        rows >= 10,
        "the production table covers the grammar, found {rows} rows"
    );
    // The productions themselves are documented, not just their symbols.
    for production in [
        "rsx", "root", "body", "item", "element", "for_item", "if_chain",
    ] {
        assert!(
            doc.contains(&format!("{production} ")),
            "the EBNF defines `{production}`"
        );
    }
}

#[test]
fn every_ui_case_maps_to_a_documented_class() {
    let rows = class_rows();
    assert!(!rows.is_empty(), "the ADR documents the class table");

    let documented: BTreeSet<&str> = rows.iter().map(|row| row.case.as_str()).collect();
    assert_eq!(
        documented.len(),
        rows.len(),
        "the class table names each case once"
    );

    let mut present = case_stems("crates/alacer-macro/tests/ui");
    present.extend(case_stems("crates/alacer-macro/tests/ui_widget"));
    let present_refs: BTreeSet<&str> = present.iter().map(String::as_str).collect();
    assert_eq!(
        present_refs, documented,
        "every UI case is documented and every documented case exists"
    );

    for row in &rows {
        let directory = if row.case.starts_with("widget_") {
            "crates/alacer-macro/tests/ui_widget"
        } else {
            "crates/alacer-macro/tests/ui"
        };
        let stderr = read(&format!("{directory}/{}.stderr", row.case));
        assert!(
            stderr.contains(&row.diagnostic),
            "{} still emits the {} diagnostic {:?}; got:\n{stderr}",
            row.case,
            row.class,
            row.diagnostic
        );
    }
}

#[test]
fn the_element_mirror_is_the_default_registry() {
    let macro_source = read(MACRO_SOURCE);
    let mirrored: BTreeSet<String> = array_words(&macro_source, "const ELEMENT_NAMES")
        .into_iter()
        .collect();
    let registered: BTreeSet<String> = read(WIDGET_REGISTRY)
        .lines()
        .filter_map(|line| {
            let rest = line.trim().strip_prefix("registry.register(\"")?;
            Some(rest.split('"').next()?.to_owned())
        })
        .collect();
    assert!(!registered.is_empty(), "the registry registers elements");
    assert_eq!(
        mirrored, registered,
        "the suggestion mirror is exactly the default registry's element set"
    );

    let reserved: BTreeSet<String> = array_words(&macro_source, "const RESERVED_PROPS")
        .into_iter()
        .collect();
    assert_eq!(
        reserved,
        ["key", "text"].map(str::to_owned).into_iter().collect(),
        "the reserved props are rsx!'s own"
    );
    assert!(
        macro_source.contains("name == \"key\""),
        "the parser handles the reserved `key` prop"
    );
    assert!(
        macro_source.contains("ident == \"text\""),
        "the parser handles the reserved `text` prop"
    );
}

#[test]
fn the_role_vocabulary_is_role_names_own() {
    let macro_source = read(MACRO_SOURCE);
    let pairs = array_words(&macro_source, "const ROLE_WORDS");
    assert_eq!(pairs.len() % 2, 0, "ROLE_WORDS is (word, variant) pairs");
    let core = read(CORE_WIDGET);
    for pair in pairs.chunks(2) {
        let (word, variant) = (&pair[0], &pair[1]);
        assert!(
            core.contains(&format!("Self::{variant} => \"{word}\"")),
            "`{word}` is `Role::{variant}`'s own name in alacer-core"
        );
    }

    let attributes = array_words(&macro_source, "const WIDGET_ATTRIBUTES");
    let contract = read(CUSTOM_WIDGETS_DOC);
    for attribute in attributes {
        assert!(
            contract.contains(&attribute),
            "the derive entry `{attribute}` is documented in {CUSTOM_WIDGETS_DOC}"
        );
    }

    assert!(
        macro_source.contains("const MAX_SUGGESTION_DISTANCE: usize = 2;"),
        "the did-you-mean ceiling is edit distance 2"
    );
    assert!(
        macro_source.contains("fn did_you_mean"),
        "the suggestion measure is one named function"
    );
}

#[test]
fn no_suggestion_names_a_word_outside_the_vocabulary() {
    let macro_source = read(MACRO_SOURCE);
    let mut vocabulary: BTreeSet<String> = array_words(&macro_source, "const ELEMENT_NAMES")
        .into_iter()
        .collect();
    vocabulary.extend(array_words(&macro_source, "const RESERVED_PROPS"));
    vocabulary.extend(array_words(&macro_source, "const ROLE_WORDS"));
    vocabulary.extend(array_words(&macro_source, "const WIDGET_ATTRIBUTES"));
    vocabulary.insert("from_children".to_owned());

    let mut suggestions = 0;
    for directory in [
        "crates/alacer-macro/tests/ui",
        "crates/alacer-macro/tests/ui_widget",
    ] {
        let dir = workspace_root().join(directory);
        for entry in fs::read_dir(&dir).expect("the corpus is readable") {
            let path = entry.expect("a readable entry").path();
            if path
                .extension()
                .is_none_or(|extension| extension != "stderr")
            {
                continue;
            }
            let stderr = fs::read_to_string(&path).expect("the stderr is readable");
            let mut rest = stderr.as_str();
            while let Some(at) = rest.find("did you mean `") {
                let after = &rest[at + "did you mean `".len()..];
                let end = after.find('`').expect("the suggestion closes its backtick");
                let suggestion = &after[..end];
                let word = suggestion
                    .split([' ', ':', '{'])
                    .next()
                    .expect("a suggestion has a first word");
                assert!(
                    vocabulary.contains(word),
                    "{} suggests `{suggestion}`, whose `{word}` is in the vocabulary",
                    path.display()
                );
                suggestions += 1;
                rest = &after[end..];
            }
        }
    }
    assert!(
        suggestions >= 4,
        "the corpus pins suggestions for the new classes, found {suggestions}"
    );
}

#[test]
fn the_unmatched_close_brace_is_a_pinned_class_not_a_hang() {
    let source = read(MACRO_SOURCE);
    assert!(
        source.contains("strip_prefix('}')"),
        "interpolate consumes a lone `}}` instead of stalling"
    );
    let case = read("crates/alacer-macro/tests/ui/rsx_text_unmatched_brace_close.rs");
    assert!(
        case.contains("\"a } b\""),
        "the case is the shape that used to hang: {case}"
    );
    let stderr = read("crates/alacer-macro/tests/ui/rsx_text_unmatched_brace_close.stderr");
    assert!(
        stderr.contains("unmatched `}`"),
        "the case pins RSX-TEXT-04: {stderr}"
    );
}
