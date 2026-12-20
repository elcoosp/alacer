#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]
//! M163 exit-criteria integration tests (§11.5, ADR-0170): the MSRV
//! contract and gate G16.
//!
//! The workspace declares Rust 1.99 (edition 2024) as its minimum. The
//! claim is only honest if the manifest, the toolchain pin, the policy
//! document and the CI gate all say the same number. This suite pins that
//! agreement and refuses silent drift in any one of them.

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

const MSRV: &str = "1.99";

#[test]
fn the_manifest_declares_the_msrv() {
    let manifest = read("Cargo.toml");
    assert!(
        manifest.contains(&format!("rust-version = \"{MSRV}\"")),
        "workspace rust-version is {MSRV}"
    );
}

#[test]
fn the_toolchain_pin_matches_the_msrv() {
    let pin = read("rust-toolchain.toml");
    let channel = pin
        .lines()
        .find_map(|line| line.trim().strip_prefix("channel = "))
        .expect("rust-toolchain.toml pins a channel");
    assert!(
        channel.trim_matches('"').starts_with(MSRV),
        "toolchain pin {channel} starts at the declared MSRV {MSRV}"
    );
}

#[test]
fn the_policy_document_states_the_msrv_and_the_bump_rule() {
    let policy = read("docs/production/msrv.md");
    assert!(policy.contains(MSRV), "the policy names the MSRV");
    assert!(
        policy.contains("minor") && policy.to_lowercase().contains("bump"),
        "the policy states the bump rule"
    );
    assert!(
        policy.contains("G16"),
        "the policy names the gate that enforces it"
    );
}

#[test]
fn the_ci_gate_checks_the_workspace_on_the_msrv() {
    let ci = read(".github/workflows/ci.yml");
    let job = ci
        .split("  msrv:")
        .nth(1)
        .expect("ci.yml declares the msrv job");
    assert!(
        job.contains("--all-features"),
        "the gate checks all features"
    );
    assert!(
        job.contains(&format!("cargo +{MSRV} check")),
        "the gate builds with the declared MSRV, not the default toolchain"
    );
    assert!(
        job.contains(&format!("rustup toolchain install {MSRV}")),
        "the gate installs the declared MSRV"
    );
}

#[test]
fn the_scope_adr_exists() {
    let adr = repo_root().join("docs/adr/ADR-0170-m163-scope.md");
    assert!(adr.is_file(), "M163's scope ADR is committed");
}
