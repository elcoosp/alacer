#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]
//! M224 exit-criteria integration tests (§11.5, ADR-0272): the macOS app
//! bundle.
//!
//! The bundle is a directory contract and the signing is a human step. The
//! suite pins the machine half: the script builds the layout the OS reads,
//! the plist carries the identity and the accessibility usage description,
//! and the runbook names the real signing/notarization commands without
//! claiming they ran.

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
fn the_bundle_script_builds_the_directory_contract() {
    let script = read("scripts/bundle_macos.sh");
    for fragment in [
        "Contents/MacOS",
        "Contents/Resources",
        "Contents/Info.plist",
        "cargo build --release",
        "cargo",
    ] {
        assert!(script.contains(fragment), "the bundler carries {fragment}");
    }
    assert!(
        script.contains("@VERSION@") && script.contains("Cargo.toml"),
        "the version is the workspace's, not a literal"
    );
    let mode = std::fs::metadata(repo_root().join("scripts/bundle_macos.sh"))
        .expect("the script exists")
        .permissions();
    use std::os::unix::fs::PermissionsExt as _;
    assert!(mode.mode() & 0o111 != 0, "the script is executable");
}

#[test]
fn the_plist_carries_the_identity_and_the_a11y_description() {
    let plist = read("scripts/macos/Info.plist");
    for key in [
        "CFBundleIdentifier",
        "CFBundleExecutable",
        "CFBundleShortVersionString",
        "NSHighResolutionCapable",
        "NSAccessibilityUsageDescription",
        "LSMinimumSystemVersion",
    ] {
        assert!(plist.contains(key), "the plist declares {key}");
    }
    assert!(
        plist.contains("@APP_NAME@") && plist.contains("@EXECUTABLE@"),
        "the plist is a template the script fills"
    );
}

#[test]
fn the_runbook_names_the_real_human_commands() {
    let runbook = read("docs/production/macos-bundle.md");
    for fragment in [
        "codesign --force --options runtime",
        "notarytool submit",
        "stapler staple",
        "spctl --assess",
        "[H]",
        "blocked",
    ] {
        assert!(runbook.contains(fragment), "the runbook names {fragment}");
    }
}

#[test]
fn the_scope_adr_exists() {
    let adr = repo_root().join("docs/adr/ADR-0272-m224-scope.md");
    assert!(adr.is_file(), "M224's scope ADR is committed");
}
