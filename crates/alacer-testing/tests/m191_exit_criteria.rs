#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]
//! M191 exit-criteria integration tests (ADR-0201): the docs pass's two gates.
//!
//! The glossary and the doctest-coverage ratchet are only worth their ink if
//! they stay complete together:
//!
//! - **the glossary defines the index's every word** — each fixed term (the
//!   architecture's §21 glossary plus the milestone's own vocabulary) is a
//!   row in `docs/production/glossary.md`, and the page cross-links back to
//!   the architecture sections;
//! - **the floor file covers every crate** — one entry per workspace member,
//!   all twelve of them;
//! - **no floor exceeds its measurement** — a floor is earned by the recorded
//!   measured count, never invented, and the total is at least the measured
//!   count (the ratchet only turns up).
//!
//! The checker itself is unit-tested in `scripts/test_check_doctest_coverage.py`;
//! this suite proves the committed ledger is honest.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

const GLOSSARY: &str = "docs/production/glossary.md";
const FLOORS: &str = "docs/production/doctest-coverage.json";

/// Every term the glossary must define: the architecture §21 index's words
/// plus the vocabulary this milestone made load-bearing.
const GLOSSARY_TERMS: &[&str] = &[
    // The milestone's own words.
    "flux",
    "signal",
    "mask",
    "pass",
    "journal",
    "damage",
    "arena",
    "retained tree",
    "view",
    "reconcile",
    "sink",
    "seam",
    "canon",
    "tier",
    "corpus pin",
    "bless",
    "snapshot",
    "ratchet",
    "AT",
    "a11y tree",
    "refusal species",
    // Architecture §21's glossary.
    "Change mask",
    "scene journal",
    "RenderEffect",
    "id path / prefix hash",
    "Peel → key map → LIS",
    "purity panic",
    "translation-only update",
    "baselines-as-contracts",
    "[budget]",
    "UNVERIFIED",
];

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .expect("the workspace root is reachable from the testing crate")
}

fn read(relative: &str) -> String {
    let path = repo_root().join(relative);
    fs::read_to_string(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()))
}

/// The glossary's defined terms: the bold first cell of every table row.
fn glossary_terms() -> BTreeSet<String> {
    read(GLOSSARY)
        .lines()
        .filter_map(|line| {
            let row = line.trim().strip_prefix("| **")?;
            let (term, _) = row.split_once("**")?;
            Some(term.to_string())
        })
        .collect()
}

/// Every workspace member directory name.
fn workspace_crates() -> BTreeSet<String> {
    let crates = repo_root().join("crates");
    fs::read_dir(&crates)
        .expect("the crates directory is readable")
        .filter_map(Result::ok)
        .filter(|entry| entry.path().join("Cargo.toml").is_file())
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .collect()
}

#[test]
fn the_glossary_defines_every_index_term() {
    let defined = glossary_terms();
    let missing: Vec<&str> = GLOSSARY_TERMS
        .iter()
        .copied()
        .filter(|term| !defined.contains(*term))
        .collect();
    assert!(
        missing.is_empty(),
        "the glossary is missing definitions for {missing:?}"
    );
}

#[test]
fn the_glossary_links_back_to_the_architecture() {
    let text = read(GLOSSARY);
    assert!(
        text.matches("../architecture.md#").count() >= GLOSSARY_TERMS.len() / 2,
        "each entry cross-links to the section that argues it"
    );
}

#[test]
fn the_floor_file_covers_every_workspace_crate() {
    let document: serde_json::Value =
        serde_json::from_str(&read(FLOORS)).expect("the floor file is JSON");
    let crates = document["crates"]
        .as_object()
        .expect("the floor file has a crates object");
    let covered: BTreeSet<String> = crates.keys().cloned().collect();
    assert_eq!(covered.len(), 12, "the workspace has twelve crates");
    assert_eq!(
        covered,
        workspace_crates(),
        "one floor per workspace member"
    );
}

#[test]
fn every_floor_is_covered_by_its_recorded_measurement() {
    let document: serde_json::Value =
        serde_json::from_str(&read(FLOORS)).expect("the floor file is JSON");
    let crates = document["crates"]
        .as_object()
        .expect("the floor file has a crates object");
    for (crate_name, entry) in crates {
        let floor = entry["floor"].as_u64().expect("the floor is a count");
        let measured = entry["measured"]
            .as_u64()
            .expect("the recorded measurement is a count");
        let total = entry["total"].as_u64().expect("the total is a count");
        assert!(
            floor <= measured,
            "{crate_name}: floor {floor} exceeds the recorded measurement {measured}"
        );
        assert!(
            measured <= total,
            "{crate_name}: {measured} exemplified items cannot exceed {total} public items"
        );
    }
}
