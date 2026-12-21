#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]
//! M217 exit-criteria integration tests (ADR-0231): macOS runs the full
//! headless suite, and the record proves it.
//!
//! The macOS CI job used to be a smoke build. This suite pins the record
//! that replaced it: every test binary of the full-workspace run is listed
//! with its counts, the summary agrees with the table, failing binaries are
//! named in the triage section (or the section says none), every remaining
//! gap carries a label and a reason, and the CI job in the record really
//! runs the same commands as Linux.

use std::fs;
use std::path::{Path, PathBuf};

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

/// One row of the per-binary table: crate, target, passed, failed, ignored.
struct Row {
    crate_name: String,
    target: String,
    passed: u32,
    failed: u32,
    ignored: u32,
}

fn table_rows(doc: &str) -> Vec<Row> {
    doc.lines()
        .filter_map(|line| {
            let cells: Vec<&str> = line.split('|').map(str::trim).collect();
            // A row is `| n | crate | target | p | f | i |`; the header and
            // separator have a non-numeric first cell.
            if cells.len() != 8 || cells[1].parse::<u32>().is_err() {
                return None;
            }
            Some(Row {
                crate_name: cells[2].trim_matches('`').to_owned(),
                target: cells[3].trim_matches('`').to_owned(),
                passed: cells[4].parse().ok()?,
                failed: cells[5].parse().ok()?,
                ignored: cells[6].parse().ok()?,
            })
        })
        .collect()
}

/// The body of a `## <heading>` section, up to the next `## ` heading.
fn section<'a>(doc: &'a str, heading: &str) -> &'a str {
    let marker = format!("## {heading}");
    let start = doc
        .find(&marker)
        .unwrap_or_else(|| panic!("the record has a `{marker}` section"))
        + marker.len();
    let rest = &doc[start..];
    match rest.find("\n## ") {
        Some(end) => &rest[..end],
        None => rest,
    }
}

#[test]
fn the_record_exists_and_states_the_recorded_run() {
    let doc = read("docs/production/macos-ci.md");
    assert!(
        doc.contains("cargo test --workspace --all-features --no-fail-fast"),
        "the record names the exact command that ran"
    );
    assert!(
        doc.contains("M217") && doc.contains("ADR-0231"),
        "the record is M217's and points at its scope ADR"
    );
    assert!(
        doc.contains("macOS") && doc.contains("Apple Silicon"),
        "the record names the host the evidence came from"
    );
}

#[test]
fn every_test_binary_is_listed_and_the_totals_agree() {
    let doc = read("docs/production/macos-ci.md");
    let rows = table_rows(&doc);
    assert!(
        rows.len() > 200,
        "the table is the whole run, not a sample ({} rows)",
        rows.len()
    );
    assert!(
        doc.contains(&format!("{} test targets", rows.len())),
        "the summary states the same target count as the table ({})",
        rows.len()
    );
    let passed: u32 = rows.iter().map(|row| row.passed).sum();
    let failed: u32 = rows.iter().map(|row| row.failed).sum();
    let ignored: u32 = rows.iter().map(|row| row.ignored).sum();
    assert!(
        doc.contains(&format!("{passed} passed")),
        "the summary's passed count is the table's ({passed})"
    );
    assert!(
        doc.contains(&format!("{failed} failed")),
        "the summary's failed count is the table's ({failed})"
    );
    assert!(
        doc.contains(&format!("{ignored} ignored")),
        "the summary's ignored count is the table's ({ignored})"
    );
    assert!(
        rows.iter()
            .all(|row| !row.crate_name.is_empty() && !row.target.is_empty()),
        "every row names its crate and target"
    );
    assert!(
        rows.iter().any(|row| row.target == "lib unittests")
            && rows.iter().any(|row| row.target.starts_with("doc-tests")),
        "the listing covers lib unittests and doctests, not just integration files"
    );
}

#[test]
fn the_triaged_failures_are_named_or_none() {
    let doc = read("docs/production/macos-ci.md");
    let triage = section(&doc, "Triaged failures");
    let entries: Vec<&str> = triage
        .lines()
        .filter_map(|line| line.trim().strip_prefix("- "))
        .collect();
    assert!(
        !entries.is_empty(),
        "the triage section says none or names each failing binary"
    );
    let none = entries.contains(&"none");
    if none {
        assert_eq!(entries.len(), 1, "`none` stands alone");
        let failed = table_rows(&doc).iter().filter(|row| row.failed > 0).count();
        assert_eq!(failed, 0, "`none` is only true when no binary failed");
    } else {
        for entry in entries {
            assert!(
                entry.contains('`') && entry.contains(": "),
                "a triaged failure names the binary and a reason: {entry}"
            );
        }
    }
    for row in table_rows(&doc).iter().filter(|row| row.failed > 0) {
        assert!(
            triage.contains(&row.target),
            "{} failed and is not triaged",
            row.target
        );
    }
}

#[test]
fn every_remaining_gap_is_labelled_with_a_reason() {
    let doc = read("docs/production/macos-ci.md");
    let gaps = section(&doc, "Remaining gaps");
    let bullets: Vec<&str> = gaps
        .lines()
        .filter_map(|line| line.trim().strip_prefix("- "))
        .collect();
    assert!(!bullets.is_empty(), "the record names its remaining gaps");
    for bullet in &bullets {
        let rest = bullet
            .strip_prefix('`')
            .unwrap_or_else(|| panic!("gap is labelled with a bracketed code: {bullet}"));
        let (label, rest) = rest
            .split_once('`')
            .unwrap_or_else(|| panic!("gap label is closed: {bullet}"));
        assert!(
            label.starts_with('[') && label.ends_with(']'),
            "gap label is bracketed: {bullet}"
        );
        assert!(
            matches!(
                label,
                "[H]" | "[HW]" | "[UNVERIFIED]" | "[UNMEASURED]" | "[CI]"
            ),
            "gap label is one of the evidence codes: {label}"
        );
        assert!(
            rest.contains(": ")
                && rest
                    .split_once(": ")
                    .is_some_and(|(_, why)| !why.trim().is_empty()),
            "gap has a reason after its label: {bullet}"
        );
    }
}

#[test]
fn the_ci_job_runs_the_full_suite_like_linux() {
    let doc = read("docs/production/macos-ci.md");
    let ci = section(&doc, "The CI job");
    let start = ci
        .find("```yaml")
        .expect("the record carries the job as a yaml fence")
        + "```yaml".len();
    let end = ci[start..].find("```").expect("the yaml fence is closed") + start;
    let job = &ci[start..end];
    assert!(
        job.contains("runs-on: macos-latest"),
        "the job runs on the macOS runner"
    );
    assert!(
        job.contains("cargo test --workspace --all-features"),
        "the job runs the full workspace suite, not a crate list"
    );
    assert!(
        job.contains("cargo test --workspace --doc"),
        "the job runs the doctests too"
    );
    assert!(
        !job.contains("-p alacer-core -p"),
        "the job no longer narrows the suite to display-free crates"
    );
}

#[test]
fn the_scope_adr_exists() {
    let adr = repo_root().join("docs/adr/ADR-0231-m217-scope.md");
    assert!(adr.is_file(), "M217's scope ADR is committed");
}
