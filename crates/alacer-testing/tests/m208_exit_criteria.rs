#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]
//! M208 exit-criteria integration tests (§11.5, ADR-0276): X11/Wayland
//! depth and the primary selection.
//!
//! The primary selection is the second clipboard: the last selection,
//! pasted by a middle click. The common API has no such slot on macOS or
//! Windows, so the seam's door is provided (refuse honestly) and the
//! memory engine implements it for testing. The arboard adapter is
//! Linux-only and not compiled on this host: the ADR labels the live leg.

use alacer_core::clipboard::{ClipboardSeam, MemoryClipboard};
use alacer_platform::clipboard::ArboardClipboard;

#[test]
fn the_primary_selection_is_a_second_slot() {
    let clipboard = MemoryClipboard::default();
    assert!(clipboard.write_text("copied"));
    assert!(clipboard.write_primary("selected"));
    assert_eq!(
        clipboard.read_text().as_deref(),
        Some("copied"),
        "paste reads the clipboard"
    );
    assert_eq!(
        clipboard.read_primary().as_deref(),
        Some("selected"),
        "middle-click reads the primary selection"
    );
    clipboard.clear();
    assert_eq!(clipboard.read_text(), None);
}

#[test]
fn a_platform_without_primary_selection_refuses_honestly() {
    // The provided defaults: no primary selection is a named no, not a panic.
    struct Bare;
    impl ClipboardSeam for Bare {
        fn read_text(&self) -> Option<String> {
            None
        }
        fn write_text(&self, _text: &str) -> bool {
            false
        }
    }
    let bare = Bare;
    assert_eq!(bare.read_primary(), None);
    assert!(
        !bare.write_primary("x"),
        "no primary selection means the write is refused"
    );
}

#[test]
fn the_linux_adapter_is_cfg_gated_and_documented() {
    let source = std::fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../crates/alacer-platform/src/clipboard.rs"),
    )
    .expect("the adapter source");
    assert!(
        source.contains(r#"#[cfg(target_os = "linux")]"#),
        "the primary arm is Linux-only"
    );
    assert!(
        source.contains("LinuxClipboardKind::Primary"),
        "it names the primary selection"
    );
    let _ = ArboardClipboard::new();
}

#[test]
fn the_scope_adr_exists() {
    assert!(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../docs/adr/ADR-0276-m208-scope.md")
            .is_file()
    );
}
