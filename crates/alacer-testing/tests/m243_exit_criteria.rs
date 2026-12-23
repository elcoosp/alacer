#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]
//! M243 exit-criteria integration tests (§11.5, ADR-0280/ADR-0281):
//! complex scripts and the color-emoji pipeline.
//!
//! The shaping half: Arabic letters take their joined forms, an Indic
//! cluster shapes into several glyphs, and a ZWJ emoji sequence stays one
//! covered run. The ink half: a color glyph rasterizes to straight RGBA
//! (COLR layers or a CBDT/sbix strike), the software backend stamps those
//! pixels untinted instead of multiplying coverage by the text color, and
//! the single-channel wgpu atlas refuses a color glyph by name. Monochrome
//! glyphs keep the coverage contract throughout.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use alacer_core::color::Color;
use alacer_core::geom::Point;
use alacer_core::scene::{Glyph, GlyphBitmap, GlyphInk, Primitive, SceneSnapshot};
use alacer_render::{ClosureGlyphSource, SoftwareRenderer};
use alacer_text::TextContext;
use alacer_text::raster::GlyphRasterizer;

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
fn arabic_letters_take_their_joined_forms() {
    let mut ctx = TextContext::new();
    let isolated = ctx.layout_runs("ا", 24.0, None);
    let joined = ctx.layout_runs("با", 24.0, None);
    if isolated
        .iter()
        .chain(joined.iter())
        .any(alacer_text::TextRun::has_notdef)
    {
        eprintln!("skip: no Arabic-covering font on this host");
        return;
    }
    let last = |runs: &[alacer_text::TextRun]| runs.iter().flat_map(|r| r.glyph_ids.clone()).last();
    let iso = last(&isolated).expect("the isolated alef shaped");
    let fin = last(&joined).expect("the joined alef shaped");
    assert_ne!(
        iso, fin,
        "the alef's glyph id changes when it joins the beh (contextual shaping)"
    );
}

#[test]
fn an_indic_cluster_shapes_into_its_glyphs() {
    let mut ctx = TextContext::new();
    let runs = ctx.layout_runs("क्षि", 24.0, None);
    if runs.iter().any(alacer_text::TextRun::has_notdef) {
        eprintln!("skip: no Devanagari-covering font on this host");
        return;
    }
    let glyphs: usize = runs.iter().map(|run| run.glyph_ids.len()).sum();
    assert!(
        glyphs >= 2,
        "ka+virama+ssa+i-matra reorders and decomposes into several glyphs, got {glyphs}"
    );
}

#[test]
fn a_zwj_emoji_sequence_is_one_covered_run() {
    let mut ctx = TextContext::new();
    let family = "👨‍👩‍👧‍👦";
    if ctx
        .covering_family(family.chars().next().unwrap_or_default())
        .is_none()
    {
        eprintln!("skip: no emoji-covering font on this host");
        return;
    }
    let runs = ctx.layout_runs(family, 24.0, None);
    assert_eq!(runs.len(), 1, "the ZWJ sequence stays one run");
    assert!(!runs[0].has_notdef(), "the emoji font covers it");
}

/// A 2×2 straight-RGBA color bitmap: opaque red, half green, quarter blue,
/// transparent white. Straight, not premultiplied, is the documented
/// `GlyphInk::Color` contract.
fn color_bitmap() -> GlyphBitmap {
    let rgba: Vec<u8> = vec![
        255, 0, 0, 255, // opaque red
        0, 255, 0, 128, // half green
        0, 0, 255, 64, // quarter blue
        255, 255, 255, 0, // transparent
    ];
    GlyphBitmap {
        left: 0,
        top: 0,
        width: 2,
        height: 2,
        ink: GlyphInk::Color(Arc::from(rgba.into_boxed_slice())),
    }
}

/// Renders one glyph at (5, 5) over black with `color` as the text color.
fn render_color_glyph(color: Color) -> tiny_skia::Pixmap {
    let scene = SceneSnapshot {
        primitives: vec![Primitive::Glyph(Glyph {
            position: Point::new(5.0, 5.0),
            size: 16.0,
            color,
            font_id: 1,
            glyph_id: 65,
            clip: None,
        })],
    };
    let mut source = |_f: u64, _g: u32, _s: f32| Some(color_bitmap());
    let mut glyphs = ClosureGlyphSource::new(&mut source);
    SoftwareRenderer::new()
        .render(&scene, 20, 20, Color::BLACK, &mut glyphs)
        .expect("pixmap")
}

#[test]
fn a_color_glyph_stamps_its_own_rgba_not_the_text_color() {
    // The text color is blue; every stamped pixel must keep its own hue.
    let pixmap = render_color_glyph(Color::rgb(0, 0, 255));

    let red = pixmap.pixel(5, 5).expect("in bounds");
    assert_eq!(
        (red.red(), red.green(), red.blue(), red.alpha()),
        (255, 0, 0, 255),
        "opaque red stays red under a blue text color"
    );

    let green = pixmap.pixel(6, 5).expect("in bounds");
    assert_eq!(green.red(), 0, "no blue text tint on the green pixel");
    assert!(
        (i32::from(green.green()) - 128).abs() <= 2,
        "half alpha premultiplies green, got {}",
        green.green()
    );

    let blue = pixmap.pixel(5, 6).expect("in bounds");
    assert_eq!(blue.red(), 0, "the text color never tints");
    assert!(
        (i32::from(blue.blue()) - 64).abs() <= 2,
        "quarter alpha premultiplies blue, got {}",
        blue.blue()
    );

    let clear = pixmap.pixel(6, 6).expect("in bounds");
    assert_eq!(
        (clear.red(), clear.green(), clear.blue()),
        (0, 0, 0),
        "a transparent color pixel leaves the background"
    );
}

#[test]
fn the_text_alpha_fades_a_color_glyph() {
    let pixmap = render_color_glyph(Color::rgb(255, 255, 255).with_alpha(128));
    let red = pixmap.pixel(5, 5).expect("in bounds");
    assert!(
        (i32::from(red.red()) - 128).abs() <= 2,
        "the run's half opacity halves the opaque red, got {}",
        red.red()
    );
}

#[test]
fn monochrome_glyphs_keep_the_coverage_contract() {
    let mut ctx = TextContext::new();
    let layout = ctx.layout_text("L", 32.0, None);
    let glyph = layout.glyphs.first().expect("L shaped").clone();
    let mut raster = GlyphRasterizer::new();
    let bitmap = raster
        .rasterize(glyph.font_id, glyph.glyph_id, glyph.size, &|tag| {
            ctx.registry().font_data(tag)
        })
        .expect("L rasterizes");
    assert!(
        matches!(bitmap.ink, GlyphInk::Coverage(_)),
        "an outline glyph is still a coverage mask"
    );
    assert_eq!(
        bitmap.ink.bytes().len(),
        (bitmap.width * bitmap.height) as usize,
        "coverage is one byte per pixel"
    );
}

#[test]
fn color_emoji_rasterizes_as_rgba_and_is_cached() {
    let mut ctx = TextContext::new();
    let family = "👨‍👩‍👧‍👦";
    if ctx
        .covering_family(family.chars().next().unwrap_or_default())
        .is_none()
    {
        eprintln!("skip: no emoji-covering font on this host");
        return;
    }
    let layout = ctx.layout_text(family, 32.0, None);
    let glyph = layout
        .glyphs
        .iter()
        .find(|glyph| glyph.glyph_id != 0)
        .expect("the emoji shaped to a real glyph")
        .clone();
    let mut raster = GlyphRasterizer::new();
    let bitmap = raster
        .rasterize(glyph.font_id, glyph.glyph_id, glyph.size, &|tag| {
            ctx.registry().font_data(tag)
        })
        .expect("the emoji font rasterizes its color glyph");
    assert!(
        bitmap.is_color(),
        "a color emoji carries RGBA, not coverage (font {} glyph {})",
        glyph.font_id,
        glyph.glyph_id
    );
    let rgba = bitmap.ink.rgba().expect("color ink");
    assert_eq!(
        rgba.len(),
        (bitmap.width as usize) * (bitmap.height as usize) * 4,
        "RGBA is four bytes per pixel"
    );
    let (pixels, _) = rgba.as_chunks::<4>();
    assert!(
        pixels.iter().any(|pixel| pixel[3] > 0),
        "the emoji has visible ink"
    );

    let hits = raster.hits();
    let again = raster
        .rasterize(glyph.font_id, glyph.glyph_id, glyph.size, &|tag| {
            ctx.registry().font_data(tag)
        })
        .expect("the cached raster serves the same glyph");
    assert_eq!(raster.hits(), hits + 1, "the second raster is a cache hit");
    assert_eq!(again, bitmap, "the cache returns the same ink");
}

#[test]
fn the_color_record_matches_the_code_and_labels_the_wgpu_leg() {
    let record = read("docs/production/color-emoji.md");
    for fragment in ["COLR", "CBDT", "RGBA", "software", "wgpu", "UNVERIFIED"] {
        assert!(record.contains(fragment), "the record names {fragment}");
    }

    let raster = read("crates/alacer-text/src/raster.rs");
    for fragment in ["Source::ColorOutline", "Source::ColorBitmap"] {
        assert!(
            raster.contains(fragment),
            "the rasterizer tries {fragment} before the outline"
        );
    }

    let wgpu = read("crates/alacer-platform/src/wgpu_backend.rs");
    assert!(
        wgpu.contains("The wgpu leg of the color-emoji pipeline is labelled"),
        "the single-channel atlas refuses color glyphs by name"
    );

    let adr = repo_root().join("docs/adr/ADR-0281-m243-color-pipeline.md");
    assert!(adr.is_file(), "M243's color-pipeline ADR is committed");
}
