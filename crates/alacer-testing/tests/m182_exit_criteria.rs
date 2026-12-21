#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]
//! M182 exit-criteria integration tests (ADR-0188): the seal's two halves
//! stay in step with their records.
//!
//! The M182 sweep is a classification, not a blanket: every public enum,
//! public struct with public fields, and public trait in `alacer-core`,
//! `alacer-view` and `alacer-platform` gets a decision
//! (`non_exhaustive`, `keep`, `sealed`, `keep-open`) and a reason in the
//! ADR's table. A table nobody checks rots the moment a variant is added,
//! so this suite makes it executable:
//!
//! - **the table matches the source** — every listed type exists, and it
//!   carries exactly the attribute the table claims (`#[non_exhaustive]`
//!   present or absent, `sealed::Sealed` in a trait's bounds or not);
//! - **the table is complete** — the set of listed types is the set the
//!   source declares (no unclassified public enum/struct/trait);
//! - **the UI corpus is paired and documented** — every compile-fail case
//!   has its reviewed `.stderr`, the corpus is exactly the ADR's refusal
//!   classes, and each pinned stderr carries the diagnostic it promises.
//!
//! The compile-fail cases themselves run in `tests/m182_ui.rs` (trybuild);
//! this suite is the headless half that keeps the corpus honest.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

const ADR: &str = "docs/adr/ADR-0188-m182-scope.md";
const CRATES: &[&str] = &["alacer-core", "alacer-view", "alacer-platform"];
const UI_DIR: &str = "crates/alacer-testing/tests/ui_m182";
const UI_RUNNER: &str = "crates/alacer-testing/tests/m182_ui.rs";

/// The documented refusal classes: `(class id, UI case stem, diagnostic)`.
///
/// One row per distinct refusal the seal promises. The stem names
/// `tests/ui_m182/<stem>.rs` and its pinned `.stderr`; the diagnostic is
/// the rustc code the case must fail with.
const REFUSAL_CLASSES: &[(&str, &str, &str)] = &[
    ("SEAL-01", "sealed_trait_impl", "E0277"),
    ("NONEX-01", "non_exhaustive_match", "E0004"),
];

fn workspace_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .expect("the workspace root resolves from the testing crate")
}

fn adr() -> String {
    let path = workspace_root().join(ADR);
    fs::read_to_string(&path)
        .unwrap_or_else(|error| panic!("{} is readable: {error}", path.display()))
}

/// One row of the ADR's decision table.
struct Row {
    name: String,
    kind: String,
    decision: String,
}

/// The ADR's decision table: every line of the form
/// `| Type | kind | decision | reason |`.
fn table_rows(text: &str) -> Vec<Row> {
    text.lines()
        .filter(|line| line.starts_with("| `"))
        .map(|line| {
            let cells: Vec<&str> = line.split('|').map(str::trim).collect();
            assert!(cells.len() >= 4, "a decision row has four cells: {line}");
            Row {
                name: cells[1].trim_matches('`').to_owned(),
                kind: cells[2].to_owned(),
                decision: cells[3].to_owned(),
            }
        })
        .collect()
}

/// What the source says about one public type.
struct Declared {
    kind: &'static str,
    non_exhaustive: bool,
    sealed: bool,
}

fn rust_files(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(dir).expect("the crate source directory is readable") {
        let path = entry.expect("a directory entry").path();
        if path.is_dir() {
            rust_files(&path, out);
        } else if path.extension().is_some_and(|ext| ext == "rs") {
            out.push(path);
        }
    }
}

/// Index every public enum, public struct with public fields, and public
/// trait in the three crates by name, with the attribute the source carries.
fn source_index(root: &Path) -> BTreeMap<String, Declared> {
    let mut files = Vec::new();
    for krate in CRATES {
        rust_files(&root.join("crates").join(krate).join("src"), &mut files);
    }
    let mut index = BTreeMap::new();
    for file in files {
        let text = fs::read_to_string(&file).expect("a source file is readable");
        let lines: Vec<&str> = text.lines().collect();
        for (i, line) in lines.iter().enumerate() {
            let trimmed = line.trim_start();
            let (kind, rest) = if let Some(rest) = trimmed.strip_prefix("pub enum ") {
                ("enum", rest)
            } else if let Some(rest) = trimmed.strip_prefix("pub struct ") {
                ("struct", rest)
            } else if let Some(rest) = trimmed.strip_prefix("pub trait ") {
                ("trait", rest)
            } else {
                continue;
            };
            let name: String = rest
                .chars()
                .take_while(|c| c.is_alphanumeric() || *c == '_')
                .collect();
            // The seal's own private marker is the mechanism, not surface.
            if name == "Sealed" {
                continue;
            }

            // The attribute block above the item (docs, derives, our attribute).
            let mut non_exhaustive = false;
            let mut j = i;
            while j > 0 {
                let prev = lines[j - 1].trim();
                if prev.starts_with("///") || prev.starts_with("//") || prev.starts_with("#[") {
                    non_exhaustive |= prev.contains("non_exhaustive");
                    j -= 1;
                } else {
                    break;
                }
            }
            let sealed = kind == "trait" && line.contains("sealed::Sealed");

            // A struct counts only when it exposes a named public field.
            let mut has_public_field = false;
            if kind == "struct" {
                let mut depth = 0i32;
                for (k, code) in lines.iter().enumerate().skip(i) {
                    let code = code.split("//").next().unwrap_or("");
                    if k > i && depth == 1 {
                        let field = code.trim_start();
                        if field.starts_with("pub ") && field.contains(':') {
                            has_public_field = true;
                        }
                    }
                    depth += i32::try_from(code.matches('{').count()).unwrap_or(0)
                        - i32::try_from(code.matches('}').count()).unwrap_or(0);
                    if k > i && depth <= 0 {
                        break;
                    }
                }
            }
            if kind == "struct" && !has_public_field {
                continue;
            }

            let previous = index.insert(
                name.clone(),
                Declared {
                    kind,
                    non_exhaustive,
                    sealed,
                },
            );
            assert!(
                previous.is_none(),
                "{name} is declared once across the three crates"
            );
        }
    }
    index
}

#[test]
fn m182_the_decision_table_matches_the_source() {
    let text = adr();
    let rows = table_rows(&text);
    assert!(!rows.is_empty(), "the ADR carries a decision table");
    let index = source_index(&workspace_root());

    for row in &rows {
        let declared = index
            .get(&row.name)
            .unwrap_or_else(|| panic!("{} is a source type", row.name));
        assert_eq!(
            declared.kind, row.kind,
            "{} is listed as its real kind",
            row.name
        );
        match row.decision.as_str() {
            "non_exhaustive" => assert!(
                declared.non_exhaustive,
                "{} is listed non_exhaustive and carries #[non_exhaustive]",
                row.name
            ),
            "keep-exhaustive" | "keep" => assert!(
                !declared.non_exhaustive,
                "{} is listed {} and carries no #[non_exhaustive]",
                row.name, row.decision
            ),
            "sealed" => assert!(
                declared.sealed,
                "{} is listed sealed and its declaration carries sealed::Sealed",
                row.name
            ),
            "keep-open" => assert!(
                !declared.sealed,
                "{} is listed keep-open and its declaration carries no seal",
                row.name
            ),
            other => panic!("{} names an unknown decision `{other}`", row.name),
        }
    }
}

#[test]
fn m182_the_table_classifies_every_public_type() {
    let text = adr();
    let listed: BTreeSet<String> = table_rows(&text).into_iter().map(|row| row.name).collect();
    let declared: BTreeSet<String> = source_index(&workspace_root()).into_keys().collect();
    let unclassified: Vec<&String> = declared.difference(&listed).collect();
    let phantom: Vec<&String> = listed.difference(&declared).collect();
    assert!(
        unclassified.is_empty(),
        "every public enum/struct/trait is classified; missing: {unclassified:?}"
    );
    assert!(
        phantom.is_empty(),
        "every table row names a real type; phantom: {phantom:?}"
    );
}

#[test]
fn m182_the_ui_corpus_is_exactly_the_documented_refusal_classes() {
    let root = workspace_root();
    let dir = root.join(UI_DIR);
    assert!(dir.is_dir(), "the UI corpus exists at {}", dir.display());

    let mut cases = BTreeSet::new();
    let mut expectations = BTreeSet::new();
    for entry in fs::read_dir(&dir).expect("the UI corpus is readable") {
        let path = entry.expect("a corpus entry").path();
        let stem = path
            .file_stem()
            .expect("a corpus file has a stem")
            .to_string_lossy()
            .into_owned();
        match path.extension().and_then(|ext| ext.to_str()) {
            Some("rs") => {
                cases.insert(stem);
            }
            Some("stderr") => {
                expectations.insert(stem);
            }
            _ => {}
        }
    }

    assert_eq!(
        cases, expectations,
        "every UI case is paired with its reviewed .stderr"
    );
    let documented: BTreeSet<String> = REFUSAL_CLASSES
        .iter()
        .map(|(_, stem, _)| (*stem).to_owned())
        .collect();
    assert_eq!(
        cases, documented,
        "the corpus is exactly the ADR's refusal classes: no orphan case, no undocumented class"
    );

    let text = adr();
    let runner = fs::read_to_string(root.join(UI_RUNNER)).expect("the UI runner is readable");
    assert!(
        runner.contains("compile_fail(\"tests/ui_m182/*.rs\")"),
        "the runner compiles the corpus in compile-fail mode"
    );
    for (class, stem, diagnostic) in REFUSAL_CLASSES {
        assert!(
            text.contains(stem),
            "the ADR documents case {stem} ({class})"
        );
        let stderr = fs::read_to_string(dir.join(format!("{stem}.stderr")))
            .expect("the pinned stderr is readable");
        assert!(
            stderr.contains(diagnostic),
            "case {stem} fails with {diagnostic}: {}",
            stderr.lines().next().unwrap_or("")
        );
    }
}
