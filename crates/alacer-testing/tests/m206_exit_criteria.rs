#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]
//! M206 exit criteria (ADR-0256): fractional scaling and pixel snapping.
//!
//! - the snapping rule: a rect's edges round independently and the extent is
//!   derived from them, so two rects sharing a logical edge share the physical
//!   one at every scale (no seam, no double-covered column);
//! - glyph origins land on the pixel grid at fractional scales while the font
//!   size scales exactly;
//! - damage is expanded outward, so a scaled region is a superset of the exact
//!   scaled rect and covers every pixel that actually changed;
//! - the equivalence gate: at 1.0, 1.25, 4/3, 1.5, 1.75, 2.0 and 2.5 a snapped
//!   partial present is pixel-equal to a full present of the same frame, for
//!   fixed scenes and for a seeded set of generated scenes.

use std::sync::Arc;

use alacer_core::color::Color;
use alacer_core::damage::{Damage, DamageBuilder};
use alacer_core::geom::{Point, Rect, ScaleFactor, Size};
use alacer_core::num::u32_to_f32;
use alacer_core::scene::{
    Glyph, Image, ImageSampling, Primitive, Quad, SceneSnapshot, primitive_extent, scale_scene,
};
use alacer_render::SoftwareRenderer;
use alacer_testing::{
    FUZZ_VIEWPORT, FuzzGlyphs, Pixmap, SceneGenerator, TestHarness, pixel_diff_ratio,
};
use alacer_widgets::{Button, Column, Panel};

/// The scales the milestone names (4/3 is the classic 1.333… panel factor).
const SCALES: [f64; 7] = [1.0, 1.25, 4.0 / 3.0, 1.5, 1.75, 2.0, 2.5];

/// The opaque background every present rasterizes over.
const BACKGROUND: Color = Color::rgb(18, 22, 30);

/// A plain filled quad.
fn quad(rect: Rect, color: Color) -> Quad {
    Quad {
        rect,
        color,
        corner_radius: 0.0,
        border_color: Color::TRANSPARENT,
        border_width: 0.0,
        clip: None,
    }
}

/// The rect of the `index`th primitive, which the scene tests built as a quad.
fn quad_rect(scene: &SceneSnapshot, index: usize) -> Rect {
    match &scene.primitives[index] {
        Primitive::Quad(q) => q.rect,
        other => panic!("primitive {index} is not a quad: {other:?}"),
    }
}

// ----------------------------------------------------------------------
// 1. The snapping rule.
// ----------------------------------------------------------------------

#[test]
fn adjacent_rects_share_their_snapped_edge_at_every_scale() {
    // Two quads sharing the vertical edge x = 7 (and stacked on y).
    let scene = SceneSnapshot {
        primitives: vec![
            Primitive::Quad(quad(
                Rect::new(Point::new(0.0, 3.3), Size::new(7.0, 9.1)),
                Color::BLACK,
            )),
            Primitive::Quad(quad(
                Rect::new(Point::new(7.0, 3.3), Size::new(5.0, 9.1)),
                Color::WHITE,
            )),
        ],
    };
    for factor in SCALES {
        let scale = ScaleFactor::new(factor);
        let scaled = scale_scene(&scene, scale);
        let left = quad_rect(&scaled, 0);
        let right = quad_rect(&scaled, 1);
        assert_eq!(
            left.max_x(),
            right.min_x(),
            "the shared edge is one physical coordinate at {factor}"
        );
        assert_eq!(left.min_y(), right.min_y(), "shared top at {factor}");
        assert_eq!(left.max_y(), right.max_y(), "shared bottom at {factor}");
        // The extent is derived from the rounded edges, never rounded on its
        // own: width == round(right) - round(left).
        let expected_left = scale.to_physical(0.0).round();
        let expected_mid = scale.to_physical(7.0).round();
        let expected_right = scale.to_physical(12.0).round();
        assert_eq!(left.min_x(), expected_left, "left edge at {factor}");
        assert_eq!(left.max_x(), expected_mid, "middle edge at {factor}");
        assert_eq!(right.max_x(), expected_right, "right edge at {factor}");
        assert_eq!(
            left.size.width,
            expected_mid - expected_left,
            "extent derives from the edges at {factor}"
        );
    }
}

#[test]
fn glyph_origins_snap_to_the_grid_but_the_font_size_scales_exactly() {
    let origin = Point::new(13.3, 41.7);
    let size = 15.0_f32;
    let scene = SceneSnapshot {
        primitives: vec![Primitive::Glyph(Glyph {
            position: origin,
            size,
            color: Color::BLACK,
            font_id: 1,
            glyph_id: 3,
            clip: None,
        })],
    };
    for factor in SCALES {
        let scale = ScaleFactor::new(factor);
        let scaled = scale_scene(&scene, scale);
        let Primitive::Glyph(glyph) = &scaled.primitives[0] else {
            panic!("the glyph survived scaling");
        };
        assert_eq!(
            glyph.size,
            scale.to_physical(size),
            "the font size re-rasterizes exactly at {factor}"
        );
        if scale.is_fractional() {
            assert_eq!(
                glyph.position,
                scale.point_to_physical_snapped(origin),
                "the origin is the snapped one at {factor}"
            );
            assert_eq!(glyph.position.x.fract(), 0.0, "x on the grid at {factor}");
            assert_eq!(glyph.position.y.fract(), 0.0, "y on the grid at {factor}");
        } else {
            assert_eq!(
                glyph.position,
                scale.point_to_physical(origin),
                "integer factors keep the exact origin at {factor}"
            );
        }
    }
}

// ----------------------------------------------------------------------
// 2. Damage is snapped outward (a superset, never less).
// ----------------------------------------------------------------------

#[test]
fn scaled_damage_covers_the_exact_scaled_region_at_every_scale() {
    let viewport = Size::new(160.0, 120.0);
    let region = Rect::new(Point::new(10.3, 11.7), Size::new(20.4, 13.2));
    let mut builder = DamageBuilder::new();
    builder.add(region);
    let logical = builder.finish(viewport);
    assert!(!logical.is_empty());

    for factor in SCALES {
        let scale = ScaleFactor::new(factor);
        let physical_viewport = scale.size_to_physical(viewport);
        let exact = scale.rect_to_physical(region);
        let regions = logical.scaled(scale, viewport).regions(physical_viewport);
        let union = regions
            .iter()
            .copied()
            .reduce(|a, b| a.union(&b))
            .expect("one region survives the scale");

        assert!(
            union.min_x() <= exact.min_x() + 0.001
                && union.min_y() <= exact.min_y() + 0.001
                && union.max_x() >= exact.max_x() - 0.001
                && union.max_y() >= exact.max_y() - 0.001,
            "the damage is a superset of the exact scaled region at {factor}: \
             {union:?} vs {exact:?}"
        );
        if scale.is_fractional() {
            assert_eq!(union.min_x(), exact.min_x().floor(), "left floor {factor}");
            assert_eq!(union.min_y(), exact.min_y().floor(), "top floor {factor}");
            assert_eq!(union.max_x(), exact.max_x().ceil(), "right ceil {factor}");
            assert_eq!(union.max_y(), exact.max_y().ceil(), "bottom ceil {factor}");
        }
    }
}

// ----------------------------------------------------------------------
// 3. The equivalence gate: partial == full at every scale.
// ----------------------------------------------------------------------

/// The physical present extent of a logical viewport at `scale`.
fn physical_viewport(viewport: Size, scale: ScaleFactor) -> (u32, u32) {
    (
        scale.physical_px(viewport.width).max(1),
        scale.physical_px(viewport.height).max(1),
    )
}

/// A full present of `scene` at `scale`.
fn full_present(
    renderer: &mut SoftwareRenderer,
    glyphs: &mut FuzzGlyphs,
    scene: &SceneSnapshot,
    viewport: Size,
    scale: ScaleFactor,
) -> Pixmap {
    let scaled = scale_scene(scene, scale);
    let (width, height) = physical_viewport(viewport, scale);
    renderer
        .render(&scaled, width, height, BACKGROUND, glyphs)
        .expect("the full present allocates")
}

/// A partial present of `scene` at `scale` onto `frame`.
fn partial_present(
    renderer: &mut SoftwareRenderer,
    glyphs: &mut FuzzGlyphs,
    scene: &SceneSnapshot,
    frame: &mut Pixmap,
    damage: &Damage,
    scale: ScaleFactor,
) {
    let scaled = scale_scene(scene, scale);
    let physical = damage.scaled(
        scale,
        Size::new(
            scale.to_logical(u32_to_f32(frame.width())),
            scale.to_logical(u32_to_f32(frame.height())),
        ),
    );
    renderer
        .render_partial(&scaled, frame, &physical, BACKGROUND, glyphs)
        .expect("the partial present runs");
}

/// Damage over a chosen set of primitive extents, built like the pipeline's
/// own damage (logical space, real merge).
fn damage_over(scene: &SceneSnapshot, indices: &[usize], viewport: Size) -> Damage {
    let mut builder = DamageBuilder::new();
    for index in indices {
        if let Some(primitive) = scene.primitives.get(*index) {
            builder.add(primitive_extent(primitive));
        }
    }
    builder.finish(viewport)
}

/// A fixed mix of primitive kinds: adjacent fractional quads, a glyph with a
/// clip, and a premultiplied raster image.
fn mixed_scene() -> SceneSnapshot {
    let mut pixels = Vec::new();
    for (r, g, b, a) in [
        (255_u8, 0_u8, 0_u8, 255_u8),
        (0, 255, 0, 255),
        (0, 0, 255, 255),
        (128, 128, 128, 128),
    ] {
        pixels.extend([r, g, b, a]);
    }
    let clip = Rect::new(Point::new(2.3, 3.7), Size::new(120.0, 100.0));
    SceneSnapshot {
        primitives: vec![
            Primitive::Quad(quad(
                Rect::new(Point::new(4.3, 6.7), Size::new(31.1, 22.9)),
                Color::rgb(196, 148, 58),
            )),
            Primitive::Quad(quad(
                Rect::new(Point::new(35.4, 6.7), Size::new(18.6, 22.9)),
                Color::rgb(70, 110, 150),
            )),
            Primitive::Glyph(Glyph {
                position: Point::new(17.3, 61.7),
                size: 17.0,
                color: Color::rgb(214, 88, 42),
                font_id: 1,
                glyph_id: 5,
                clip: Some(clip),
            }),
            Primitive::Image(Image {
                bytes: Arc::from(pixels),
                width: 2,
                height: 2,
                src: Rect::new(Point::new(0.0, 0.0), Size::new(2.0, 2.0)),
                dst: Rect::new(Point::new(71.3, 22.6), Size::new(37.0, 29.0)),
                clip: None,
                sampling: ImageSampling::Nearest,
            }),
        ],
    }
}

/// The fixed scene corpus: a real widget frame, the hand-built mix, and two
/// generated scenes.
fn fixed_scenes() -> Vec<(&'static str, SceneSnapshot, Size)> {
    let mut harness = TestHarness::new(160.0, 120.0);
    let root = harness.mount(Box::new(Column::new().padding(6.0)));
    let _ = harness.add_child(root, Box::new(Panel::new(24.0, Color::rgb(24, 38, 66))));
    let _ = harness.add_child(root, Box::new(Button::new("Snap me")));
    harness.settle();
    let report = harness.tick();
    let widget_scene = (*report.scene).clone();
    let widget_viewport = harness.viewport();

    let mut scenes = vec![
        ("widgets", widget_scene, widget_viewport),
        ("mixed", mixed_scene(), FUZZ_VIEWPORT),
    ];
    for seed in [0_u64, 9] {
        let mut generator = SceneGenerator::new(seed, FUZZ_VIEWPORT);
        scenes.push(("generated", generator.generate_scene(), FUZZ_VIEWPORT));
    }
    scenes
}

#[test]
fn snapped_partial_present_equals_full_present_at_every_scale() {
    let mut renderer = SoftwareRenderer::new();
    let mut glyphs = FuzzGlyphs::new();
    for (name, scene, viewport) in fixed_scenes() {
        let last = scene.primitives.len().saturating_sub(1);
        let indices = [0, last / 2, last];
        for factor in SCALES {
            let scale = ScaleFactor::new(factor);
            let damage = damage_over(&scene, &indices, viewport);
            let full = full_present(&mut renderer, &mut glyphs, &scene, viewport, scale);
            let mut partial = full.clone();
            partial_present(
                &mut renderer,
                &mut glyphs,
                &scene,
                &mut partial,
                &damage,
                scale,
            );
            assert_eq!(
                pixel_diff_ratio(&full, &partial),
                0.0,
                "{name}: the snapped partial present equals the full present at {factor}"
            );
        }
    }
}

#[test]
fn seeded_scene_set_keeps_the_equivalence_at_fractional_scales() {
    // The property form: a seeded set of random valid scenes, each with the
    // generator's own damage, across every scale. A failure names its seed.
    let mut renderer = SoftwareRenderer::new();
    let mut glyphs = FuzzGlyphs::new();
    for seed in 0..16_u64 {
        let mut generator = SceneGenerator::new(seed, FUZZ_VIEWPORT);
        let scene = generator.generate_scene();
        let logical_damage = generator.generate_damage(&scene);
        for factor in SCALES {
            let scale = ScaleFactor::new(factor);
            let full = full_present(&mut renderer, &mut glyphs, &scene, FUZZ_VIEWPORT, scale);
            let mut partial = full.clone();
            let (width, height) = physical_viewport(FUZZ_VIEWPORT, scale);
            let physical_damage = logical_damage.scaled(
                scale,
                Size::new(
                    scale.to_logical(u32_to_f32(width)),
                    scale.to_logical(u32_to_f32(height)),
                ),
            );
            let scaled_scene = scale_scene(&scene, scale);
            renderer
                .render_partial(
                    &scaled_scene,
                    &mut partial,
                    &physical_damage,
                    BACKGROUND,
                    &mut glyphs,
                )
                .expect("the partial present runs");
            assert_eq!(
                pixel_diff_ratio(&full, &partial),
                0.0,
                "seed {seed}: the snapped partial present equals the full present at {factor}"
            );
        }
    }
}

// ----------------------------------------------------------------------
// 4. A stale frame converges, and the damage covers every changed pixel.
// ----------------------------------------------------------------------

/// The stale/new pair: two primitives change color, everything else holds.
/// Returns both scenes and the logical damage covering the changes.
fn stale_pair() -> (SceneSnapshot, SceneSnapshot, Rect) {
    let background = Primitive::Quad(quad(
        Rect::new(Point::new(0.0, 0.0), FUZZ_VIEWPORT),
        Color::rgb(40, 44, 52),
    ));
    let probe = Rect::new(Point::new(17.3, 21.7), Size::new(33.3, 27.9));
    let glyph = |color: Color| {
        Primitive::Glyph(Glyph {
            position: Point::new(61.4, 70.2),
            size: 18.0,
            color,
            font_id: 1,
            glyph_id: 4,
            clip: None,
        })
    };
    let stale = SceneSnapshot {
        primitives: vec![
            background.clone(),
            Primitive::Quad(quad(probe, Color::rgb(31, 122, 77))),
            glyph(Color::rgb(120, 120, 220)),
        ],
    };
    let fresh = SceneSnapshot {
        primitives: vec![
            background,
            Primitive::Quad(quad(probe, Color::rgb(214, 88, 42))),
            glyph(Color::rgb(220, 120, 40)),
        ],
    };
    let damage =
        primitive_extent(&stale.primitives[1]).union(&primitive_extent(&stale.primitives[2]));
    (stale, fresh, damage)
}

/// Whether any damage region covers the centre of pixel `(x, y)`.
fn damage_covers_pixel(regions: &[Rect], x: u32, y: u32) -> bool {
    let centre = Point::new(u32_to_f32(x) + 0.5, u32_to_f32(y) + 0.5);
    regions.iter().any(|region| region.contains(centre))
}

#[test]
fn stale_frame_converges_and_damage_covers_every_changed_pixel() {
    let (stale_scene, fresh, logical_damage) = stale_pair();
    let mut builder = DamageBuilder::new();
    builder.add(logical_damage);
    let damage = builder.finish(FUZZ_VIEWPORT);
    assert!(!damage.is_full(), "the probe damage stays partial");

    let mut renderer = SoftwareRenderer::new();
    let mut glyphs = FuzzGlyphs::new();
    for factor in SCALES {
        let scale = ScaleFactor::new(factor);
        let framebuffer = full_present(
            &mut renderer,
            &mut glyphs,
            &stale_scene,
            FUZZ_VIEWPORT,
            scale,
        );
        let expected = full_present(&mut renderer, &mut glyphs, &fresh, FUZZ_VIEWPORT, scale);

        // The frame really is stale: a missed repaint would be visible.
        assert!(
            pixel_diff_ratio(&framebuffer, &expected) > 0.0,
            "the stale frame disagrees with the new one at {factor}"
        );

        let (width, height) = physical_viewport(FUZZ_VIEWPORT, scale);
        let physical_damage = damage.scaled(scale, FUZZ_VIEWPORT);
        let regions = physical_damage.regions(Size::new(u32_to_f32(width), u32_to_f32(height)));

        // Every pixel that actually changed is inside the damage: the
        // superset guarantee, checked pixel by pixel.
        let (a, b) = (framebuffer.data(), expected.data());
        for y in 0..height {
            for x in 0..width {
                let index = (usize::try_from(y).unwrap() * usize::try_from(width).unwrap()
                    + usize::try_from(x).unwrap())
                    * 4;
                if a[index..index + 4] != b[index..index + 4] {
                    assert!(
                        damage_covers_pixel(&regions, x, y),
                        "changed pixel ({x}, {y}) is outside the damage at {factor}: {regions:?}"
                    );
                }
            }
        }

        let mut partial = framebuffer;
        partial_present(
            &mut renderer,
            &mut glyphs,
            &fresh,
            &mut partial,
            &damage,
            scale,
        );
        assert_eq!(
            pixel_diff_ratio(&expected, &partial),
            0.0,
            "the partial repaint converges on the full present at {factor}"
        );
    }
}
