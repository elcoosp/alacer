#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]
//! M228 exit-criteria integration tests (ADR-0243): the Windows CI upgrade is
//! a record, not a claimed run.
//!
//! No Windows host was available to this milestone, so the suite pins the
//! honest shape of `docs/production/windows-ci.md` instead of a result: the
//! record exists with a triage table, every row carries a fix or a label, the
//! proposed job names `windows-latest` and the full workspace suite, and no
//! row claims a Windows run was executed. The record read and every path is
//! built with `std::path`, and line endings are normalized, so the suite
//! itself parses the same on a CRLF checkout.

use std::path::{Path, PathBuf};

/// The companion record.
const RECORD: &str = "docs/production/windows-ci.md";
/// This milestone's scope ADR.
const ADR: &str = "docs/adr/ADR-0243-m228-scope.md";
/// The only dispositions a triage row may carry: a label or a fix.
const DISPOSITIONS: &[&str] = &["OK", "GUARDED", "FIXED", "FOLLOW-UP", "UNVERIFIED"];

/// The workspace root, from the testing crate's manifest directory.
fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .expect("the workspace root is reachable from the testing crate")
}

/// Reads a repository file, normalizing CRLF so table and section parsing do
/// not depend on the host's checkout line endings.
fn read(rel: &str) -> String {
    let path = repo_root().join(rel);
    let raw = std::fs::read_to_string(&path)
        .unwrap_or_else(|error| panic!("{}: {error}", path.display()));
    raw.replace("\r\n", "\n")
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

/// One triage row: its number and its disposition token.
struct Row {
    number: u32,
    disposition: String,
}

/// The disposition token of a cell like `` `FOLLOW-UP` — the reason ``.
fn disposition(cell: &str) -> Option<&str> {
    let rest = cell.strip_prefix('`')?;
    let (token, _) = rest.split_once('`')?;
    Some(token)
}

/// Every numbered row of the triage table (`# | area | what | behaviour | disposition`).
fn triage_rows(doc: &str) -> Vec<Row> {
    section(doc, "Triage")
        .lines()
        .filter_map(|line| {
            let cells: Vec<&str> = line
                .trim()
                .trim_start_matches('|')
                .trim_end_matches('|')
                .split('|')
                .map(str::trim)
                .collect();
            if cells.len() != 5 {
                return None;
            }
            let number = cells[0].parse::<u32>().ok()?;
            let disposition = disposition(cells[4])?;
            Some(Row {
                number,
                disposition: disposition.to_owned(),
            })
        })
        .collect()
}

#[test]
fn the_record_exists_with_the_triage_table() {
    let doc = read(RECORD);
    assert!(
        doc.contains("M228") && doc.contains("ADR-0243"),
        "the record is M228's and points at its scope ADR"
    );
    assert!(
        doc.contains("windows build (smoke)"),
        "the record quotes the current smoke job it replaces"
    );
    assert!(
        doc.contains("No Windows run was executed"),
        "the record states plainly that no Windows run happened"
    );
    assert!(
        doc.contains("UNVERIFIED until"),
        "the record marks the CI leg unverified until Actions runs it"
    );
    let rows = triage_rows(&doc);
    assert!(
        rows.len() >= 15,
        "the triage covers the suite, not a sample ({} rows)",
        rows.len()
    );
    for (index, row) in rows.iter().enumerate() {
        let expected = u32::try_from(index + 1).expect("a triage index fits u32");
        assert_eq!(
            row.number, expected,
            "the triage rows are numbered in order"
        );
    }
}

#[test]
fn every_row_has_a_fix_or_a_label() {
    for row in triage_rows(&read(RECORD)) {
        assert!(
            DISPOSITIONS.contains(&row.disposition.as_str()),
            "triage row {} carries `{}`, which is neither a label nor a fix",
            row.number,
            row.disposition
        );
    }
}

#[test]
fn the_ci_job_runs_the_full_suite_on_windows() {
    let doc = read(RECORD);
    let ci = section(&doc, "The CI job");
    let start = ci
        .find("```yaml")
        .expect("the record carries the job as a yaml fence")
        + "```yaml".len();
    let end = ci[start..].find("```").expect("the yaml fence is closed") + start;
    let job = &ci[start..end];
    assert!(
        job.contains("runs-on: windows-latest"),
        "the job runs on the Windows runner"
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
fn no_row_claims_a_windows_run() {
    let doc = read(RECORD);
    let claims = [
        "passed on windows",
        "green on windows",
        "ran on windows",
        "executed on windows",
    ];
    for line in section(&doc, "Triage").lines() {
        let lower = line.to_lowercase();
        for claim in claims {
            assert!(
                !lower.contains(claim),
                "a triage row may not claim a Windows result (`{claim}`): {line}"
            );
        }
    }
    for row in triage_rows(&doc) {
        assert!(
            row.disposition != "PASS"
                && row.disposition != "GREEN"
                && row.disposition != "VERIFIED",
            "triage row {} reads as a claimed result, not a label",
            row.number
        );
    }
}

#[test]
fn the_scope_adr_exists() {
    let adr = repo_root().join(ADR);
    assert!(adr.is_file(), "M228's scope ADR is committed");
    let text = read(ADR);
    assert!(
        text.contains("M228") && text.contains("UNVERIFIED"),
        "the ADR scopes M228 and marks what a Windows host alone can decide"
    );
}
