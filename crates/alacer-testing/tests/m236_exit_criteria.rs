#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]
//! M236 exit-criteria integration tests (§11.5, ADR-0275): the Windows
//! installer.
//!
//! The MSI is built on Windows with the `WiX` toolset; the signing is a human
//! leg. The machine half is the `WiX` source and the runbook: a stable
//! upgrade code, a major-upgrade rule, a shortcut, and the real signing
//! commands, none of them claimed to have run.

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
fn the_wix_source_is_a_complete_product() {
    let wxs = read("wix/main.wxs");
    for fragment in [
        "<Product",
        "UpgradeCode=",
        "<MajorUpgrade",
        "<Package",
        "<Feature",
        "<Shortcut",
        "<Directory",
        "$(var.Version)",
    ] {
        assert!(
            wxs.contains(fragment),
            "the `WiX` source declares {fragment}"
        );
    }
    assert!(
        wxs.matches("<Product").count() == 1 && wxs.matches("</Product>").count() == 1,
        "one product"
    );
    assert!(
        wxs.contains("xmlns=\"http://schemas.microsoft.com/wix/2006/wi\""),
        "WiX v3 namespace"
    );
}

#[test]
fn the_runbook_names_the_real_commands_and_the_human_leg() {
    let runbook = read("docs/production/windows-installer.md");
    for fragment in ["cargo wix", "signtool sign", "signtool verify", "[H]"] {
        assert!(runbook.contains(fragment), "the runbook names {fragment}");
    }
}

#[test]
fn the_scope_adr_exists() {
    let adr = repo_root().join("docs/adr/ADR-0275-m236-scope.md");
    assert!(adr.is_file(), "M236's scope ADR is committed");
}
