#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]
//! M181 exit-criteria integration tests (§11.5, ADR-0186): the public
//! surface audit.
//!
//! Before the API can be frozen at 1.0 it has to be *known*: every workspace
//! crate's public items, counted from rustdoc JSON, and a classification
//! (keep / change / seal) that the review board can argue with. The raw
//! listings are build artifacts; the report is the deliverable. This suite
//! proves the report is complete (all twelve crates), well-formed (every
//! count is a number, every classification is from the vocabulary) and
//! traceable (it names the command and the toolchain that produced it).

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

fn workspace_crates() -> Vec<String> {
    let manifest = read("Cargo.toml");
    let mut crates = Vec::new();
    let mut in_members = false;
    for line in manifest.lines() {
        let line = line.trim();
        if line.starts_with("members = [") {
            in_members = true;
        }
        if in_members {
            if let Some(name) = line.strip_prefix("\"crates/") {
                crates.push(
                    name.trim_end_matches("\",")
                        .trim_end_matches('"')
                        .to_string(),
                );
            }
            if line.starts_with(']') {
                in_members = false;
            }
        }
    }
    crates
}

/// The count-table rows: `| `crate` | items | fn | structs | enums | traits | impls | classification |`.
fn rows() -> Vec<(String, Vec<u64>, String)> {
    let report = read("docs/production/api-surface.md");
    let mut rows = Vec::new();
    for line in report.lines() {
        let cells: Vec<&str> = line
            .trim()
            .trim_matches('|')
            .split('|')
            .map(str::trim)
            .collect();
        if cells.len() != 8 {
            continue;
        }
        let name = cells[0].trim_matches('`');
        if !name.starts_with("alacer") {
            continue;
        }
        let counts: Vec<u64> = cells[1..7]
            .iter()
            .map(|cell| {
                cell.replace(',', "")
                    .parse::<u64>()
                    .expect("a count is a number")
            })
            .collect();
        rows.push((name.to_string(), counts, cells[7].to_lowercase()));
    }
    rows
}

#[test]
fn the_report_covers_every_workspace_crate() {
    let rows = rows();
    let crates = workspace_crates();
    assert_eq!(rows.len(), crates.len(), "one row per workspace crate");
    for krate in crates {
        assert!(
            rows.iter().any(|(name, _, _)| *name == krate),
            "the report is missing {krate}"
        );
    }
}

#[test]
fn every_row_is_well_formed_and_classified() {
    for (name, counts, classification) in rows() {
        assert!(counts[0] > 0, "{name} exposes at least one item");
        assert!(
            ["keep", "change", "seal"]
                .iter()
                .any(|word| classification.contains(word)),
            "{name}'s classification {classification:?} is from the vocabulary"
        );
        assert!(
            counts[0] >= counts[1..].iter().sum::<u64>(),
            "{name}: the item total cannot be less than its listed categories"
        );
    }
}

#[test]
fn the_report_is_traceable() {
    let report = read("docs/production/api-surface.md");
    for fragment in [
        "cargo public-api",
        "--simplified",
        "rustc 1.99.1",
        "edition 2024",
        "semver-checks",
    ] {
        assert!(report.contains(fragment), "the report names {fragment}");
    }
}

#[test]
fn the_scope_adr_exists() {
    let adr = repo_root().join("docs/adr/ADR-0186-m181-scope.md");
    assert!(adr.is_file(), "M181's scope ADR is committed");
}
