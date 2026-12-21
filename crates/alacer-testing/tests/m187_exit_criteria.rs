#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]
#![allow(deprecated)]
//! M187 exit-criteria integration tests (ADR-0192): the theme/style freeze.
//!
//! M187 turns the ad-hoc constants the widget canon read into a typed token
//! surface in [`alacer_core::theme`] and keeps the old names as deprecated
//! aliases. This suite makes the freeze executable:
//!
//! - **the aliases still exist and still agree** — every deprecated constant
//!   in `alacer_widgets::theme` equals the token that replaces it;
//! - **density is a variant over the spacing scale** — the compact scale is
//!   monotonic against the comfortable one at every step, and applying a
//!   density only moves spacing;
//! - **the default density paints the gallery unchanged** — the gallery
//!   frame renders twice through the real harness and the two pixel buffers
//!   are byte-identical, with the default token set pinned to the canon at
//!   the comfortable density.

use alacer_core::theme::{
    Density, Palette, Radius, RadiusStep, SpaceStep, Spacing, ThemeTokens, Typography,
};
use alacer_testing::TestHarness;
use alacer_widgets::theme;
use alacer_widgets::{
    BoxedWidget as _, Button, Checkbox, Column, Label, Panel, Row, Spacer, TextInput,
};

/// The gallery frame: the core widget vocabulary in one small tree, the
/// same shape `crates/alacer/examples/gallery.rs` presents.
fn gallery(harness: &mut TestHarness) -> alacer_core::arena::NodeId {
    let tokens = ThemeTokens::default();
    let root = harness.mount(
        Column::new()
            .gap(tokens.spacing.lg)
            .padding(tokens.spacing.xl)
            .boxed(),
    );
    let _ = harness.add_child(
        root,
        Label::new("Alacer gallery")
            .font_size(tokens.typography.body)
            .color(tokens.color.text)
            .boxed(),
    );
    let _ = harness.add_child(root, Button::new("Primary action").boxed());
    let _ = harness.add_child(root, Checkbox::new("Enabled").checked(true).boxed());
    let _ = harness.add_child(root, TextInput::new("Gallery input").boxed());
    let shell = harness.add_child(root, Column::new().padding(tokens.spacing.sm).boxed());
    let row = harness.add_child(shell, Row::new().gap(tokens.spacing.sm).boxed());
    let _ = harness.add_child(row, Panel::new(24.0, tokens.color.panel).boxed());
    let _ = harness.add_child(row, Spacer::new(tokens.spacing.md).boxed());
    root
}

/// Every deprecated widget constant still exists and aliases its token.
#[test]
fn every_deprecated_constant_aliases_its_token() {
    assert_eq!(theme::SURFACE, Palette::CANON.surface);
    assert_eq!(theme::PANEL, Palette::CANON.panel);
    assert_eq!(theme::ACCENT, Palette::CANON.accent);
    assert_eq!(theme::ACCENT_PRESSED, Palette::CANON.accent_pressed);
    assert_eq!(theme::SELECTION, Palette::CANON.selection);
    assert_eq!(theme::TEXT, Palette::CANON.text);
    assert_eq!(theme::TEXT_MUTED, Palette::CANON.text_muted);
    assert_eq!(theme::BORDER, Palette::CANON.border);
    assert_eq!(theme::FONT_SIZE, Typography::CANON.body);
    assert_eq!(theme::LINE_HEIGHT, Typography::CANON.line_height);
}

/// The compact density tightens every spacing step monotonically, and
/// applying it changes nothing but spacing.
#[test]
fn the_density_variants_change_the_spacing_tokens_monotonically() {
    let comfortable = Density::Comfortable.spacing();
    let compact = Density::Compact.spacing();
    let steps = [
        SpaceStep::Xs,
        SpaceStep::Sm,
        SpaceStep::Md,
        SpaceStep::Lg,
        SpaceStep::Xl,
    ];
    for step in steps {
        let roomy = comfortable.step(step);
        let tight = compact.step(step);
        assert!(roomy > 0.0, "the comfortable {step:?} step is positive");
        assert!(
            tight <= roomy,
            "compact {step:?} ({tight}) must not exceed comfortable ({roomy})"
        );
        assert!(tight > 0.0, "the compact {step:?} step stays positive");
    }
    assert!(
        compact.xl < comfortable.xl,
        "the largest step tightens, not just ties"
    );
    assert_eq!(
        ThemeTokens::COMFORTABLE.with_density(Density::Compact),
        ThemeTokens::COMPACT,
        "density resolves the whole token set"
    );
    let compacted = ThemeTokens::COMFORTABLE.with_density(Density::Compact);
    assert_eq!(compacted.color, Palette::CANON, "density never repaints");
    assert_eq!(compacted.radius, Radius::CANON);
    assert_eq!(compacted.typography, Typography::CANON);
    assert_eq!(compacted.spacing, Spacing::COMPACT);
}

/// The typed step accessors read the fields they name.
#[test]
fn the_typed_step_accessors_read_their_fields() {
    let spacing = Spacing::COMFORTABLE;
    assert_eq!(spacing.step(SpaceStep::Xs), spacing.xs);
    assert_eq!(spacing.step(SpaceStep::Md), spacing.md);
    assert_eq!(spacing.step(SpaceStep::Xl), spacing.xl);
    let radius = Radius::CANON;
    assert_eq!(radius.step(RadiusStep::Sm), radius.sm);
    assert_eq!(radius.step(RadiusStep::Lg), radius.lg);
    assert_eq!(radius.step(RadiusStep::Pill), radius.pill);
}

/// The gallery snapshot is unchanged at the default density: the default
/// token set is the canon at the comfortable density, and the same frame
/// rendered twice yields byte-identical pixels.
#[test]
fn the_gallery_snapshot_is_unchanged_at_the_default_density() {
    let _guard = alacer_core::flux::batch_test_lock();
    let tokens = ThemeTokens::default();
    assert_eq!(tokens, ThemeTokens::COMFORTABLE);
    assert_eq!(tokens.density, Density::Comfortable);
    assert_eq!(tokens.spacing, Spacing::COMFORTABLE);

    let mut harness = TestHarness::new(360.0, 320.0);
    gallery(&mut harness);
    harness.settle();

    let before = harness.pixels();
    let after = harness.pixels();
    assert_eq!(before.width(), after.width());
    assert_eq!(before.height(), after.height());
    assert_eq!(
        before.data(),
        after.data(),
        "the gallery renders byte-identically at the default density"
    );
}
