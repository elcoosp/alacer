#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]
//! M172 exit criteria (§0, ADR-0176): the `edit_canon` fuzz target and
//! its reference model.
//!
//! The milestone's exit gate is a 60-second run with no crash (G14). That
//! run needs the nightly sanitizer toolchain and a wall clock, so the suite
//! proves what is checkable headlessly instead:
//!
//! - `fuzz/Cargo.toml` declares the `edit_canon` target over
//!   `fuzz_targets/edit_canon.rs`, and the target drives the shared oracle
//!   (`alacer_testing::edit_canon::drive_bytes`);
//! - the seed corpus is non-empty and carries exactly the declared op
//!   programs;
//! - every committed seed drives the real editing canon and agrees with
//!   the reference model after every step;
//! - a rich deterministic op sequence ends in the exact state the editing
//!   contract predicts.
//!
//! Set `ALACER_WRITE_EDIT_CORPUS=1` to (re)write the corpus from the
//! declared seeds, the snapshot suite's bless convention.

use alacer_testing::edit_canon::{corpus, deterministic_sequence, drive_bytes};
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

/// The committed corpus directory.
fn corpus_dir() -> PathBuf {
    workspace_root().join("fuzz/corpus/edit_canon")
}

/// Names of the committed seed files, sorted.
fn corpus_seeds() -> Vec<String> {
    let directory = corpus_dir();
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
fn m172_the_fuzz_crate_declares_the_edit_canon_target() {
    let manifest = read_workspace_file("fuzz/Cargo.toml");
    assert!(
        manifest.contains("cargo-fuzz = true"),
        "the crate opts into cargo-fuzz"
    );
    assert!(
        manifest.contains("name = \"edit_canon\""),
        "the target is named edit_canon"
    );
    assert!(
        manifest.contains("path = \"fuzz_targets/edit_canon.rs\""),
        "the target builds the declared source"
    );
    assert!(
        manifest.contains("libfuzzer-sys"),
        "the target links libFuzzer"
    );

    let target = read_workspace_file("fuzz/fuzz_targets/edit_canon.rs");
    assert!(
        target.contains("fuzz_target!"),
        "the target is a fuzz target"
    );
    assert!(
        target.contains("edit_canon::drive_bytes"),
        "the target drives the shared edit-canon oracle"
    );
}

#[test]
fn m172_the_corpus_is_nonempty_and_matches_the_declared_seeds() {
    let declared = corpus();
    assert!(!declared.is_empty(), "the corpus declares seeds");
    let directory = corpus_dir();
    if std::env::var_os("ALACER_WRITE_EDIT_CORPUS").is_some() {
        std::fs::create_dir_all(&directory).expect("the corpus directory is creatable");
        for (name, bytes) in &declared {
            std::fs::write(directory.join(name), bytes).expect("the seed is writable");
        }
    }

    let committed = corpus_seeds();
    assert!(!committed.is_empty(), "the committed corpus is non-empty");
    let mut expected: Vec<String> = declared
        .iter()
        .map(|(name, _)| (*name).to_owned())
        .collect();
    expected.sort();
    assert_eq!(
        committed, expected,
        "one committed seed per declared corpus entry"
    );
    for (name, bytes) in &declared {
        let path = directory.join(name);
        let on_disk = std::fs::read(&path)
            .unwrap_or_else(|error| panic!("seed {} unreadable: {error}", path.display()));
        assert_eq!(
            &on_disk, bytes,
            "seed {name} carries its declared op program"
        );
    }
}

#[test]
fn m172_every_committed_seed_agrees_with_the_reference_model() {
    for name in corpus_seeds() {
        let path = corpus_dir().join(&name);
        let bytes = std::fs::read(&path)
            .unwrap_or_else(|error| panic!("seed {} unreadable: {error}", path.display()));
        let evidence = drive_bytes(&bytes)
            .unwrap_or_else(|divergence| panic!("seed {name} diverged: {divergence}"));
        assert!(evidence.steps > 0, "seed {name} decodes into operations");
    }
}

#[test]
fn m172_the_deterministic_sequence_agrees_with_the_reference_model() {
    let evidence = drive_bytes(&deterministic_sequence())
        .unwrap_or_else(|divergence| panic!("the deterministic sequence diverged: {divergence}"));
    // The hand-computed end state of the sequence: cut `def`, paste the
    // sanitized `x y`, copy the value, undo/redo the paste, commit `日`
    // through the IME, delete it, undo/redo the delete.
    assert_eq!(evidence.steps, 18, "every op decoded");
    assert_eq!(evidence.text, "abc x y", "the final committed value");
    assert_eq!(evidence.selection, (7, 7), "the caret at the value's end");
    assert_eq!(
        evidence.clipboard.as_deref(),
        Some("abc x y"),
        "the last copy wrote the whole value"
    );
}
