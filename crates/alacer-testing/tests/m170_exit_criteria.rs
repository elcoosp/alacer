#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]
//! M170 exit criteria (§0, ADR-0182): the `incremental_layout` cargo-fuzz
//! target and its dirty-propagation vs full-rebuild oracle.
//!
//! The milestone's exit gate is a 60-second run with no crash (G14). That
//! run needs the nightly sanitizer toolchain and a wall clock, so the suite
//! proves what is checkable headlessly instead:
//!
//! - `fuzz/Cargo.toml` declares the `incremental_layout` target over
//!   `fuzz_targets/incremental_layout.rs`, and the target drives the shared
//!   oracle (`alacer_testing::incremental_layout::drive_bytes`);
//! - the seed corpus is non-empty;
//! - a deterministic op sequence produces identical incremental vs rebuild
//!   geometry through the real layout engine, and every committed seed drives
//!   clean.

use alacer_testing::incremental_layout::{OpKind, decode_kinds, drive_bytes};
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

/// Names of the committed seed files, sorted.
fn corpus_seeds() -> Vec<String> {
    let directory = workspace_root().join("fuzz/corpus/incremental_layout");
    let mut names: Vec<String> = std::fs::read_dir(&directory)
        .unwrap_or_else(|error| panic!("corpus directory {}: {error}", directory.display()))
        .map(|entry| entry.expect("corpus entry reads").file_name())
        .filter_map(|name| name.to_str().map(str::to_owned))
        .filter(|name| !name.starts_with('.'))
        .collect();
    names.sort();
    names
}

fn seed_bytes(name: &str) -> Vec<u8> {
    let path = workspace_root()
        .join("fuzz/corpus/incremental_layout")
        .join(name);
    std::fs::read(&path)
        .unwrap_or_else(|error| panic!("seed {} unreadable: {error}", path.display()))
}

#[test]
fn m170_the_fuzz_crate_declares_the_incremental_layout_target() {
    let manifest = read_workspace_file("fuzz/Cargo.toml");
    assert!(
        manifest.contains("name = \"incremental_layout\""),
        "the target is named incremental_layout"
    );
    assert!(
        manifest.contains("path = \"fuzz_targets/incremental_layout.rs\""),
        "the target builds the declared source"
    );

    let target = read_workspace_file("fuzz/fuzz_targets/incremental_layout.rs");
    assert!(
        target.contains("fuzz_target!"),
        "the target is a fuzz target"
    );
    assert!(
        target.contains("incremental_layout::drive_bytes"),
        "the target drives the shared layout oracle"
    );
}

#[test]
fn m170_the_seed_corpus_is_non_empty() {
    let seeds = corpus_seeds();
    assert!(!seeds.is_empty(), "the layout seed corpus is non-empty");
}

#[test]
fn m170_a_deterministic_sequence_matches_incremental_and_rebuild_geometry() {
    // The mixed seed is a fixed byte sequence: three inserts (container,
    // text, fixed), a remove, a reorder, a restyle, a retext and a viewport
    // resize. Every step runs through the real `LayoutHost` twice: once
    // incrementally and once as a fresh rebuild of the same tree.
    let kinds = decode_kinds(&seed_bytes("mixed"));
    for expected in [
        OpKind::Insert,
        OpKind::Remove,
        OpKind::Reorder,
        OpKind::Restyle,
        OpKind::Retext,
        OpKind::Resize,
    ] {
        assert!(
            kinds.contains(&expected),
            "the deterministic sequence covers {expected:?}: {kinds:?}"
        );
    }
    let evidence = drive_bytes(&seed_bytes("mixed"))
        .unwrap_or_else(|divergence| panic!("the mixed sequence diverged: {divergence}"));
    assert_eq!(
        evidence.ops,
        kinds.len(),
        "every decoded operation was driven and compared"
    );
    assert!(evidence.nodes > 0, "the final tree is mounted");
}

#[test]
fn m170_every_seed_drives_the_layout_oracle_clean() {
    let seeds = corpus_seeds();
    assert!(!seeds.is_empty(), "there is something to drive");
    for seed in &seeds {
        let bytes = seed_bytes(seed);
        let evidence = drive_bytes(&bytes)
            .unwrap_or_else(|divergence| panic!("seed {seed} diverged: {divergence}"));
        assert!(
            evidence.ops > 0,
            "seed {seed} decodes to at least one operation"
        );
    }
}
