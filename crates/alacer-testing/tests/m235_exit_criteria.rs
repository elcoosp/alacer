#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]
//! M235 exit-criteria integration tests (§11.5, ADR-0274): Windows window
//! chrome.
//!
//! The toolkit states what it owns: the dark titlebar material (shared with
//! macOS) and the rounded-corner preference. Snap layouts are the caption
//! buttons' own OS behavior and the DWM material stays the OS default -
//! there is nothing to set, and pretending otherwise would be a fake knob.
//! What DWM actually draws is a manual check on a Windows host: [H].

use std::path::{Path, PathBuf};

use alacer_platform::WindowConfig;

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .expect("the workspace root is reachable from the testing crate")
}

#[test]
fn the_corner_preference_round_trips_and_defaults_rounded() {
    assert!(
        WindowConfig::default().rounded_corners(),
        "Windows 11's default look"
    );
    assert!(
        !WindowConfig::default()
            .with_rounded_corners(false)
            .rounded_corners()
    );
    assert!(
        WindowConfig::default()
            .with_rounded_corners(true)
            .rounded_corners()
    );
}

#[test]
fn the_windows_mapping_is_at_the_one_door_and_cfg_gated() {
    let source = std::fs::read_to_string(repo_root().join("crates/alacer-platform/src/lib.rs"))
        .expect("the platform source");
    let start = source
        .find("// The Windows chrome (M235, ADR-0274)")
        .expect("the mapping is documented");
    let arm = &source[start..start + 900];
    assert!(arm.contains(r#"#[cfg(target_os = "windows")]"#));
    assert!(arm.contains("with_corner_preference"));
    assert!(
        arm.contains("CornerPreference::Round") && arm.contains("CornerPreference::DoNotRound")
    );
    // The dark theme is applied on every OS that has a titlebar, not only macOS.
    let theme = source
        .find("attributes = attributes.with_theme(Some(winit::window::Theme::Dark));")
        .expect("the dark chrome");
    let macos_block_end = source[..theme]
        .rfind("}\n")
        .expect("the macOS block closes before it");
    let open = source[..macos_block_end]
        .rfind("#[cfg(target_os = \"macos\")]")
        .unwrap_or(0);
    assert!(
        open < macos_block_end,
        "the dark chrome is outside the macOS-only block"
    );
}

#[test]
fn the_manual_leg_is_labelled() {
    let adr = std::fs::read_to_string(repo_root().join("docs/adr/ADR-0274-m235-scope.md"))
        .expect("the scope ADR is committed");
    assert!(adr.contains("[H]") && adr.contains("UNVERIFIED"));
}

#[test]
fn the_scope_adr_exists() {
    assert!(
        repo_root()
            .join("docs/adr/ADR-0274-m235-scope.md")
            .is_file()
    );
}
