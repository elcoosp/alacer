#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]
//! M267 exit criteria (ADR-0233): SVG icons and raster formats.
//!
//! The milestone adopts three cores rather than writing a parser or a
//! decoder (A2/A5): `usvg` parses SVG, `resvg` rasterizes it through
//! `tiny-skia`, and `image` decodes PNG/JPEG. What this suite proves is the
//! composition: an SVG becomes a non-empty pixmap at the requested size, the
//! bounded cache reuses the same key (the same pointer, a counted hit), a
//! malformed SVG is a named refusal rather than a panic, both raster formats
//! decode, and both frames match their blessed snapshots.

use alacer_testing::TestHarness;
use alacer_widgets::{BoxedWidget as _, Button, Column, Icon, IconError, IconName, Row};
use std::sync::Arc;

/// The PNG fixture: an 8×8 orange square with one transparent corner.
const PNG: &[u8] = include_bytes!("fixtures/m267/marker.png");
/// The JPEG fixture: the same square encoded lossily (no alpha).
const JPEG: &[u8] = include_bytes!("fixtures/m267/marker.jpg");

#[test]
fn m267_svg_parses_and_rasterizes_to_non_empty_pixels() {
    for icon in IconName::ALL {
        let raster = Icon::themed(icon)
            .raster_at(48, 32)
            .expect("the themed SVG rasterizes");
        assert_eq!((raster.width(), raster.height()), (48, 32));
        assert!(
            raster.has_visible_pixels(),
            "{} rasterized to an empty pixmap",
            icon.name()
        );
    }
}

#[test]
fn m267_the_cache_reuses_the_same_key() {
    let icon = Icon::themed(IconName::Search);
    let first = icon.raster_at(20, 20).expect("rasterizes");
    let second = icon.raster_at(20, 20).expect("rasterizes");
    assert!(
        Arc::ptr_eq(&first, &second),
        "the same (source hash, size) key answers the same raster"
    );
    let stats = icon.cache_stats();
    assert_eq!(stats.hits, 1, "the second lookup is a counted hit");
    assert_eq!(stats.misses, 1);
    assert_eq!(stats.entries, 1);

    // A different size is a different key: a miss, a second entry.
    let other = icon.raster_at(24, 20).expect("rasterizes");
    assert!(!Arc::ptr_eq(&first, &other));
    assert_eq!(icon.cache_stats().misses, 2);
}

#[test]
fn m267_an_invalid_svg_is_a_named_refusal_never_a_panic() {
    let icon = Icon::svg("Broken", "<svg><path d=/>");
    let error = icon.raster_at(16, 16).expect_err("refuses");
    assert!(matches!(error, IconError::Svg(_)), "got {error:?}");
}

#[test]
fn m267_png_and_jpeg_decode() {
    for (format, bytes) in [("PNG", PNG), ("JPEG", JPEG)] {
        let raster = Icon::raster(format, bytes)
            .raster_at(8, 8)
            .unwrap_or_else(|error| panic!("{format} decodes: {error}"));
        assert_eq!(
            (raster.width(), raster.height()),
            (8, 8),
            "{format} keeps its encoded dimensions"
        );
        assert!(raster.has_visible_pixels(), "{format} decoded to nothing");
    }
}

#[test]
fn m267_the_svg_icon_frame_matches_its_snapshot() {
    let _guard = alacer_core::flux::batch_test_lock();
    let mut harness = TestHarness::new(320.0, 120.0);
    let root = harness.mount(Column::new().gap(6.0).padding(8.0).boxed());
    let strip = harness.add_child(root, Row::new().gap(8.0).boxed());
    for icon in IconName::ALL {
        let _ = harness.add_child(strip, Icon::themed(icon).size(32.0, 32.0).boxed());
    }
    // The themed set used by a control: the button leads its label with the
    // same SVG source, tinted at paint time.
    let _ = harness.add_child(root, Button::new("Search").icon(IconName::Search).boxed());
    harness.settle();
    harness.snapshot("m267_svg_icons");
}

#[test]
fn m267_the_raster_frame_matches_its_snapshot() {
    let _guard = alacer_core::flux::batch_test_lock();
    let mut harness = TestHarness::new(200.0, 100.0);
    let root = harness.mount(Column::new().gap(6.0).padding(8.0).boxed());
    let _ = harness.add_child(
        root,
        Icon::raster("PNG marker", PNG).size(64.0, 32.0).boxed(),
    );
    let _ = harness.add_child(
        root,
        Icon::raster("JPEG marker", JPEG).size(64.0, 32.0).boxed(),
    );
    harness.settle();
    harness.snapshot("m267_raster_icons");
}
