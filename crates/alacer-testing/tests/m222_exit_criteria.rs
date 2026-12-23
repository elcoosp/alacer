#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]
//! M222 exit-criteria integration tests (§11.5, ADR-0277): clipboard
//! formats beyond text.
//!
//! An image on the clipboard is RGBA8 at the seam and the OS's own type at
//! the engine (`NSPasteboard` TIFF/PNG on macOS). The seam validates the
//! buffer (no truncated paste), the memory engine stores it, and the
//! arboard adapter maps it - compiled on every OS.

use alacer_core::clipboard::{ClipboardImage, ClipboardSeam, MemoryClipboard};

fn pixel_image() -> ClipboardImage {
    // 2x2 red.
    ClipboardImage::new(2, 2, vec![255, 0, 0, 255].repeat(4)).expect("4 pixels")
}

#[test]
fn an_image_round_trips_beside_the_text() {
    let clipboard = MemoryClipboard::default();
    assert!(clipboard.write_text("caption"));
    assert!(clipboard.write_image(&pixel_image()));
    assert_eq!(
        clipboard.read_text().as_deref(),
        Some("caption"),
        "text survives"
    );
    let image = clipboard.read_image().expect("the image is there");
    assert_eq!((image.width, image.height), (2, 2));
    assert_eq!(image.rgba.len(), 2 * 2 * 4);
}

#[test]
fn a_malformed_buffer_is_refused_not_truncated() {
    assert!(
        ClipboardImage::new(2, 2, vec![0; 15]).is_none(),
        "too short"
    );
    assert!(ClipboardImage::new(2, 2, vec![0; 17]).is_none(), "too long");
    assert!(ClipboardImage::new(0, 2, vec![]).is_none(), "empty");
    assert!(ClipboardImage::new(2, 2, vec![0; 16]).is_some());
}

#[test]
fn the_engine_maps_the_os_image_type() {
    let source = std::fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../crates/alacer-platform/src/clipboard.rs"),
    )
    .expect("the adapter source");
    assert!(source.contains("get_image()"), "reads the OS image");
    assert!(source.contains("set_image("), "writes the OS image");
    assert!(
        source.contains("arboard::ImageData"),
        "the adapter's own image type, not a parallel one"
    );
}

#[test]
fn the_scope_adr_exists() {
    assert!(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../docs/adr/ADR-0277-m222-scope.md")
            .is_file()
    );
}
