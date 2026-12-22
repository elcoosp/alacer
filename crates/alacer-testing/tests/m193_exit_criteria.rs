#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]
//! M193 exit-criteria integration tests (§11.5, ADR-0262): the publish
//! metadata.
//!
//! A crate that cannot be published is not shipped: each of the twelve
//! manifests must carry the shared identity (license, authors, repository,
//! keywords, categories, readme), its own description, and a docs.rs block
//! that documents every feature. The registry itself (name reservation) is a
//! human step recorded in `docs/production/publishing.md`, never claimed.

use std::path::{Path, PathBuf};
use std::process::Command;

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

fn manifests() -> Vec<(String, String)> {
    let mut out = Vec::new();
    for entry in std::fs::read_dir(repo_root().join("crates")).expect("the crates directory") {
        let path = entry.expect("a readable entry").path();
        if path.is_dir() && path.join("Cargo.toml").is_file() {
            let name = path
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .to_string();
            out.push((name.clone(), read(&format!("crates/{name}/Cargo.toml"))));
        }
    }
    out.sort();
    out
}

#[test]
fn every_manifest_carries_the_publish_metadata() {
    let manifests = manifests();
    assert_eq!(manifests.len(), 12, "the twelve workspace crates");
    for (name, text) in manifests {
        assert!(text.contains("description = "), "{name} has a description");
        for inherited in [
            "license",
            "authors",
            "repository",
            "keywords",
            "categories",
            "readme",
        ] {
            assert!(
                text.contains(&format!("{inherited}.workspace = true")),
                "{name} inherits {inherited}"
            );
        }
        assert!(
            text.contains("[package.metadata.docs.rs]"),
            "{name} carries the docs.rs block"
        );
        assert!(
            text.contains("all-features = true"),
            "{name} documents every feature"
        );
        assert!(text.contains("docsrs"), "{name} marks its docsrs cfg");
    }
}

#[test]
fn the_platform_crates_list_the_targets_they_document() {
    // The rule: a crate whose source branches on cfg(target_os) lists the
    // platforms it documents. This is what docs.rs builds.
    for (name, text) in manifests() {
        let source: String = std::fs::read_dir(repo_root().join(format!("crates/{name}/src")))
            .expect("the crate src")
            .filter_map(|entry| entry.ok().map(|entry| entry.path()))
            .filter(|path| path.extension().is_some_and(|ext| ext == "rs"))
            .map(|path| std::fs::read_to_string(path).unwrap_or_default())
            .collect();
        if source.contains("target_os = ") {
            assert!(
                text.contains("targets = ["),
                "{name} branches on target_os and lists docs targets"
            );
        }
    }
}

#[test]
fn the_metadata_lint_is_green_and_tested() {
    // The scripts need tomllib (3.11+); the newest available python runs them.
    let output = Command::new("sh")
        .args(["-c", "py=$(command -v python3.13 || command -v python3.12 || command -v python3.11 || command -v python3); exec \"$py\" scripts/check_metadata.py"])
        .current_dir(repo_root())
        .output()
        .expect("python3 runs the metadata lint");
    assert!(
        output.status.success(),
        "check_metadata.py failed: {}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let test = Command::new("sh")
        .args(["-c", "py=$(command -v python3.13 || command -v python3.12 || command -v python3.11 || command -v python3); exec \"$py\" scripts/test_check_metadata.py"])
        .current_dir(repo_root())
        .output()
        .expect("python3 runs the unit suite");
    assert!(
        test.status.success(),
        "{}",
        String::from_utf8_lossy(&test.stderr)
    );
}

#[test]
fn the_registry_step_is_documented_as_human() {
    let doc = read("docs/production/publishing.md");
    assert!(doc.contains("[H]"), "name reservation is marked human");
    for name in [
        "alacer",
        "alacer-core",
        "alacer-macro",
        "alacer-layout",
        "alacer-text",
        "alacer-render",
        "alacer-a11y",
        "alacer-view",
        "alacer-widgets",
        "alacer-platform",
        "alacer-testing",
        "alacer-inspect",
    ] {
        assert!(doc.contains(name), "the doc names {name}");
    }
    assert!(
        doc.contains("cargo search"),
        "the doc gives the availability command"
    );
}

#[test]
fn the_scope_adr_exists() {
    let adr = repo_root().join("docs/adr/ADR-0262-m193-scope.md");
    assert!(adr.is_file(), "M193's scope ADR is committed");
}
