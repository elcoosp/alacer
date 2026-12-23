#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]
//! M223 exit-criteria integration tests (§11.5, ADR-0273): macOS window
//! chrome.
//!
//! The titlebar style and the forced dark chrome are configuration that maps
//! onto winit's macOS attributes at the one `attributes()` door. What the
//! `NSWindow` then draws (traffic lights over content, the dark material) is a
//! manual check on a real display - the suite pins the machine half: the
//! config round-trip and the exact mapping, style by style.

use std::path::{Path, PathBuf};

use alacer_platform::{TitlebarStyle, WindowConfig};

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .expect("the workspace root is reachable from the testing crate")
}

fn platform_source() -> String {
    std::fs::read_to_string(repo_root().join("crates/alacer-platform/src/lib.rs"))
        .expect("the platform source is readable")
}

#[test]
fn the_config_carries_the_titlebar_and_round_trips() {
    let default = WindowConfig::default();
    assert_eq!(
        default.titlebar(),
        TitlebarStyle::Visible,
        "the standard chrome is the default"
    );
    assert!(
        !default.dark_titlebar(),
        "the system appearance is the default"
    );
    for style in [
        TitlebarStyle::Visible,
        TitlebarStyle::Transparent,
        TitlebarStyle::Hidden,
        TitlebarStyle::Overlay,
    ] {
        assert_eq!(
            WindowConfig::default().with_titlebar(style).titlebar(),
            style
        );
    }
    assert!(
        WindowConfig::default()
            .with_dark_titlebar(true)
            .dark_titlebar()
    );
}

#[test]
fn each_style_maps_to_the_documented_macos_attributes() {
    let source = platform_source();
    let start = source
        .find("// M223 (ADR-0273)")
        .expect("the mapping is documented at the door");
    let arm = &source[start..start + 1600];
    assert!(
        arm.contains(r#"#[cfg(target_os = "macos")]"#),
        "the mapping is macOS-only"
    );
    assert!(
        arm.contains("with_titlebar_transparent(true)"),
        "the transparent style"
    );
    assert!(
        arm.contains("with_titlebar_hidden(true)"),
        "the hidden style"
    );
    assert!(
        arm.contains("with_titlebar_buttons_hidden(true)"),
        "the overlay style"
    );
    assert!(
        arm.contains("with_fullsize_content_view(true)"),
        "content reaches under the bar"
    );
    assert!(
        arm.contains("with_theme(Some(winit::window::Theme::Dark))"),
        "the forced dark chrome"
    );
    assert!(
        arm.contains("TitlebarStyle::Visible => attributes"),
        "the default style applies nothing"
    );
}

#[test]
fn the_manual_leg_is_labelled() {
    let adr = std::fs::read_to_string(repo_root().join("docs/adr/ADR-0273-m223-scope.md"))
        .expect("the scope ADR is committed");
    assert!(
        adr.contains("[H]"),
        "the live NSWindow check is a human leg"
    );
    assert!(adr.contains("UNVERIFIED"), "and it is not claimed");
}

#[test]
fn the_scope_adr_exists() {
    let adr = repo_root().join("docs/adr/ADR-0273-m223-scope.md");
    assert!(adr.is_file(), "M223's scope ADR is committed");
}
