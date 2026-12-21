#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]
//! M183 exit-criteria integration tests (ADR-0196): the curated prelude and
//! the audited root.
//!
//! The facade's two globs were the leak: `alacer::prelude` mirrored core's
//! whole prelude and the crate root mirrored it again, so every name core's
//! prelude gained appeared twice without a decision. This suite makes the
//! curation executable:
//!
//! - **no glob** - the prelude and the root write every re-export out;
//! - **alacer-owned** - every `pub use` path starts with `crate::` or
//!   `alacer_`, so no adopted crate (`reactive_graph`, `taffy`, `accesskit`,
//!   `winit`, …) is re-exported through the facade;
//! - **documented = source** - the ADR's tables carry one row per name and
//!   the `keep` rows are exactly the prelude source;
//! - **usable** - the facade's compile probe
//!   (`crates/alacer/tests/prelude_compiles.rs`) names every prelude item
//!   once, and this suite keeps it in step with the prelude source;
//! - **the counter example still builds** - it imports the prelude and is
//!   compiled by `cargo check -p alacer --examples` in CI.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

const FACADE: &str = "crates/alacer/src/lib.rs";
const ADR: &str = "docs/adr/ADR-0196-m183-scope.md";
const COUNTER: &str = "crates/alacer/examples/counter_view.rs";
const PROBE: &str = "crates/alacer/tests/prelude_compiles.rs";

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .expect("the workspace root resolves from the testing crate")
}

fn read(rel: &str) -> String {
    let path = repo_root().join(rel);
    fs::read_to_string(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()))
}

/// One parsed `pub use` statement.
#[derive(Debug)]
struct UseStmt {
    /// The re-exported path, with the `::{…}` tail removed.
    path: String,
    /// The names the statement brings in.
    names: Vec<String>,
    /// Whether a `#[deprecated]` attribute immediately precedes it.
    deprecated: bool,
}

/// Parses every `pub use` statement in `source`, in order.
///
/// The workspace writes them in the plain forms this understands:
/// `pub use path::Name;` and `pub use path::{A, B, C};` (multi-line allowed,
/// no nested braces, no `as` aliases).
fn use_statements(source: &str) -> Vec<UseStmt> {
    let mut statements = Vec::new();
    let mut cursor = 0;
    while let Some(offset) = source[cursor..].find("pub use ") {
        let start = cursor + offset;
        let body_start = start + "pub use ".len();
        let bytes = source.as_bytes();
        let mut index = body_start;
        let mut depth = 0_u32;
        while index < bytes.len() {
            match bytes[index] {
                b'{' => depth += 1,
                b'}' => depth = depth.saturating_sub(1),
                b';' if depth == 0 => break,
                _ => {}
            }
            index += 1;
        }
        let body = &source[body_start..index];
        let before = &source[..start];
        let last_deprecated = before.rfind("#[deprecated");
        let last_end = before.rfind(';');
        let deprecated = match (last_deprecated, last_end) {
            (Some(attribute), Some(end)) => attribute > end,
            (Some(_), None) => true,
            (None, _) => false,
        };
        let (path, names) = if let Some(open) = body.find('{') {
            let close = body.rfind('}').expect("a brace group closes");
            let path = body[..open].trim().trim_end_matches(':').to_string();
            let names = body[open + 1..close]
                .split(',')
                .map(str::trim)
                .filter(|name| !name.is_empty())
                .map(ToOwned::to_owned)
                .collect();
            (path, names)
        } else {
            let trimmed = body.trim();
            // `pub use alacer_a11y as a11y;` renames; the path is the half
            // before `as`, and a single-segment path has no `::` at all.
            let (path_and_name, alias) = match trimmed.split_once(" as ") {
                Some((path, alias)) => (path.trim(), Some(alias.trim())),
                None => (trimmed, None),
            };
            let (path, name) = match path_and_name.rsplit_once("::") {
                Some((path, name)) => (path, name),
                None => (path_and_name, alias.unwrap_or(path_and_name)),
            };
            (path.to_string(), vec![name.to_string()])
        };
        statements.push(UseStmt {
            path,
            names,
            deprecated,
        });
        cursor = index + 1;
    }
    statements
}

/// The `alacer::prelude` module's body, brace-matched.
fn prelude_body(source: &str) -> &str {
    let start = source
        .find("pub mod prelude {")
        .expect("the facade declares the prelude");
    let open = source[start..].find('{').expect("the module opens") + start;
    let bytes = source.as_bytes();
    let mut depth = 0_u32;
    let mut index = open;
    while index < bytes.len() {
        match bytes[index] {
            b'{' => depth += 1,
            b'}' => {
                depth -= 1;
                if depth == 0 {
                    return &source[open + 1..index];
                }
            }
            _ => {}
        }
        index += 1;
    }
    panic!("the prelude module closes")
}

/// One row of the ADR's decision tables: `(scope, item, decision)`.
fn documented_rows(adr: &str) -> Vec<(String, String, String)> {
    let mut rows = Vec::new();
    for line in adr.lines() {
        let line = line.trim();
        if !line.starts_with('|') {
            continue;
        }
        let cells: Vec<&str> = line.trim_matches('|').split('|').map(str::trim).collect();
        if cells.len() < 3 {
            continue;
        }
        let scope = cells[0].trim_matches('`');
        let item = cells[1].trim_matches('`');
        let decision = cells[2];
        if scope == "prelude" || scope == "root" {
            rows.push((scope.to_string(), item.to_string(), decision.to_string()));
        }
    }
    rows
}

fn prelude_names(source: &str) -> BTreeSet<String> {
    use_statements(prelude_body(source))
        .into_iter()
        .flat_map(|statement| statement.names)
        .collect()
}

#[test]
fn m183_neither_the_prelude_nor_the_root_globs() {
    let source = read(FACADE);
    let statements = use_statements(&source);
    assert!(!statements.is_empty(), "the facade re-exports something");
    for statement in statements {
        assert!(
            !statement.path.contains('*'),
            "{} still globs its path",
            statement.path
        );
        for name in statement.names {
            assert_ne!(name, "*", "{} still globs its names", statement.path);
            assert!(
                !name.contains('*'),
                "{} re-exports the glob name {name}",
                statement.path
            );
        }
    }
}

#[test]
fn m183_every_reexport_resolves_to_an_alacer_crate() {
    let source = read(FACADE);
    for statement in use_statements(&source) {
        assert!(
            statement.path == "crate"
                || statement.path.starts_with("crate::")
                || statement.path.starts_with("alacer_"),
            "{} is not an alacer-owned path (adopted-core leak)",
            statement.path
        );
    }
}

#[test]
fn m183_the_documented_prelude_matches_the_source() {
    let rows = documented_rows(&read(ADR));
    let mut documented = BTreeSet::new();
    for (scope, item, decision) in rows {
        if scope == "prelude" && decision == "keep" {
            assert!(
                documented.insert(item.clone()),
                "`{item}` is documented twice"
            );
        }
    }
    let source = prelude_names(&read(FACADE));
    assert_eq!(
        source, documented,
        "the prelude source and the ADR's keep rows disagree"
    );
}

#[test]
fn m183_the_root_decisions_match_the_source() {
    let source = read(FACADE);
    let mut root = BTreeMap::new();
    for statement in use_statements(&source) {
        if statement.path.starts_with("alacer_core::prelude") {
            for name in statement.names {
                let previous = root.insert(name.clone(), statement.deprecated);
                assert_eq!(previous, None, "`{name}` is re-exported twice at the root");
            }
        }
    }

    let rows = documented_rows(&read(ADR));
    let mut documented = BTreeMap::new();
    for (scope, item, decision) in rows {
        if scope == "root" {
            assert!(
                matches!(decision.as_str(), "keep" | "deprecate"),
                "`{item}` carries the unknown decision `{decision}`"
            );
            let previous = documented.insert(item.clone(), decision == "deprecate");
            assert_eq!(previous, None, "`{item}` is documented twice at the root");
        }
    }

    assert_eq!(
        root.keys().collect::<Vec<_>>(),
        documented.keys().collect::<Vec<_>>()
    );
    for (name, deprecated) in &documented {
        assert_eq!(
            root.get(name),
            Some(deprecated),
            "`{name}`: the source and the ADR disagree on deprecation"
        );
    }
}

#[test]
fn m183_the_counter_example_still_builds_on_the_prelude() {
    let counter = read(COUNTER);
    assert!(counter.contains("use alacer::prelude::*;"));
    assert!(counter.contains("rsx!"));
    assert!(counter.contains("ViewNode"));
    // The compile itself is CI's `cargo check -p alacer --examples`.
}

#[test]
fn m183_every_prelude_item_appears_in_the_compile_probe() {
    let source = read(FACADE);
    let names = prelude_names(&source);
    // The probe lives in the facade's own tests: `alacer-testing` sits below
    // `alacer` in the DAG and cannot import it.
    let probe = read(PROBE);
    for name in names {
        let appears = probe
            .split(|character: char| !character.is_alphanumeric() && character != '_')
            .any(|token| token == name);
        assert!(
            appears,
            "the prelude carries `{name}` but the compile probe never names it"
        );
    }
}
