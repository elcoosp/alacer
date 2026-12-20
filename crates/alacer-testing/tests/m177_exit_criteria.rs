#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]
//! M177 exit criteria (§5, ADR-0178): mutation sampling on core
//! mask/flux + the view diff, with every survivor triaged into a test, an
//! equivalence argument, or a fix.
//!
//! Coverage proved the suite *runs* these lines; mutation sampling proves
//! it would *notice* them changing. The lane is deliberately narrow: the
//! three files where a silent mutant is a semantic defect (the mask
//! propagation table, the mask bridge's queues and rings, the keyed diff),
//! judged by the mutated package's own tests, with a documented timeout.
//!
//! The triage log is the deliverable, so it is checked like one: the
//! recorded totals and the survivor table must agree, every survivor must
//! carry one of the three verdicts, and an `equivalent` verdict must carry
//! its argument (a later reader disagrees with the argument, never
//! re-derives the mutant).

use std::fs;
use std::path::{Path, PathBuf};

/// The mutation-sampling configuration (cargo-mutants reads it by default).
const CONFIG: &str = ".cargo/mutants.toml";
/// The committed triage log.
const TRIAGE: &str = "docs/production/mutants.md";
/// The scope decision.
const ADR: &str = "docs/adr/ADR-0178-m177-scope.md";

/// The three sampled files: mask, flux, and the keyed diff.
const SCOPED: [&str; 3] = [
    "crates/alacer-core/src/mask.rs",
    "crates/alacer-core/src/flux.rs",
    "crates/alacer-view/src/lib.rs",
];

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .expect("the workspace root is reachable from the testing crate")
}

fn read(rel: &str) -> String {
    let path = repo_root().join(rel);
    fs::read_to_string(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()))
}

/// Reads `key: value` from the triage log's fenced totals block.
fn total(doc: &str, key: &str) -> usize {
    doc.lines()
        .find_map(|line| line.strip_prefix(&format!("{key}: ")))
        .unwrap_or_else(|| panic!("the triage log records `{key}: <n>`"))
        .trim()
        .parse()
        .unwrap_or_else(|_| panic!("`{key}` is a count"))
}

/// One triaged survivor: the mutant name, its verdict, and the resolution.
struct Row {
    mutant: String,
    verdict: String,
    resolution: String,
}

fn survivor_rows(doc: &str) -> Vec<Row> {
    doc.lines()
        .filter_map(|line| {
            let line = line.trim();
            let rest = line.strip_prefix('|')?;
            let cells: Vec<&str> = rest.split('|').map(str::trim).collect();
            let mutant = cells.first()?.trim_matches('`');
            // The ledger rows are the ones whose first cell is a mutant name.
            if !mutant.contains(".rs:") {
                return None;
            }
            Some(Row {
                mutant: mutant.to_string(),
                verdict: cells.get(1).copied().unwrap_or_default().to_string(),
                resolution: cells.get(2).copied().unwrap_or_default().to_string(),
            })
        })
        .collect()
}

#[test]
fn the_config_scopes_the_three_areas_and_documents_its_timeout() {
    let config = read(CONFIG);
    for file in SCOPED {
        assert!(
            config.contains(file),
            "{CONFIG} scopes {file} into the sample"
        );
    }
    assert!(
        config.contains("examine_globs"),
        "the scope is declared, not implied by the default"
    );
    assert!(
        config.contains("timeout_multiplier") && config.contains("minimum_test_timeout"),
        "the timeout policy is documented in the config (ADR-0178)"
    );
    assert!(
        config.contains("test_workspace = false"),
        "each mutant is judged by the mutated package's own suite"
    );
}

#[test]
fn the_triage_log_lists_every_survivor_from_the_report_with_a_verdict() {
    let doc = read(TRIAGE);

    let generated = total(&doc, "mutants");
    let caught = total(&doc, "caught");
    let unviable = total(&doc, "unviable");
    let survived = total(&doc, "survived");
    let timeout = total(&doc, "timeout");
    assert_eq!(
        caught + unviable + survived + timeout,
        generated,
        "every generated mutant is accounted for exactly once"
    );

    let rows = survivor_rows(&doc);
    assert_eq!(
        rows.len(),
        survived,
        "the survivor table has one row per surviving mutant: {} rows, {survived} survived",
        rows.len()
    );

    for row in &rows {
        assert!(
            ["killed-by-new-test", "equivalent", "unacceptable"].contains(&row.verdict.as_str()),
            "{} carries a known verdict, got `{}`",
            row.mutant,
            row.verdict
        );
        assert!(
            !row.resolution.is_empty(),
            "{} carries a resolution",
            row.mutant
        );
        match row.verdict.as_str() {
            // The verdict must point at the test that now kills it.
            "killed-by-new-test" => assert!(
                row.resolution.contains('`'),
                "{} names the killing test in `backticks`",
                row.mutant
            ),
            // Equivalence is a claim: it must argue, not assert.
            "equivalent" => assert!(
                row.resolution.len() >= 40,
                "{} argues equivalence (>= 40 chars), got `{}`",
                row.mutant,
                row.resolution
            ),
            // A real gap must say what was done about it.
            "unacceptable" => assert!(
                row.resolution.contains('`'),
                "{} records the fix in `backticks`",
                row.mutant
            ),
            _ => unreachable!("the verdict was checked above"),
        }
    }
}

#[test]
fn the_triage_log_records_the_exact_invocation() {
    let doc = read(TRIAGE);
    assert!(
        doc.contains("cargo mutants -p alacer-core -p alacer-view"),
        "the log records the exact invocation the numbers came from"
    );
    assert!(
        doc.contains("cargo-mutants"),
        "the log records the tool whose numbers these are"
    );
    assert!(
        doc.contains(CONFIG),
        "the log points at the configuration it ran under"
    );
}

#[test]
fn the_scope_decision_exists_and_points_at_its_artifacts() {
    let adr = read(ADR);
    assert!(adr.contains("M177"), "the ADR names its milestone");
    assert!(adr.contains("ADR-0178"), "the ADR carries its number");
    assert!(
        adr.contains(CONFIG) && adr.contains(TRIAGE),
        "the ADR points at the config and the triage log"
    );
    for file in SCOPED {
        assert!(adr.contains(file), "the ADR names the sampled file {file}");
    }
}
