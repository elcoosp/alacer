#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]
//! M159 exit-criteria integration tests (§5, G13, ADR-0164): the coverage
//! baseline. The roadmap's G13 gate starts as a recorded baseline and only
//! later becomes a floor (M178 ratchets it up); this suite proves the
//! baseline is honest and machine-readable, not that a floor exists yet.
//!
//! Three things must hold for the baseline to be worth committing:
//!
//! 1. it parses as a table with exactly one row per workspace crate, read
//!    from the workspace manifest's `members` (so a new crate cannot land
//!    without a baseline row, and a stale row cannot outlive a removed
//!    crate);
//! 2. every row carries a numeric line and region percentage in `[0, 100]`
//!    (a malformed or impossible number is a failure, not a warning);
//! 3. the report names the exact command that produced it, so the numbers
//!    can be re-derived instead of trusted.
//!
//! The suite is deliberately headless and cheap: it reads the committed
//! artifacts. The coverage run itself is the CI job's work (and the M159
//! deliverable's recorded command), not a test's.

use std::collections::BTreeSet;
use std::path::PathBuf;

/// The repository root, from this integration test's manifest directory.
fn workspace_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../")
        .canonicalize()
        .expect("workspace root resolves")
}

/// Read a repo-relative file or fail naming the path.
fn read_workspace_file(path: &str) -> String {
    let full = workspace_root().join(path);
    std::fs::read_to_string(&full)
        .unwrap_or_else(|error| panic!("required file {} missing: {error}", full.display()))
}

/// The workspace crate names, in manifest order, from `[workspace] members`
/// in the root `Cargo.toml`. Each member is a `crates/<name>` path; the
/// crate name is its final component.
fn workspace_members() -> Vec<String> {
    let manifest = read_workspace_file("Cargo.toml");
    let mut members = Vec::new();
    let mut inside = false;
    for line in manifest.lines() {
        let line = line.trim();
        if line.starts_with("members") && line.contains('[') {
            inside = true;
            continue;
        }
        if inside && line.starts_with(']') {
            break;
        }
        if inside {
            let entry = line.trim_end_matches(',').trim().trim_matches('"');
            if !entry.is_empty() {
                let name = entry.rsplit('/').next().unwrap_or(entry);
                members.push(name.to_owned());
            }
        }
    }
    assert!(
        !members.is_empty(),
        "the workspace manifest lists no members"
    );
    members
}

/// A markdown table: its header cells and its body rows.
struct Table {
    header: Vec<String>,
    rows: Vec<Vec<String>>,
}

/// Split one `| a | b |` line into trimmed cells.
fn table_cells(line: &str) -> Option<Vec<String>> {
    let line = line.trim();
    let inner = line.strip_prefix('|')?.strip_suffix('|')?;
    Some(
        inner
            .split('|')
            .map(|cell| cell.trim().to_owned())
            .collect(),
    )
}

/// Every table in a markdown document, in document order. A table is a
/// header line, a separator line, then body rows, all starting with `|`.
fn tables(markdown: &str) -> Vec<Table> {
    let mut tables = Vec::new();
    let mut lines = markdown.lines().peekable();
    while let Some(line) = lines.next() {
        let Some(header) = table_cells(line) else {
            continue;
        };
        let Some(separator) = lines.peek().and_then(|next| table_cells(next)) else {
            continue;
        };
        if !separator
            .iter()
            .all(|cell| cell.chars().all(|c| c == '-' || c == ':'))
        {
            continue;
        }
        let _ = lines.next();
        let mut rows = Vec::new();
        while let Some(row) = lines.peek().and_then(|next| table_cells(next)) {
            rows.push(row);
            let _ = lines.next();
        }
        tables.push(Table { header, rows });
    }
    tables
}

/// Strip the markdown code ticks a crate name may be wrapped in.
fn plain(cell: &str) -> &str {
    cell.trim().trim_matches('`').trim()
}

/// Parse a `12.34%` cell into its number, refusing anything else.
fn percentage(cell: &str) -> Option<f64> {
    cell.trim().strip_suffix('%')?.parse::<f64>().ok()
}

/// The per-crate table of the committed baseline: the one whose header is
/// `Crate | Lines | Regions`.
fn baseline_table() -> Table {
    let report = read_workspace_file("docs/production/coverage.md");
    let mut matching = tables(&report).into_iter().filter(|table| {
        table
            .header
            .first()
            .is_some_and(|cell| plain(cell) == "Crate")
            && table
                .header
                .get(1)
                .is_some_and(|cell| plain(cell) == "Lines")
            && table
                .header
                .get(2)
                .is_some_and(|cell| plain(cell) == "Regions")
    });
    let table = matching
        .next()
        .expect("docs/production/coverage.md carries a Crate | Lines | Regions table");
    assert!(
        matching.next().is_none(),
        "the baseline carries exactly one per-crate table"
    );
    table
}

#[test]
fn baseline_has_one_row_per_workspace_crate() {
    let members = workspace_members();
    let table = baseline_table();

    let expected: BTreeSet<&str> = members.iter().map(String::as_str).collect();
    assert_eq!(
        table.rows.len(),
        members.len(),
        "one baseline row per workspace crate ({members:?})"
    );

    let mut seen = BTreeSet::new();
    for row in &table.rows {
        let name = plain(&row[0]);
        assert!(
            expected.contains(name),
            "baseline row {name:?} is not a workspace member"
        );
        assert!(seen.insert(name), "baseline repeats crate {name:?}");
    }
    assert_eq!(seen, expected, "every workspace crate has a baseline row");
}

#[test]
fn baseline_rows_are_percentages_in_range() {
    let table = baseline_table();
    for row in &table.rows {
        let name = plain(&row[0]);
        for (metric, index) in [("lines", 1), ("regions", 2)] {
            let cell = &row[index];
            let value = percentage(cell)
                .unwrap_or_else(|| panic!("{name} {metric} cell {cell:?} is not a percentage"));
            assert!(
                (0.0..=100.0).contains(&value),
                "{name} {metric} coverage {value} is outside [0, 100]"
            );
        }
    }
}

#[test]
fn baseline_names_its_exact_command() {
    let report = read_workspace_file("docs/production/coverage.md");
    // The measured run is two commands (the suite is not fully green on this
    // branch); they must appear in order, exactly as run.
    let measured = [
        "cargo llvm-cov --workspace --all-features --no-report --no-fail-fast",
        "cargo llvm-cov report --json --output-path target/coverage/coverage.json",
    ];
    let mut remaining = report.as_str();
    for command in measured {
        let Some(at) = remaining.find(command) else {
            panic!("the baseline must name the command that produced it: {command}");
        };
        remaining = &remaining[at + command.len()..];
    }
    // And the single-command equivalent a green suite would run.
    assert!(
        report.contains(
            "cargo llvm-cov --workspace --all-features --json --output-path target/coverage/coverage.json"
        ),
        "the baseline names the single-command equivalent"
    );
}
