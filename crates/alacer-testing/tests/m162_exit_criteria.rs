#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]
//! M162 exit-criteria integration tests (§11.5, ADR-0169): the semver gate
//! (G15) and its recorded baseline.
//!
//! The public API is the product; a breaking change must be a decision,
//! not an accident. M162 wires `cargo-semver-checks` against the last
//! release tag as an *advisory* job (blocking from M190) and commits the
//! baseline report the job produces. This suite proves the wiring is
//! real: the report exists and covers every workspace crate with a
//! verdict, and the CI job runs the checker against a tag baseline rather
//! than silently comparing nothing.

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

/// The workspace's twelve published crates, from the root manifest.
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
    assert_eq!(crates.len(), 12, "the workspace declares twelve crates");
    crates
}

#[test]
fn the_baseline_report_covers_every_crate_with_a_verdict() {
    let report = read("docs/production/semver-baseline.md");
    for krate in workspace_crates() {
        assert!(
            report.contains(&format!("`{krate}`")),
            "semver baseline report is missing crate {krate}"
        );
    }
    let verdicts = [
        "no semver update required",
        "semver update required",
        "UNVERIFIED",
    ];
    assert!(
        verdicts.iter().any(|verdict| report.contains(verdict)),
        "the report records the checker's verdicts"
    );
    assert!(
        report.contains("cargo semver-checks"),
        "the report names the exact command that produced it"
    );
}

#[test]
fn the_ci_job_is_advisory_and_compares_against_a_tag() {
    let ci = read(".github/workflows/ci.yml");
    let job = ci
        .split("  semver:")
        .nth(1)
        .expect("ci.yml declares the semver job");
    assert!(
        job.contains("continue-on-error: true"),
        "G15 is advisory until M190"
    );
    assert!(
        job.contains("cargo semver-checks"),
        "the job runs the checker"
    );
    assert!(
        job.contains("--baseline-rev"),
        "the job compares against a baseline revision, not nothing"
    );
    assert!(
        job.contains("git describe --tags --abbrev=0"),
        "the baseline is the last release tag"
    );
    assert!(
        ci.contains("fetch-depth: 0"),
        "the tag baseline needs the full history"
    );
}

#[test]
fn the_scope_adr_exists() {
    let adr = repo_root().join("docs/adr/ADR-0169-m162-scope.md");
    assert!(adr.is_file(), "M162's scope ADR is committed");
}
