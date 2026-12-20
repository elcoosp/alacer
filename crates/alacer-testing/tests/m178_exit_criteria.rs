#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]
//! M178 exit-criteria integration tests (§11.5, ADR-0174): the coverage
//! ratchet (G13, blocking).
//!
//! M159 recorded the baseline; this cut turns it into a contract. Every
//! crate has a floor, no floor exceeds the recorded baseline (a floor can
//! only be earned by a measurement), and the CI job that generates the
//! coverage export is the same job that enforces the floors. The checker
//! itself is unit-tested in `scripts/test_check_coverage_floor.py`; this
//! suite proves the committed ledger and the wiring are honest.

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

/// `"crate": number` pairs from the floors document.
fn floors() -> Vec<(String, f64)> {
    let text = read("benchmarks/coverage-floors.json");
    let body = text
        .split("\"floors\"")
        .nth(1)
        .expect("the floors document has a floors object");
    body.lines()
        .filter_map(|line| {
            let line = line.trim().trim_end_matches(',');
            let (name, value) = line.split_once(':')?;
            let name = name.trim().trim_matches('"');
            let value = value.trim().trim_matches('"');
            if name.is_empty() || name == "{" {
                return None;
            }
            Some((name.to_string(), value.parse::<f64>().ok()?))
        })
        .collect()
}

/// `crate -> line percentage` from the M159 baseline table.
fn baseline_lines() -> Vec<(String, f64)> {
    let text = read("docs/production/coverage.md");
    text.lines()
        .filter_map(|line| {
            let cells: Vec<&str> = line
                .trim()
                .trim_matches('|')
                .split('|')
                .map(str::trim)
                .collect();
            if cells.len() != 3 {
                return None;
            }
            let crate_name = cells[0].trim_matches('`');
            let pct = cells[1].trim_end_matches('%');
            Some((crate_name.to_string(), pct.parse::<f64>().ok()?))
        })
        .collect()
}

#[test]
fn every_crate_has_a_floor_covered_by_the_recorded_baseline() {
    let floors = floors();
    let baseline = baseline_lines();
    let crates = workspace_crates();
    assert_eq!(floors.len(), crates.len(), "one floor per workspace crate");
    for (crate_name, floor) in &floors {
        assert!(
            crates.contains(crate_name),
            "{crate_name} is a workspace crate"
        );
        assert!(
            *floor > 0.0 && *floor < 100.0,
            "{crate_name}'s floor is a percentage"
        );
        let recorded = match baseline.iter().find(|(name, _)| name == crate_name) {
            Some((_, pct)) => *pct,
            None => panic!("{crate_name} is missing from the M159 baseline"),
        };
        assert!(
            *floor <= recorded,
            "{crate_name}: floor {floor} cannot exceed the recorded baseline {recorded}"
        );
    }
}

#[test]
fn the_document_declares_that_the_ratchet_only_turns_up() {
    let text = read("benchmarks/coverage-floors.json");
    assert!(
        text.contains("Ratchet up only"),
        "the floors document states the ratchet rule"
    );
    assert!(
        text.contains("headroom_points"),
        "the noise headroom is a documented number, not a magic offset"
    );
    assert!(
        text.contains("docs/production/coverage.md"),
        "the floors name their baseline"
    );
}

#[test]
fn the_ci_job_measures_then_enforces_the_floors() {
    let ci = read(".github/workflows/ci.yml");
    let job = ci
        .split("  coverage:")
        .nth(1)
        .expect("ci.yml declares the coverage job");
    let measure = job
        .find("cargo llvm-cov")
        .expect("the job measures coverage");
    let enforce = job
        .find("check_coverage_floor.py")
        .expect("the job runs the floor checker");
    assert!(
        measure < enforce,
        "the floors are checked after the measurement"
    );
    assert!(
        job.contains("--coverage target/coverage/coverage.json"),
        "the checker reads the measured export"
    );
    assert!(
        job.contains("upload-artifact"),
        "the export is kept as an artifact"
    );
}

#[test]
fn the_scope_adr_exists() {
    let adr = repo_root().join("docs/adr/ADR-0174-m178-scope.md");
    assert!(adr.is_file(), "M178's scope ADR is committed");
}
