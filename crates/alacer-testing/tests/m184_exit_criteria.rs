#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]
//! M184 exit-criteria integration tests (§11.5, ADR-0210): the feature
//! powerset and the subsecond gate.
//!
//! The powerset itself runs in CI (`cargo hack check --feature-powerset`)
//! because a Rust test cannot cheaply invoke cargo on its own workspace.
//! What this suite proves is the bookkeeping behind it: every feature the
//! three manifests declare is either in the compiled set the ADR
//! documents, or is documented as mutually exclusive with another feature
//! (and then the pair is symmetric and never claimed as checked). It also
//! proves the hot-reload gate at the source: `subsecond` is an optional
//! dependency reachable through exactly one feature, and the other two
//! manifests never mention it.

use std::fs;
use std::path::{Path, PathBuf};

/// The three crates the G20 powerset covers, with their manifests.
const MANIFESTS: [(&str, &str); 3] = [
    ("alacer", "crates/alacer/Cargo.toml"),
    ("alacer-platform", "crates/alacer-platform/Cargo.toml"),
    ("alacer-core", "crates/alacer-core/Cargo.toml"),
];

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

/// The `[features]` table as `(name, raw value)` pairs. Multi-line arrays
/// are joined until their brackets balance.
fn features(manifest: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let mut in_features = false;
    let mut pending: Option<(String, String)> = None;
    for line in manifest.lines() {
        let trimmed = line.trim();
        if let Some((name, mut value)) = pending.take() {
            value.push(' ');
            value.push_str(trimmed);
            if value.matches('[').count() == value.matches(']').count() {
                out.push((name, value));
            } else {
                pending = Some((name, value));
            }
            continue;
        }
        if trimmed.starts_with('[') {
            in_features = trimmed == "[features]";
            continue;
        }
        if !in_features || trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let Some((name, value)) = trimmed.split_once('=') else {
            continue;
        };
        let name = name.trim().to_string();
        let value = value.trim().to_string();
        if value.matches('[').count() == value.matches(']').count() {
            out.push((name, value));
        } else {
            pending = Some((name, value));
        }
    }
    assert!(pending.is_none(), "unterminated feature array");
    out
}

/// One row of the ADR's feature matrix: `(crate, feature, checked, exclusive)`.
fn adr_rows() -> Vec<(String, String, bool, String)> {
    let adr = read("docs/adr/ADR-0210-m184-scope.md");
    let mut rows = Vec::new();
    for line in adr.lines() {
        let cells: Vec<&str> = line
            .trim()
            .trim_matches('|')
            .split('|')
            .map(str::trim)
            .collect();
        if cells.len() != 5 {
            continue;
        }
        let krate = cells[0];
        if !krate.starts_with("alacer") {
            continue;
        }
        let checked = match cells[3] {
            "yes" => true,
            "no" => false,
            other => panic!("{krate} {}: bad powerset cell {other:?}", cells[1]),
        };
        rows.push((
            krate.to_string(),
            cells[1].to_string(),
            checked,
            cells[4].to_string(),
        ));
    }
    rows
}

fn row_for(rows: &[(String, String, bool, String)], krate: &str, feature: &str) -> usize {
    let hits: Vec<usize> = rows
        .iter()
        .enumerate()
        .filter(|(_, row)| row.0 == krate && row.1 == feature)
        .map(|(index, _)| index)
        .collect();
    assert_eq!(
        hits.len(),
        1,
        "{krate}/{feature} has exactly one row in the ADR's feature matrix"
    );
    hits[0]
}

#[test]
fn every_declared_feature_is_checked_or_documented_as_mutually_exclusive() {
    let rows = adr_rows();
    for (krate, path) in MANIFESTS {
        for (feature, _) in features(&read(path)) {
            let index = row_for(&rows, krate, &feature);
            let (_, _, checked, ref exclusive) = rows[index];
            if checked {
                continue;
            }
            assert_ne!(
                exclusive, "none",
                "{krate}/{feature} is not in the powerset and names no exclusive partner"
            );
            let partner = row_for(&rows, krate, exclusive);
            assert!(
                !rows[partner].2,
                "{krate}/{exclusive} is claimed checked but is exclusive with {feature}"
            );
            assert_eq!(
                rows[partner].3, feature,
                "the exclusion {krate}/{feature} <-> {krate}/{exclusive} is symmetric"
            );
        }
    }
}

#[test]
fn the_adr_matrix_names_only_real_features() {
    let rows = adr_rows();
    for (krate, feature, _, _) in &rows {
        let (_, path) = MANIFESTS
            .iter()
            .find(|(name, _)| *name == krate.as_str())
            .unwrap_or_else(|| panic!("{krate} is not one of the three powerset crates"));
        let declared: Vec<String> = features(&read(path))
            .into_iter()
            .map(|(name, _)| name)
            .collect();
        assert!(
            declared.contains(feature),
            "{krate}/{feature} is documented but not declared"
        );
    }
}

#[test]
fn subsecond_is_reachable_only_through_hot_reload() {
    let facade = read("crates/alacer/Cargo.toml");
    let declared = features(&facade);
    let hot: Vec<&(String, String)> = declared
        .iter()
        .filter(|(name, _)| name == "hot-reload")
        .collect();
    assert_eq!(hot.len(), 1, "the facade declares hot-reload");
    assert!(
        hot[0].1.contains("dep:subsecond"),
        "hot-reload enables the optional subsecond dependency"
    );
    for (name, value) in &declared {
        if name != "hot-reload" {
            assert!(
                !value.contains("subsecond"),
                "{name} must not enable subsecond"
            );
        }
    }
    let mut in_dependencies = false;
    let mut subsecond_line = None;
    for line in facade.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with('[') {
            in_dependencies = trimmed == "[dependencies]";
            continue;
        }
        if in_dependencies && trimmed.starts_with("subsecond") {
            subsecond_line = Some(trimmed.to_string());
        }
    }
    let subsecond_line = subsecond_line.expect("the facade depends on subsecond");
    assert!(
        subsecond_line.contains("optional = true"),
        "subsecond is optional in the facade: {subsecond_line}"
    );
    for (krate, path) in MANIFESTS {
        if krate == "alacer" {
            continue;
        }
        assert!(
            !read(path).contains("subsecond"),
            "{krate} never names subsecond"
        );
    }
}

#[test]
fn the_adr_records_the_powerset_and_the_tree_proofs() {
    let adr = read("docs/adr/ADR-0210-m184-scope.md");
    for needle in [
        "cargo hack check --feature-powerset -p alacer -p alacer-platform -p alacer-core",
        "cargo tree -p alacer --no-default-features -e normal | grep subsecond",
        "cargo tree -p alacer --no-default-features --features hot-reload -e normal | grep subsecond",
        "subsecond v0.7.10",
        "no output; grep exits 1",
    ] {
        assert!(adr.contains(needle), "the ADR records {needle:?}");
    }
}
