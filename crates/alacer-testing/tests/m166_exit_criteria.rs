#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]
//! M166 exit-criteria integration tests (§11.5, ADR-0171): advisories
//! (gate G19) and dependency automation.
//!
//! The supply chain is part of the product: a vulnerable or yanked
//! dependency is a defect in every app that links Alacer. M166 makes
//! `cargo audit` and `cargo deny check advisories` CI gates and puts
//! weekly grouped dependency automation in place. This suite pins the
//! wiring and the lockfile facts the M166 refresh established.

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

fn lock_version(crate_name: &str) -> String {
    let lock = read("Cargo.lock");
    let mut found = false;
    for line in lock.lines() {
        if line == format!("name = \"{crate_name}\"") {
            found = true;
        } else if found && let Some(version) = line.strip_prefix("version = ") {
            return version.trim_matches('"').to_string();
        }
    }
    panic!("{crate_name} is in Cargo.lock")
}

#[test]
fn the_advisory_gate_is_wired() {
    let ci = read(".github/workflows/ci.yml");
    let job = ci
        .split("  audit:")
        .nth(1)
        .expect("ci.yml declares the audit job");
    assert!(job.contains("cargo audit"), "G19 runs cargo-audit");
    assert!(
        job.contains("cargo deny check advisories"),
        "G19 runs the deny advisories check"
    );
    let deny = read("deny.toml");
    assert!(
        deny.contains("[advisories]"),
        "the advisory policy is declared, not left to defaults"
    );
}

#[test]
fn the_known_vulnerable_serde_json_is_gone() {
    // RUSTSEC-2026-0649/-0650/-0659: fixed in 1.0.157.
    let version = lock_version("serde_json");
    let parts: Vec<u64> = version.split('.').map(|p| p.parse().unwrap_or(0)).collect();
    assert!(
        (parts[0], parts[1], parts[2]) >= (1, 0, 157),
        "serde_json {version} carries the M166 advisories; >= 1.0.157 is required"
    );
}

#[test]
fn dependency_automation_is_weekly_and_grouped() {
    let config = read(".github/dependabot.yml");
    assert!(config.contains("package-ecosystem: cargo"), "cargo updates");
    assert!(
        config.contains("package-ecosystem: github-actions"),
        "actions updates"
    );
    assert_eq!(
        config.matches("interval: weekly").count(),
        2,
        "both ecosystems update weekly"
    );
    assert_eq!(
        config.matches("groups:").count(),
        2,
        "both ecosystems group their updates"
    );
}

#[test]
fn the_scope_adr_exists() {
    let adr = repo_root().join("docs/adr/ADR-0171-m166-scope.md");
    assert!(adr.is_file(), "M166's scope ADR is committed");
}
