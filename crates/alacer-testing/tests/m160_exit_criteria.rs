#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]
//! M160 exit criteria (§0, ADR-0165): the `cargo-fuzz` scaffold and its
//! `rsx_reconcile` target.
//!
//! The milestone's exit gate is a 60-second run with no crash (G14). That
//! run needs the nightly sanitizer toolchain and a wall clock, so the suite
//! proves what is checkable headlessly instead:
//!
//! - `fuzz/Cargo.toml` declares the `rsx_reconcile` target over
//!   `fuzz_targets/rsx_reconcile.rs`, and the target drives the shared
//!   oracle (`alacer_testing::rsx_seed::drive_seed`);
//! - the fuzz crate is its own workspace and not a member of the Alacer
//!   workspace;
//! - the seed corpus is non-empty, one seed per blessed M1 scenario, each
//!   seed the scenario name's deterministic bytes;
//! - every seed decodes and drives the real pipeline: the patched a11y tree
//!   equals a fresh rebuild on every frame, and the keyed ops transform the
//!   old key list into the new one.
//!
//! The seeds are generated from the blessed scenario names, not copied from
//! the blessed PNGs: the snapshots are pixels, the seeds are churn scripts.

use alacer_testing::rsx_seed::{corpus_seed, drive_seed};
use std::path::PathBuf;

/// The workspace root: the suite rides `crates/alacer-testing`, two levels
/// down.
fn workspace_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../")
        .canonicalize()
        .expect("workspace root resolves")
}

fn read_workspace_file(path: &str) -> String {
    let path = workspace_root().join(path);
    std::fs::read_to_string(&path)
        .unwrap_or_else(|error| panic!("required file {} missing: {error}", path.display()))
}

/// Names of the `m1_*.png` blessed snapshots, sorted.
fn blessed_scenarios() -> Vec<String> {
    let directory = workspace_root().join("crates/alacer-testing/blessed");
    let mut names: Vec<String> = std::fs::read_dir(&directory)
        .unwrap_or_else(|error| panic!("blessed directory {}: {error}", directory.display()))
        .map(|entry| entry.expect("blessed entry reads").file_name())
        .filter_map(|name| name.to_str().map(str::to_owned))
        .filter(|name| {
            name.starts_with("m1_")
                && std::path::Path::new(name)
                    .extension()
                    .is_some_and(|extension| extension.eq_ignore_ascii_case("png"))
        })
        .map(|name| name.trim_end_matches(".png").to_owned())
        .collect();
    names.sort();
    names
}

/// Names of the committed seed files, sorted.
fn corpus_seeds() -> Vec<String> {
    let directory = workspace_root().join("fuzz/corpus/rsx_reconcile");
    let mut names: Vec<String> = std::fs::read_dir(&directory)
        .unwrap_or_else(|error| panic!("corpus directory {}: {error}", directory.display()))
        .map(|entry| entry.expect("corpus entry reads").file_name())
        .filter_map(|name| name.to_str().map(str::to_owned))
        .filter(|name| !name.starts_with('.'))
        .collect();
    names.sort();
    names
}

#[test]
fn m160_the_fuzz_crate_declares_the_rsx_reconcile_target() {
    let manifest = read_workspace_file("fuzz/Cargo.toml");
    assert!(
        manifest.contains("cargo-fuzz = true"),
        "the crate opts into cargo-fuzz"
    );
    assert!(
        manifest.contains("name = \"rsx_reconcile\""),
        "the target is named rsx_reconcile"
    );
    assert!(
        manifest.contains("path = \"fuzz_targets/rsx_reconcile.rs\""),
        "the target builds the declared source"
    );
    assert!(
        manifest.contains("libfuzzer-sys"),
        "the target links libFuzzer"
    );

    let target = read_workspace_file("fuzz/fuzz_targets/rsx_reconcile.rs");
    assert!(
        target.contains("fuzz_target!"),
        "the target is a fuzz target"
    );
    assert!(
        target.contains("rsx_seed::drive_seed"),
        "the target drives the shared seed oracle"
    );
}

#[test]
fn m160_the_fuzz_crate_is_not_a_workspace_member() {
    let root = read_workspace_file("Cargo.toml");
    assert!(
        root.contains("exclude = [\"fuzz\"]"),
        "the root workspace excludes the fuzz crate"
    );
    let members = root
        .split("members = [")
        .nth(1)
        .and_then(|rest| rest.split(']').next())
        .expect("the workspace declares members");
    assert!(
        !members.contains("fuzz"),
        "no workspace member names the fuzz crate: {members}"
    );
    let fuzz = read_workspace_file("fuzz/Cargo.toml");
    assert!(
        fuzz.contains("[workspace]"),
        "the fuzz crate opts out as its own workspace"
    );
}

#[test]
fn m160_every_blessed_scenario_has_its_seed() {
    let blessed = blessed_scenarios();
    let seeds = corpus_seeds();
    assert_eq!(
        blessed.len(),
        37,
        "the M1 blessed corpus is 37 scenarios (ADR-0028 grew it from 35)"
    );
    assert!(!seeds.is_empty(), "the seed corpus is non-empty");
    assert_eq!(
        blessed, seeds,
        "one seed per blessed scenario, named after its snapshot"
    );
    for scenario in &blessed {
        let path = workspace_root()
            .join("fuzz/corpus/rsx_reconcile")
            .join(scenario);
        let bytes = std::fs::read(&path)
            .unwrap_or_else(|error| panic!("seed {} unreadable: {error}", path.display()));
        assert_eq!(
            bytes,
            corpus_seed(scenario),
            "seed {scenario} is its scenario name's deterministic bytes"
        );
    }
}

#[test]
fn m160_every_seed_is_consumed_by_the_reconcile_oracle() {
    let seeds = corpus_seeds();
    assert!(!seeds.is_empty(), "there is something to drive");
    for seed in &seeds {
        let path = workspace_root()
            .join("fuzz/corpus/rsx_reconcile")
            .join(seed);
        let bytes = std::fs::read(&path)
            .unwrap_or_else(|error| panic!("seed {} unreadable: {error}", path.display()));
        let evidence = drive_seed(&bytes)
            .unwrap_or_else(|divergence| panic!("seed {seed} diverged: {divergence}"))
            .unwrap_or_else(|| panic!("seed {seed} carries no ARX1 magic"));
        assert!(
            evidence.frames >= 2,
            "seed {seed} patches at least one frame, got {}",
            evidence.frames
        );
        assert!(evidence.a11y_nodes > 0, "seed {seed} leaves a mounted tree");
    }
}
