//! Glyph rasterization: scaled outlines → coverage bitmaps, and color glyphs
//! (COLR layers, CBDT/sbix strikes) → RGBA bitmaps. One rasterization path
//! serves both backends (A8).
//!
//! The GPU backend uploads coverage bitmaps into its single-channel atlas; the
//! software backend blends coverage or stamps a color glyph's own RGBA. There
//! is no second rasterizer.

use crate::cache::Lru;
use alacer_core::scene::{GlyphBitmap, GlyphInk};
use parley::FontData;
use std::sync::Arc;
use swash::scale::image::Content;
use swash::scale::{Render, ScaleContext, Scaler, Source, StrikeWith};
use swash::{FontRef, GlyphId};

/// Entries the coverage cache holds before its least-recently-used
/// placement is evicted (M175). Sized well above a window's working set
/// (the GPU atlas's 2048² coverage area holds far more), so a normal frame
/// is all hits while a session that churns sizes and fonts stays bounded.
pub const RASTER_CACHE_CAP: usize = 4_096;

/// Cached placement + ink handle per raster key. A color bitmap and a
/// coverage bitmap for the same key can never both exist (the font decides),
/// so the key needs no color bit.
type RasterCache = std::collections::HashMap<RasterKey, Option<GlyphBitmap>>;

/// The rasterizer: one `ScaleContext` reused across glyphs (the documented
/// swash pattern — contexts are expensive, scalers are cheap).
#[derive(Default)]
pub struct GlyphRasterizer {
    context: ScaleContext,
    cache: RasterCache,
    /// The eviction policy: recency stamps for the cache's keys (M175).
    book: Lru<RasterKey>,
    hits: u64,
    misses: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
struct RasterKey {
    font_tag: u64,
    glyph_id: u32,
    size_bits: u32,
}

impl GlyphRasterizer {
    /// A fresh rasterizer.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Rasterizes one glyph at `size`, resolving font bytes through
    /// `resolve(font_id)`.
    ///
    /// Returns `None` for empty outlines (spaces) or unknown fonts.
    #[must_use]
    pub fn rasterize(
        &mut self,
        font_tag: u64,
        glyph_id: u32,
        size: f32,
        resolve: &dyn Fn(u64) -> Option<(Arc<[u8]>, u32)>,
    ) -> Option<GlyphBitmap> {
        self.cached(font_tag, glyph_id, size, &|this| {
            let (data, index) = resolve(font_tag)?;
            let font_ref = FontRef::from_index(&data, usize::try_from(index).ok()?)?;
            this.render(font_ref, glyph_id, size)
        })
    }

    /// Rasterizes one glyph at `size` from a shared [`FontData`] handle,
    /// resolving font tags through `resolve`. The bytes are borrowed from
    /// the blob, never copied (M258).
    pub(crate) fn rasterize_font(
        &mut self,
        font_tag: u64,
        glyph_id: u32,
        size: f32,
        resolve: &dyn Fn(u64) -> Option<FontData>,
    ) -> Option<GlyphBitmap> {
        self.cached(font_tag, glyph_id, size, &|this| {
            let font = resolve(font_tag)?;
            let font_ref =
                FontRef::from_index(font.data.as_ref(), usize::try_from(font.index).ok()?)?;
            this.render(font_ref, glyph_id, size)
        })
    }

    /// The shared cache bookkeeping: a hit refreshes the stamp; a miss
    /// renders through `render`, inserts, and evicts the least-recently-used
    /// placement past [`RASTER_CACHE_CAP`].
    fn cached(
        &mut self,
        font_tag: u64,
        glyph_id: u32,
        size: f32,
        render: &dyn Fn(&mut Self) -> Option<GlyphBitmap>,
    ) -> Option<GlyphBitmap> {
        let key = RasterKey {
            font_tag,
            glyph_id,
            size_bits: size.to_bits(),
        };
        if let Some(cached) = self.cache.get(&key) {
            self.hits += 1;
            self.book.touch(&key);
            return cached.clone();
        }
        self.misses += 1;

        let outcome = render(self);
        self.cache.insert(key, outcome.clone());
        self.book.admit(key);
        while self.cache.len() > RASTER_CACHE_CAP {
            let Some(victim) = self.book.evict_lru() else {
                break;
            };
            self.cache.remove(&victim);
        }
        outcome
    }

    /// Scales and rasterizes one glyph from an already-resolved font.
    fn render(&mut self, font_ref: FontRef<'_>, glyph_id: u32, size: f32) -> Option<GlyphBitmap> {
        let mut scaler: Scaler<'_> = self.context.builder(font_ref).size(size).hint(true).build();

        let glyph_id = u16::try_from(glyph_id).ok()?;
        let glyph = GlyphId::from(glyph_id);
        // Color first (COLR layered outlines, then CBDT/sbix strikes): a
        // color glyph has no single outline, and the monochrome fallback
        // below must not paint its `.notdef`-style shape instead. A font
        // with color tables but a plain glyph for this id falls through.
        if let Some(color) = render_color(&mut scaler, glyph) {
            return Some(color);
        }

        let outline = scaler.scale_outline(glyph)?;
        if outline.is_empty() {
            return None;
        }

        let mask = zeno::Mask::new(outline.path());
        let (mut coverage, placement) = mask.render();
        // zeno reads the swash y-down outline as y-up: its buffer's row 0 is
        // the path's *lowest* point, and `placement.top` is that bottom edge's
        // offset from the baseline. The `GlyphBitmap` contract is row 0 =
        // visual top with `top` measured downward from the baseline — flip
        // the rows and re-derive the offset (empirically pinned by the
        // `rasterized_glyphs_sit_upright_on_the_baseline` test: an L's top
        // row is the narrow stem and `top + height == 0`).
        let rows = placement.height as usize;
        let cols = placement.width as usize;
        for row in 0..rows / 2 {
            let upper = row * cols;
            let lower = (rows - 1 - row) * cols;
            let (head, tail) = coverage.split_at_mut(lower);
            head[upper..upper + cols].swap_with_slice(&mut tail[..cols]);
        }
        let top = -(placement.top + i32::try_from(placement.height).unwrap_or(i32::MAX));
        let bitmap = GlyphBitmap {
            left: placement.left,
            top,
            width: placement.width,
            height: placement.height,
            ink: GlyphInk::Coverage(Arc::from(coverage.into_boxed_slice())),
        };
        Some(bitmap)
    }

    /// Rasterization cache hits.
    #[must_use]
    pub fn hits(&self) -> u64 {
        self.hits
    }

    /// Rasterization cache misses.
    #[must_use]
    pub fn misses(&self) -> u64 {
        self.misses
    }

    /// Entries the coverage cache holds right now (never above
    /// [`RASTER_CACHE_CAP`]).
    #[must_use]
    pub fn cache_len(&self) -> usize {
        self.cache.len()
    }

    /// The coverage cache's entry bound.
    #[must_use]
    pub const fn cache_capacity(&self) -> usize {
        RASTER_CACHE_CAP
    }

    /// Placements the bound evicted so far (the named loss).
    #[must_use]
    pub fn cache_evictions(&self) -> u64 {
        self.book.evictions()
    }
}

/// Renders a color glyph through swash's compositor: COLR layers in their
/// palette colors first, then embedded color bitmaps (CBDT/sbix). Returns
/// `None` when the font has no color tables, the glyph is not colored, or the
/// composited image is empty.
///
/// `Render` lives behind swash's `render` feature, which the workspace's
/// default features already enable (see the workspace `Cargo.toml`).
fn render_color(scaler: &mut Scaler<'_>, glyph: GlyphId) -> Option<GlyphBitmap> {
    if !scaler.has_color_outlines() && !scaler.has_color_bitmaps() {
        return None;
    }
    let sources = [
        Source::ColorOutline(0),
        Source::ColorBitmap(StrikeWith::BestFit),
    ];
    let image = Render::new(&sources).render(scaler, glyph)?;
    if image.content != Content::Color {
        return None;
    }
    let (width, height) = (image.placement.width, image.placement.height);
    if width == 0 || height == 0 {
        return None;
    }
    let expected = (width as usize)
        .checked_mul(height as usize)?
        .checked_mul(4)?;
    if image.data.len() != expected {
        return None;
    }
    // The color image's row 0 is its visual top, and `placement.top` is the
    // top edge measured upward from the baseline (swash normalizes both the
    // COLR bounds and the bitmap strike bearings to that y-up edge). The
    // `GlyphBitmap` contract is y-down, so only the sign changes: unlike the
    // outline path there is no row flip, the compositor already wrote
    // top-down.
    Some(GlyphBitmap {
        left: image.placement.left,
        top: -image.placement.top,
        width,
        height,
        ink: GlyphInk::Color(Arc::from(image.data.into_boxed_slice())),
    })
}

#[cfg(test)]
mod tests {
    use super::GlyphRasterizer;

    // The rasterizer needs real font bytes; the harness integration tests
    // exercise it through the full pipeline. Here we pin the cache counters
    // with a resolution that always fails — proving the miss path and the
    // None propagation for unknown fonts.
    #[test]
    fn unknown_fonts_yield_none_and_count_misses() {
        let mut raster = GlyphRasterizer::new();
        let resolve = |_tag: u64| -> Option<(std::sync::Arc<[u8]>, u32)> { None };
        let first = raster.rasterize(1, 65, 16.0, &resolve);
        assert!(first.is_none());
        assert_eq!(raster.misses(), 1);

        let second = raster.rasterize(1, 65, 16.0, &resolve);
        assert!(second.is_none());
        assert_eq!(raster.hits(), 1, "negative results are cached too");
    }

    /// The coverage cache is bounded (M175): past the cap the oldest
    /// placement is evicted, the newest stays, and the loss is counted.
    #[test]
    fn the_coverage_cache_evicts_the_oldest_past_its_cap() {
        let mut raster = GlyphRasterizer::new();
        let resolve = |_tag: u64| -> Option<(std::sync::Arc<[u8]>, u32)> { None };
        let cap = u32::try_from(raster.cache_capacity()).expect("the cap fits u32");
        for glyph in 0..cap {
            let _ = raster.rasterize(1, glyph, 16.0, &resolve);
        }
        assert_eq!(raster.cache_len(), raster.cache_capacity());
        assert_eq!(raster.cache_evictions(), 0, "nothing evicted at the cap");

        // One more key evicts exactly the oldest (glyph 0).
        let _ = raster.rasterize(1, cap, 16.0, &resolve);
        assert_eq!(raster.cache_len(), raster.cache_capacity(), "bounded");
        assert_eq!(raster.cache_evictions(), 1);

        let misses = raster.misses();
        let _ = raster.rasterize(1, 0, 16.0, &resolve);
        assert_eq!(raster.misses(), misses + 1, "the oldest was evicted");
        let hits = raster.hits();
        let _ = raster.rasterize(1, cap - 1, 16.0, &resolve);
        assert_eq!(raster.hits(), hits + 1, "the newest stayed resident");
    }
}
