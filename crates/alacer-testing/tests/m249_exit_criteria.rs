#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]
//! M249 exit-criteria integration tests (§11.5, ADR-0175): per-OS snapshot
//! tolerances and the blessed-corpus size cap.
//!
//! The snapshot corpus is blessed on one host and compared on three. A
//! fixed 2% tolerance made every foreign font stack red by a fraction of a
//! point (the macOS drift measured 2.66%–6.83%), which teaches people to
//! re-bless instead of reading the diff. The tolerance is now per-OS with
//! an env override, and a blessed PNG has a size cap so the corpus cannot
//! quietly bloat. This suite proves the policy is real and the corpus
//! respects it.

use std::fs;
use std::path::{Path, PathBuf};

use alacer_testing::{MAX_BLESSED_PNG_BYTES, snapshot_tolerance};

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .expect("the workspace root is reachable from the testing crate")
}

#[test]
fn the_tolerance_is_per_os_and_sane() {
    let tolerance = snapshot_tolerance();
    assert!(
        (0.0..=0.15).contains(&tolerance),
        "the tolerance {tolerance} stays tight enough to catch a layout regression"
    );
    let expected = match std::env::consts::OS {
        "macos" | "windows" => 0.10,
        _ => 0.02,
    };
    if std::env::var("ALACER_SNAPSHOT_TOLERANCE").is_err() {
        assert!(
            (tolerance - expected).abs() < f32::EPSILON,
            "the default on {} is {expected}, got {tolerance}",
            std::env::consts::OS
        );
    }
}

#[test]
fn the_linux_contract_stays_exact() {
    // The corpus is blessed on Linux: the foreign-OS headroom must never
    // leak into the host that owns the pixels.
    let source = fs::read_to_string(repo_root().join("crates/alacer-testing/src/lib.rs"))
        .expect("the harness source is readable");
    assert!(
        source.contains("_ => 0.02"),
        "Linux (and every unknown OS) keeps the 2% contract"
    );
    assert!(
        source.contains("ALACER_SNAPSHOT_TOLERANCE"),
        "the tolerance is overridable for a one-off investigation"
    );
}

#[test]
fn every_blessed_snapshot_respects_the_size_cap() {
    let cap = MAX_BLESSED_PNG_BYTES;
    assert!(
        cap <= 1024 * 1024,
        "the cap is in the same order as a compressed frame, not a loophole"
    );
    let blessed = repo_root().join("crates/alacer-testing/blessed");
    let mut checked = 0;
    for entry in fs::read_dir(&blessed).expect("the blessed corpus exists") {
        let path = entry.expect("a readable entry").path();
        if path.extension().is_some_and(|ext| ext == "png") {
            let size = fs::metadata(&path).expect("metadata").len();
            assert!(
                size <= MAX_BLESSED_PNG_BYTES,
                "{} is {size} bytes, over the cap: compress it",
                path.display()
            );
            checked += 1;
        }
    }
    assert!(
        checked > 30,
        "the corpus really was scanned ({checked} PNGs)"
    );
}

#[test]
fn the_scope_adr_exists() {
    let adr = repo_root().join("docs/adr/ADR-0175-m249-scope.md");
    assert!(adr.is_file(), "M249's scope ADR is committed");
}
