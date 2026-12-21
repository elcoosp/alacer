#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]
//! M188 exit-criteria integration tests (ADR-0193): the Widget extension
//! contract is frozen, and its three records stay in step.
//!
//! The freeze is a promise with three written halves, each checked here:
//!
//! - **the trait's method table** matches the trait's actual declarations
//!   (same methods, same order, same required/defaulted split, every row
//!   frozen at 1.0);
//! - **the derive's attribute surface** is one table in the macro, the
//!   documentation speaks exactly it, and an unknown entry is a pinned
//!   compile-fail case;
//! - **the example** uses every documented attribute, and the examples index
//!   names it.
//!
//! A table nobody checks rots the moment a method or an attribute is added;
//! this suite makes the freeze executable.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

const WIDGET_SOURCE: &str = "crates/alacer-core/src/widget.rs";
const MACRO_SOURCE: &str = "crates/alacer-macro/src/lib.rs";
const CONTRACT_DOC: &str = "docs/production/custom-widgets.md";
const ADR: &str = "docs/adr/ADR-0193-m188-scope.md";
const EXAMPLE: &str = "crates/alacer/examples/derive_widget.rs";
const EXAMPLES_INDEX: &str = "docs/examples.md";
const UI_CASE: &str = "crates/alacer-macro/tests/ui_widget/widget_unknown_attribute.rs";
const UI_STDERR: &str = "crates/alacer-macro/tests/ui_widget/widget_unknown_attribute.stderr";

/// The frozen required set: role and label (the a11y pair) plus the patch
/// hatch.
const REQUIRED: &[&str] = &["role", "label", "as_any_mut"];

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

/// The trait's declared methods, in source order, with whether each is
/// required (a `;` declaration) or defaulted (a `{` body).
fn declared_methods(source: &str) -> Vec<(String, bool)> {
    let lines: Vec<&str> = source.lines().collect();
    let start = lines
        .iter()
        .position(|line| line.starts_with("pub trait Widget"))
        .expect("the Widget trait is declared");
    let mut methods = Vec::new();
    for line in &lines[start..] {
        if line.starts_with('}') {
            break;
        }
        let trimmed = line.trim_start();
        if let Some(rest) = trimmed.strip_prefix("fn ") {
            let name: String = rest
                .chars()
                .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
                .collect();
            let required = trimmed.trim_end().ends_with(';');
            methods.push((name, required));
        }
    }
    methods
}

/// One row of the trait's documented method table.
struct MethodRow {
    name: String,
    kind: String,
    stability: String,
}

/// The trait doc's table: every row shaped like `method | kind | stability`.
fn documented_methods(source: &str) -> Vec<MethodRow> {
    source
        .lines()
        .filter_map(|line| {
            let row = line.strip_prefix("/// | `")?;
            let cells: Vec<&str> = row.split('|').map(str::trim).collect();
            assert!(
                cells.len() >= 3,
                "a method row has three cells after the name: {line}"
            );
            Some(MethodRow {
                name: cells[0].trim_matches('`').to_owned(),
                kind: cells[1].to_owned(),
                stability: cells[2].to_owned(),
            })
        })
        .collect()
}

#[test]
fn the_documented_method_table_matches_the_trait() {
    let source = read(WIDGET_SOURCE);
    let declared = declared_methods(&source);
    let documented = documented_methods(&source);

    let declared_names: Vec<&str> = declared.iter().map(|(name, _)| name.as_str()).collect();
    let documented_names: Vec<&str> = documented.iter().map(|row| row.name.as_str()).collect();
    assert_eq!(
        documented_names, declared_names,
        "the method table lists exactly the trait's methods, in declaration order"
    );

    for (name, required) in &declared {
        let row = documented
            .iter()
            .find(|row| row.name == *name)
            .expect("every declared method has a row");
        let expected = if *required {
            "required"
        } else {
            "defaulted hook - overriding is optional"
        };
        assert_eq!(
            row.kind, expected,
            "`{name}` is documented as it is declared"
        );
        assert_eq!(row.stability, "frozen at 1.0", "`{name}` is frozen at 1.0");
    }

    let required: BTreeSet<&str> = declared
        .iter()
        .filter(|(_, required)| *required)
        .map(|(name, _)| name.as_str())
        .collect();
    let expected: BTreeSet<&str> = REQUIRED.iter().copied().collect();
    assert_eq!(
        required, expected,
        "the required set is role, label and as_any_mut"
    );
}

/// The derive's accepted entries, read from the macro's one table.
fn macro_attributes(source: &str) -> BTreeSet<String> {
    let line = source
        .lines()
        .find(|line| line.contains("const WIDGET_ATTRIBUTES"))
        .expect("the macro declares the attribute surface");
    // The literal is the last `&[` on the line (the type spells one too).
    let start = line.rfind("&[").expect("the table is an array");
    let end = start + line[start..].find(']').expect("the table closes");
    line[start..=end]
        .split('"')
        .skip(1)
        .step_by(2)
        .map(str::to_owned)
        .collect()
}

/// The documented attribute table's keys: the first cell of each `| key | form | ...` row.
fn documented_attributes(doc: &str) -> BTreeSet<String> {
    doc.lines()
        .filter_map(|line| {
            let row = line.strip_prefix("| `")?;
            let name = row.split('`').next()?;
            Some(name.to_owned())
        })
        .collect()
}

#[test]
fn the_derive_attribute_surface_is_frozen_and_documented() {
    let macro_source = read(MACRO_SOURCE);
    let attributes = macro_attributes(&macro_source);
    assert_eq!(
        attributes,
        ["role", "label"]
            .into_iter()
            .map(str::to_owned)
            .collect::<BTreeSet<_>>(),
        "role and label are the whole surface at 1.0"
    );

    let documented = documented_attributes(&read(CONTRACT_DOC));
    assert_eq!(
        documented, attributes,
        "the extension-contract doc documents exactly the macro's surface"
    );

    let case = read(UI_CASE);
    assert!(
        case.contains("#[widget("),
        "the UI case derives a widget: {case}"
    );
    let stderr = read(UI_STDERR);
    assert!(
        stderr.contains("unknown `#[widget]` entry"),
        "the compile-fail case is the unknown-entry refusal: {stderr}"
    );
    for attribute in &attributes {
        assert!(
            stderr.contains(attribute),
            "the refusal names the accepted entry `{attribute}`: {stderr}"
        );
    }
}

#[test]
fn the_example_uses_every_documented_attribute() {
    let example = read(EXAMPLE);
    let attributes = documented_attributes(&read(CONTRACT_DOC));
    for attribute in &attributes {
        assert!(
            example.contains(&format!("{attribute} =")),
            "the derive_widget example uses `{attribute}`"
        );
    }
    assert!(
        example.contains("from_children"),
        "the example shows the label's container form"
    );
    assert!(
        read(EXAMPLES_INDEX).contains("derive_widget"),
        "the examples index links the example"
    );
}

#[test]
fn the_scope_adr_records_both_tables() {
    let adr = read(ADR);
    assert!(adr.contains("frozen"), "the ADR states the freeze: {adr}");
    assert!(
        adr.contains("defaulted hook - overriding is optional"),
        "the ADR records the defaulted-hook rule"
    );
    for attribute in ["`role`", "`label`"] {
        assert!(
            adr.contains(attribute),
            "the ADR records the derive entry {attribute}"
        );
    }
}
