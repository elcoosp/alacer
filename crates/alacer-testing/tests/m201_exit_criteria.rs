#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]
//! M201 exit-criteria integration tests (§11.5, ADR-0270): reproducible
//! builds.
//!
//! A release binary must be a function of its source: the same commit, the
//! pinned toolchain and the lockfile produce the same bytes on a rebuild.
//! The proof is the script (`scripts/check_reproducible.sh`: two clean
//! builds, path-remapped, byte-compared) and the recorded result. This
//! suite keeps the recipe honest - the flags that make it reproducible
//! cannot quietly disappear - and the record equal.

use std::path::{Path, PathBuf};

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .expect("the workspace root is reachable from the testing crate")
}

fn read(rel: &str) -> String {
    let path = repo_root().join(rel);
    std::fs::read_to_string(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()))
}

#[test]
fn the_recipe_pins_the_toolchain_the_lockfile_and_the_paths() {
    let script = read("scripts/check_reproducible.sh");
    for fragment in [
        "--locked",
        "--remap-path-prefix",
        "CARGO_INCREMENTAL=0",
        "SOURCE_DATE_EPOCH",
        "sha256sum",
    ] {
        assert!(script.contains(fragment), "the recipe carries {fragment}");
    }
    assert!(
        script.contains("for run in a b"),
        "two independent target directories, not one reused build"
    );
    assert!(
        repo_root().join("rust-toolchain.toml").is_file(),
        "the pinned toolchain is the rust-toolchain.toml"
    );
}

#[test]
fn the_recorded_builds_are_byte_identical() {
    let record = read("docs/production/reproducible-builds.md");
    let hashes: Vec<&str> = record
        .lines()
        .filter_map(|line| line.split("sha256:").nth(1))
        .map(|rest| rest.split_whitespace().next().unwrap_or_default())
        .collect();
    assert_eq!(hashes.len(), 2, "the record carries both build hashes");
    assert_eq!(hashes[0], hashes[1], "the two builds are byte-identical");
    assert_eq!(hashes[0].len(), 64, "a sha256 is 64 hex characters");
    assert!(record.contains("Host:"), "every number carries its host");
    assert!(record.contains("rustc 1.99.1"), "the toolchain is recorded");
}

#[test]
fn the_scope_adr_exists() {
    let adr = repo_root().join("docs/adr/ADR-0270-m201-scope.md");
    assert!(adr.is_file(), "M201's scope ADR is committed");
}
