#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]
//! M202 exit-criteria integration tests (§11.5, ADR-0264): the license and
//! provenance audit.
//!
//! The project is MIT OR Apache-2.0 and composes dozens of adopted cores;
//! the NOTICE is the published record of both. This suite keeps it true:
//! the notice names both licenses and the provenance table, the manifests
//! agree with it, the deny policy carries its MPL decision with a reason,
//! and the provenance lint is green on the tree.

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

#[test]
fn the_notice_names_both_licenses_and_the_provenance() {
    let notice = read("NOTICE");
    for fragment in [
        "MIT License",
        "Apache License",
        "Version 2.0",
        "Provenance",
        "reactive_graph",
        "taffy",
        "parley",
        "accesskit",
        "winit",
        "wgpu",
    ] {
        assert!(notice.contains(fragment), "NOTICE names {fragment}");
    }
}

#[test]
fn every_workspace_crate_declares_the_dual_license() {
    let manifest = read("Cargo.toml");
    assert!(
        manifest.contains("license = \"MIT OR Apache-2.0\""),
        "the workspace declares the dual license once"
    );
    for crate_name in [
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
        let text = read(&format!("crates/{crate_name}/Cargo.toml"));
        assert!(
            text.contains("license.workspace = true")
                || text.contains("license = \"MIT OR Apache-2.0\""),
            "{crate_name} inherits the dual license"
        );
    }
}

#[test]
fn the_mpl_decision_is_documented_in_the_deny_policy() {
    let deny = read("deny.toml");
    let index = deny.find("\"MPL-2.0\"").expect("MPL-2.0 is allowed");
    let context = &deny[index.saturating_sub(600)..index];
    assert!(
        context.contains("ADR-0264") && context.contains("file-level"),
        "the MPL allowance carries its reason (file-level copyleft, unmodified deps)"
    );
}

#[test]
fn the_provenance_lint_is_green() {
    let output = Command::new("python3")
        .arg("scripts/check_provenance.py")
        .current_dir(repo_root())
        .output()
        .expect("python3 runs the provenance lint");
    assert!(
        output.status.success(),
        "check_provenance.py failed: {}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(
        String::from_utf8_lossy(&output.stdout).contains("provenance green"),
        "the lint reports its verdict"
    );
}

#[test]
fn the_scope_adr_exists() {
    let adr = repo_root().join("docs/adr/ADR-0264-m202-scope.md");
    assert!(adr.is_file(), "M202's scope ADR is committed");
}
