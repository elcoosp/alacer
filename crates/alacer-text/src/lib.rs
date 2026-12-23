// The M167 panic policy (ADR-0172): `unwrap`/`expect`/`panic!` are denied in
// library code, and inline test modules keep them for test ergonomics.
#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]

//! Alacer's text: a parley/fontique/swash facade (ADR-4).
//!
//! This crate owns shaping and measuring. Glyph *rasterization* lives here
//! too — `zeno` (swash's own rasterizer) turns scaled outlines into coverage
//! bitmaps that both backends consume, so there is exactly one rasterization
//! path (A8).

pub mod bidi;
pub mod cache;
pub mod fallback;
pub mod fonts;
pub mod l10n;
pub mod raster;
pub mod registry;

use crate::cache::LayoutCache;
use crate::registry::FontRegistry;
use parley::layout::PositionedLayoutItem;
use parley::{
    FontContext, FontFamily, FontFamilyName, FontStyle, FontVariation, FontVariations, FontWeight,
    GenericFamily, LayoutContext, StyleProperty,
};
use rustc_hash::FxHashMap;
use std::borrow::Cow;
use std::ops::Range;

/// One positioned, shaped glyph.
#[derive(Debug, Clone, PartialEq)]
pub struct PositionedGlyph {
    /// X of the glyph origin (baseline-relative from the line layout).
    pub x: f32,
    /// Y of the glyph origin (baseline).
    pub y: f32,
    /// Glyph index within the font.
    pub glyph_id: u32,
    /// Interned font tag — resolvable through the [`FontRegistry`].
    pub font_id: u64,
    /// Font size this glyph was shaped at.
    pub size: f32,
}

/// A fully shaped, positioned text layout.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct TextLayout {
    /// Ink width in pixels.
    pub width: f32,
    /// Line height total in pixels.
    pub height: f32,
    /// Positioned glyphs in paint order.
    pub glyphs: Vec<PositionedGlyph>,
}

/// One shaped run's resolved font and glyphs (M241, ADR-0195).
///
/// A run is the shaper's maximal same-font, same-style slice: a paragraph
/// that mixes scripts yields one run per font the fallback chain resolved.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TextRun {
    /// Byte range of the run in the source text.
    pub text_range: Range<usize>,
    /// Interned font tag (resolvable through the [`FontRegistry`]).
    pub font_id: u64,
    /// The resolved family name, when the collection knows it.
    pub font_family: Option<String>,
    /// Shaped glyph ids in visual order.
    pub glyph_ids: Vec<u32>,
}

impl TextRun {
    /// `true` when the run shaped at least one `.notdef` (tofu) glyph.
    #[must_use]
    pub fn has_notdef(&self) -> bool {
        self.glyph_ids.contains(&0)
    }
}

/// The text subsystem: font collection, shaping, registry, cache, and the
/// glyph rasterizer.
pub struct TextContext {
    font: FontContext,
    layout: LayoutContext<[u8; 4]>,
    registry: FontRegistry,
    cache: LayoutCache,
    raster: raster::GlyphRasterizer,
    /// The app fallback list (M241, ADR-0195): ordered family names tried
    /// after the system UI family and before fontique's per-script system
    /// fallback chain.
    fallback: Vec<String>,
    /// The app's explicitly requested family (M242, ADR-0226): when set it
    /// heads every shape's family list, ahead of the system UI family, so an
    /// app font wins for the characters it covers.
    primary_family: Option<String>,
    /// The requested weight (M242): the shaper matches the family's faces by
    /// it, 400 the base.
    weight: FontWeight,
    /// The requested style (M242): normal, italic, or oblique.
    style: FontStyle,
    /// The requested variation axes (M242), sorted by tag; empty the base.
    variations: Vec<FontVariation>,
    /// Resolved family name per font blob id (M241): a collection scan is
    /// linear in installed families, so the answer is cached.
    family_names: FxHashMap<u64, Option<String>>,
    /// The declared-size multiplier the OS's text-scale fact asks for
    /// (ADR-0160, the effect half of ADR-0159's fact): every declared
    /// size entering [`Self::layout_text`] multiplies by it, so measure,
    /// paint, and the caret's mapping see the same scaled geometry. The
    /// base `1.0` is the honest absence — the shapes the declared sizes
    /// name themselves.
    scale: f32,
}

impl Default for TextContext {
    fn default() -> Self {
        Self::new()
    }
}

impl TextContext {
    /// Creates the context; fontique scans system fonts lazily on first use.
    #[must_use]
    pub fn new() -> Self {
        Self {
            font: FontContext::new(),
            layout: LayoutContext::new(),
            registry: FontRegistry::new(),
            cache: LayoutCache::new(256, 8),
            raster: raster::GlyphRasterizer::new(),
            fallback: Vec::new(),
            primary_family: None,
            weight: FontWeight::NORMAL,
            style: FontStyle::Normal,
            variations: Vec::new(),
            family_names: FxHashMap::default(),
            scale: 1.0,
        }
    }

    /// Installs the text-scale multiplier — the effect ADR-0159's fact
    /// names (ADR-0160): the flip hands the ask here, every later shape
    /// multiplies its declared size by it. Answers whether the scale
    /// landed: a non-finite or non-positive ask is refused (a multiplier
    /// that names no size is refused, never clamped into a guess), and a
    /// scale equal to the installed one lands nothing — the idle rule at
    /// the effect tier, `false` the honest no-op.
    pub fn set_scale(&mut self, scale: f32) -> bool {
        if !scale.is_finite() || scale <= 0.0 || scale.to_bits() == self.scale.to_bits() {
            return false;
        }
        self.scale = scale;
        true
    }

    /// The installed multiplier — `1.0` while the OS reports no read
    /// (the declared sizes the base).
    #[must_use]
    pub const fn scale(&self) -> f32 {
        self.scale
    }

    /// The font registry (glyph rasterization resolves font tags through it).
    #[must_use]
    pub const fn registry(&self) -> &FontRegistry {
        &self.registry
    }

    /// The layout cache (frame-windowed eviction, §9.4).
    #[must_use]
    pub const fn cache(&self) -> &LayoutCache {
        &self.cache
    }

    /// Drops cache entries not touched within the eviction window.
    pub fn advance_frame(&mut self) {
        self.cache.advance_frame();
    }

    /// Entries the glyph coverage cache holds right now (M175: the
    /// rasterizer's bound, read by the soak).
    #[must_use]
    pub fn raster_cache_len(&self) -> usize {
        self.raster.cache_len()
    }

    /// The glyph coverage cache's entry bound.
    #[must_use]
    pub fn raster_cache_capacity(&self) -> usize {
        self.raster.cache_capacity()
    }

    /// Placements the coverage cache's bound evicted so far.
    #[must_use]
    pub fn raster_cache_evictions(&self) -> u64 {
        self.raster.cache_evictions()
    }

    /// Shapes `text` at `font_size`, wrapping at `max_width` when given.
    ///
    /// The declared size is the base the installed text-scale multiplier
    /// applies to (ADR-0160): the effective size `font_size × scale` is
    /// what shapes — and what the cache keys — so one multiplier change
    /// costs the miss its new keys pay, never a stale entry.
    ///
    /// Results are cached; repeated calls with the same inputs cost a lookup.
    #[must_use]
    pub fn layout_text(
        &mut self,
        text: &str,
        font_size: f32,
        max_width: Option<f32>,
    ) -> TextLayout {
        let font_size = font_size * self.scale;
        let key = cache::CacheKey::with_font(text, font_size, max_width, self.font_key());
        if let Some(hit) = self.cache.get(&key) {
            return hit;
        }

        let laid = self.shaped(text, font_size, max_width);
        let mut glyphs = Vec::new();
        for line in laid.lines() {
            for item in line.items() {
                if let PositionedLayoutItem::GlyphRun(glyph_run) = item {
                    let font = glyph_run.run().font();
                    let font_id = self.registry.intern(font);
                    let size = glyph_run.run().font_size();
                    for glyph in glyph_run.positioned_glyphs() {
                        glyphs.push(PositionedGlyph {
                            x: glyph.x,
                            y: glyph.y,
                            glyph_id: glyph.id,
                            font_id,
                            size,
                        });
                    }
                }
            }
        }

        let result = TextLayout {
            width: laid.width(),
            height: laid.height(),
            glyphs,
        };
        self.cache.put(key, result.clone());
        result
    }

    /// Shapes `text` and answers one [`TextRun`] per resolved font (M241,
    /// ADR-0195) — the shaper's own per-run font, family and glyph ids,
    /// uncached. This is the diagnostic door the fallback suite reads: which
    /// font each script's run resolved to, and whether any glyph is
    /// `.notdef`.
    ///
    /// The installed text-scale multiplier applies exactly as it does in
    /// [`Self::layout_text`].
    #[must_use]
    pub fn layout_runs(
        &mut self,
        text: &str,
        font_size: f32,
        max_width: Option<f32>,
    ) -> Vec<TextRun> {
        let laid = self.shaped(text, font_size * self.scale, max_width);
        let mut runs = Vec::new();
        for line in laid.lines() {
            for item in line.items() {
                if let PositionedLayoutItem::GlyphRun(glyph_run) = item {
                    let run = glyph_run.run();
                    let font = run.font();
                    let font_id = self.registry.intern(font);
                    runs.push(TextRun {
                        text_range: run.text_range(),
                        font_id,
                        font_family: self.family_name(font.data.id()),
                        glyph_ids: glyph_run
                            .positioned_glyphs()
                            .map(|glyph| glyph.id)
                            .collect(),
                    });
                }
            }
        }
        runs
    }

    /// The interior line-break opportunities of `text` at `font_size`, as
    /// UTF-16 offsets where a soft-wrapped line may end (UAX #14, M244).
    ///
    /// The answer is parley's own: each grapheme boundary is probed by
    /// re-breaking the run at a width one epsilon narrower than the prefix
    /// through it, and a boundary is an opportunity exactly when the breaker
    /// takes it (a `Regular` break) rather than overflowing to a later one.
    /// Offsets are in the editing contract's unit (UTF-16), exclude 0 and the
    /// run's end, and are ascending. Explicit newlines are mandatory breaks,
    /// not opportunities: each `\n`-separated paragraph is probed on its own.
    ///
    /// This is a diagnostic door (the line-break contract's suite reads it),
    /// not a layout path: it shapes once per boundary, so it is linear in the
    /// run's length and meant for tests and inspection. It assumes a
    /// left-to-right run; bidi reordering is not applied.
    #[must_use]
    pub fn line_break_opportunities(&mut self, text: &str, font_size: f32) -> Vec<usize> {
        let mut opportunities = Vec::new();
        let mut base = 0_usize;
        for paragraph in text.split('\n') {
            let mut local = self.paragraph_break_opportunities(paragraph, font_size);
            opportunities.extend(
                local
                    .drain(..)
                    .map(|offset| alacer_core::utf16::utf16_offset(text, base + offset)),
            );
            base += paragraph.len() + 1;
        }
        opportunities.sort_unstable();
        opportunities.dedup();
        opportunities
    }

    /// One paragraph's interior break opportunities, as byte offsets (the
    /// newline-free unit [`Self::line_break_opportunities`] splits on).
    fn paragraph_break_opportunities(&mut self, text: &str, font_size: f32) -> Vec<usize> {
        if text.is_empty() {
            return Vec::new();
        }
        let boundaries = self.cluster_boundaries(text, font_size);
        let mut ends = Vec::new();
        for pair in boundaries.windows(2) {
            let sample_width = (pair[1].1 - 0.001).max(0.0);
            let laid = self.shaped(text, font_size, Some(sample_width));
            let Some(line) = laid.lines().next() else {
                continue;
            };
            let end = line.text_range().end;
            if line.break_reason() == parley::layout::BreakReason::Regular
                && end > 0
                && end < text.len()
            {
                ends.push(end);
            }
        }
        ends.sort_unstable();
        ends.dedup();
        ends
    }

    /// Every cluster end's byte offset and cumulative advance, ascending,
    /// starting at `(0, 0.0)` (M244's break probe).
    fn cluster_boundaries(&mut self, text: &str, font_size: f32) -> Vec<(usize, f32)> {
        let laid = self.shaped(text, font_size, None);
        let mut out = vec![(0, 0.0)];
        let mut x = 0.0_f32;
        for line in laid.lines() {
            for item in line.items() {
                if let PositionedLayoutItem::GlyphRun(glyph_run) = item {
                    for cluster in glyph_run.run().clusters() {
                        x += cluster.advance();
                        out.push((cluster.text_range().end, x));
                    }
                }
            }
        }
        out
    }

    /// The UTF-16 `[start, end)` ranges of the lines `text` wraps into at
    /// `max_width` (M244): the breaker's actual output, so a suite can assert
    /// where it broke and which character a line starts or ends with.
    ///
    /// Ranges follow the editing contract's unit and cover the run in order;
    /// a line's range may include the trailing whitespace that hangs past the
    /// wrap width. Mandatory newlines produce their own line ends.
    #[must_use]
    pub fn line_ranges(
        &mut self,
        text: &str,
        font_size: f32,
        max_width: f32,
    ) -> Vec<(usize, usize)> {
        let laid = self.shaped(text, font_size, Some(max_width));
        laid.lines()
            .map(|line| {
                let range = line.text_range();
                (
                    alacer_core::utf16::utf16_offset(text, range.start),
                    alacer_core::utf16::utf16_offset(text, range.end),
                )
            })
            .collect()
    }

    /// The family list a shape requests, in precedence order (M241, M242):
    /// the app's primary family (when set), then the system UI family, then
    /// the app fallback list. fontique tries every requested family before
    /// it consults the per-script system chain, so an explicit family wins
    /// for what it covers and the system chain still backs the rest.
    fn family_list(&self) -> FontFamily<'static> {
        let mut families = Vec::with_capacity(self.fallback.len() + 2);
        if let Some(primary) = &self.primary_family {
            families.push(FontFamilyName::Named(Cow::Owned(primary.clone())));
        }
        families.push(FontFamilyName::Generic(GenericFamily::SystemUi));
        families.extend(
            self.fallback
                .iter()
                .cloned()
                .map(|name| FontFamilyName::Named(Cow::Owned(name))),
        );
        if families.len() == 1 {
            FontFamily::Single(families.remove(0))
        } else {
            FontFamily::List(Cow::Owned(families))
        }
    }

    /// The font request as a cache-key component (M248): the family list
    /// (primary, system UI, app fallback), the weight, the style, and the
    /// variation axes. Every field the shaper reads when it resolves a font
    /// is here, so two requests that could resolve different fonts never
    /// share a shaped entry.
    fn font_key(&self) -> cache::FontKey {
        // The generic family is a marker, not a name: it is constant for a
        // context, but hashing it keeps the list shape identical to the
        // shaper's own.
        let families = self
            .primary_family
            .iter()
            .map(String::as_str)
            .chain(std::iter::once("system-ui"))
            .chain(self.fallback.iter().map(String::as_str));
        let (family, variations) = cache::font_fingerprints(families, &self.variations);
        cache::FontKey::new(
            family,
            crate::fonts::weight_u16(self.weight),
            cache::style_code(self.style),
            variations,
        )
    }

    /// One shape at an effective size: the builder every door shares.
    fn shaped(
        &mut self,
        text: &str,
        font_size: f32,
        max_width: Option<f32>,
    ) -> parley::Layout<[u8; 4]> {
        let family = self.family_list();
        let mut builder = self.layout.ranged_builder(&mut self.font, text, 1.0, true);
        builder.push_default(StyleProperty::FontFamily(family));
        builder.push_default(StyleProperty::FontSize(font_size));
        builder.push_default(StyleProperty::FontWeight(self.weight));
        builder.push_default(StyleProperty::FontStyle(self.style));
        if !self.variations.is_empty() {
            builder.push_default(StyleProperty::FontVariations(FontVariations::List(
                Cow::Borrowed(&self.variations),
            )));
        }
        builder.push_default(StyleProperty::Brush([255, 255, 255, 255]));

        let mut laid: parley::Layout<[u8; 4]> = builder.build(text);
        laid.break_all_lines(max_width);
        laid
    }

    /// Intrinsic size of a text run — the [`alacer_core::style::MeasureFn`] payload.
    #[must_use]
    pub fn measure(
        &mut self,
        spec: &alacer_core::style::TextSpec,
        max_width: Option<f32>,
    ) -> alacer_core::geom::Size {
        let layout = self.layout_text(&spec.text, spec.font_size, max_width);
        alacer_core::geom::Size::new(layout.width, layout.height)
    }

    /// The visual x (pixels from the run's left edge) of the caret at
    /// logical UTF-16 `caret`, resolved through the bidi seam
    /// ([`bidi::BidiParagraph`], ADR-0189).
    ///
    /// In a left-to-right run this is the prefix width the caret always
    /// used. In an RTL or mixed run it is the width of the text displayed
    /// *left of* the caret: whole visual runs before it, then the logical
    /// suffix of an RTL run (or prefix of an LTR one) that reaches the
    /// caret. `caret` floors to a scalar-value boundary, so a mid-surrogate
    /// ask is clamped left rather than slicing a pair.
    pub fn caret_x(&mut self, text: &str, font_size: f32, caret: usize) -> f32 {
        let caret = alacer_core::utf16::floor_boundary(text, caret);
        let bidi = bidi::BidiParagraph::resolve(text, bidi::BaseDirection::Auto);
        self.caret_x_resolved(text, font_size, &bidi, caret)
    }

    /// The caret width helper against an already-resolved paragraph.
    fn caret_x_resolved(
        &mut self,
        text: &str,
        font_size: f32,
        bidi: &bidi::BidiParagraph,
        caret: usize,
    ) -> f32 {
        if !bidi.is_rtl() {
            let at = alacer_core::utf16::byte_offset(text, caret);
            return self.layout_text(&text[..at], font_size, None).width;
        }
        let Some(target) = bidi.visual_x(caret) else {
            let at = alacer_core::utf16::byte_offset(text, caret);
            return self.layout_text(&text[..at], font_size, None).width;
        };
        let mut x = 0.0_f32;
        let mut visual = 0_usize;
        for run in bidi.visual_runs() {
            let start = alacer_core::utf16::byte_offset(text, run.logical.start);
            let end = alacer_core::utf16::byte_offset(text, run.logical.end);
            if visual + run.len() <= target {
                x += self.layout_text(&text[start..end], font_size, None).width;
                visual += run.len();
            } else if visual >= target {
                break;
            } else {
                let inside = target - visual;
                if run.is_rtl() {
                    // The visual left of the caret inside an RTL run is its
                    // logical suffix.
                    let at = alacer_core::utf16::byte_offset(text, run.logical.end - inside);
                    x += self.layout_text(&text[at..end], font_size, None).width;
                } else {
                    let at = alacer_core::utf16::byte_offset(text, run.logical.start + inside);
                    x += self.layout_text(&text[start..at], font_size, None).width;
                }
                break;
            }
        }
        x
    }

    /// The visual x spans a logical selection `[start, end)` covers
    /// (ADR-0189): one span per visual run the range intersects, in visual
    /// order. An empty selection covers nothing. A left-to-right run is one
    /// span; across a bidi boundary the highlight splits at the run edges
    /// instead of painting one quad over unrelated text.
    #[must_use]
    pub fn selection_spans(
        &mut self,
        text: &str,
        font_size: f32,
        start: usize,
        end: usize,
    ) -> Vec<(f32, f32)> {
        let (low, high) = (start.min(end), start.max(end));
        let from = alacer_core::utf16::floor_boundary(text, low);
        let to = alacer_core::utf16::floor_boundary(text, high);
        if from == to {
            return Vec::new();
        }
        let bidi = bidi::BidiParagraph::resolve(text, bidi::BaseDirection::Auto);
        if !bidi.is_rtl() {
            return vec![(
                self.caret_x_resolved(text, font_size, &bidi, from),
                self.caret_x_resolved(text, font_size, &bidi, to),
            )];
        }
        let mut spans = Vec::new();
        let mut visual_left = 0.0_f32;
        for run in bidi.visual_runs() {
            let run_start = alacer_core::utf16::byte_offset(text, run.logical.start);
            let run_end = alacer_core::utf16::byte_offset(text, run.logical.end);
            let run_width = self
                .layout_text(&text[run_start..run_end], font_size, None)
                .width;
            let a = from.max(run.logical.start);
            let b = to.min(run.logical.end);
            if a < b {
                let a_at = alacer_core::utf16::byte_offset(text, a);
                let b_at = alacer_core::utf16::byte_offset(text, b);
                // The run's own edges are exact: an empty prefix is 0 and a
                // full prefix is the run width (measuring "" is not 0 in the
                // shaping engine, so the edges are answered, not measured).
                let a_prefix = if a == run.logical.start {
                    0.0
                } else {
                    self.layout_text(&text[run_start..a_at], font_size, None)
                        .width
                };
                let b_prefix = if b == run.logical.end {
                    run_width
                } else {
                    self.layout_text(&text[run_start..b_at], font_size, None)
                        .width
                };
                // An RTL run displays its logical suffix leftmost: the span
                // is measured from the run's right edge.
                let (left, right) = if run.is_rtl() {
                    (
                        visual_left + (run_width - b_prefix),
                        visual_left + (run_width - a_prefix),
                    )
                } else {
                    (visual_left + a_prefix, visual_left + b_prefix)
                };
                spans.push((left, right));
            }
            visual_left += run_width;
        }
        spans
    }

    /// The UTF-16 offset whose caret is nearest to pixel `x` (ADR-0018,
    /// ADR-0189): every scalar-value boundary's [`Self::caret_x`] is
    /// compared, the nearest wins, and ties break to the smaller logical
    /// offset. In a bidi run this is the pointer inverse of the same
    /// mapping paint uses, so a click lands where the caret would draw.
    #[must_use]
    pub fn hit_test(&mut self, text: &str, font_size: f32, x: f32) -> usize {
        if text.is_empty() {
            return 0;
        }
        let bidi = bidi::BidiParagraph::resolve(text, bidi::BaseDirection::Auto);
        let mut boundaries = Vec::with_capacity(text.chars().count() + 1);
        boundaries.push(0_usize);
        let mut unit = 0_usize;
        for ch in text.chars() {
            unit += ch.len_utf16();
            boundaries.push(unit);
        }
        let mut best: Option<(f32, usize)> = None;
        for boundary in boundaries {
            let caret_x = self.caret_x_resolved(text, font_size, &bidi, boundary);
            let distance = (caret_x - x).abs();
            if best.is_none_or(|(best_distance, _)| distance < best_distance) {
                best = Some((distance, boundary));
            }
        }
        best.map_or(0, |(_, boundary)| boundary)
    }
}

thread_local! {
    static GLOBAL_TEXT: std::cell::RefCell<TextContext> = std::cell::RefCell::new(TextContext::new());
}

/// Runs `f` with the thread's shared text context.
///
/// Widgets paint and measure through this single instance so shaping caches
/// are shared app-wide. Main-thread only (the frame loop's thread).
pub fn with_text<R>(f: impl FnOnce(&mut TextContext) -> R) -> R {
    GLOBAL_TEXT.with(|cell| f(&mut cell.borrow_mut()))
}

/// The `MeasureFn` adapter routed through the thread-local context.
///
/// A zero-sized marker: the reactive closure plumbing requires `Send + Sync`
/// types, while parley's `FontContext` is main-thread state — the adapter
/// satisfies both by routing calls into [`with_text`] (they always execute on
/// the frame thread).
#[derive(Debug, Default, Clone, Copy)]
pub struct ThreadLocalMeasurer;

impl alacer_core::style::MeasureFn for ThreadLocalMeasurer {
    fn measure(
        &self,
        spec: &alacer_core::style::TextSpec,
        max_width: Option<f32>,
    ) -> alacer_core::geom::Size {
        with_text(|ctx| ctx.measure(spec, max_width))
    }
}

/// A [`GlyphSource`](alacer_core::scene::GlyphSource) routed through the
/// thread-local context.
#[derive(Debug, Default, Clone, Copy)]
pub struct ThreadLocalGlyphSource;

impl alacer_core::scene::GlyphSource for ThreadLocalGlyphSource {
    fn glyph_bitmap(
        &mut self,
        font_id: u64,
        glyph_id: u32,
        size: f32,
    ) -> Option<alacer_core::scene::GlyphBitmap> {
        with_text(|ctx| {
            let registry = &ctx.registry;
            let raster = &mut ctx.raster;
            raster.rasterize_font(font_id, glyph_id, size, &|tag| registry.font(tag))
        })
    }
}

/// The [`TextSeam`](alacer_core::text_seam::TextSeam) implementation routed
/// through the thread-local context — what assembly sites install so widgets
/// can shape and measure text without depending on this crate (ADR-9 M1
/// tightening).
///
/// A zero-sized marker: the seam executes on the frame thread, so routing
/// through [`with_text`] shares the process's shaping caches.
#[derive(Debug, Default, Clone, Copy)]
pub struct ThreadLocalTextSeam;

impl alacer_core::text_seam::TextSeam for ThreadLocalTextSeam {
    fn measure(
        &self,
        spec: &alacer_core::style::TextSpec,
        max_width: Option<f32>,
    ) -> alacer_core::geom::Size {
        with_text(|ctx| ctx.measure(spec, max_width))
    }

    fn set_text_scale(&self, scale: f32) -> bool {
        with_text(|ctx| ctx.set_scale(scale))
    }

    fn layout_glyphs(
        &self,
        text: &str,
        font_size: f32,
        max_width: Option<f32>,
    ) -> alacer_core::text_seam::GlyphRun {
        let layout = with_text(|ctx| ctx.layout_text(text, font_size, max_width));
        alacer_core::text_seam::GlyphRun {
            width: layout.width,
            height: layout.height,
            glyphs: layout
                .glyphs
                .iter()
                .map(|glyph| alacer_core::text_seam::PlacedGlyph {
                    x: glyph.x,
                    y: glyph.y,
                    size: glyph.size,
                    font_id: glyph.font_id,
                    glyph_id: glyph.glyph_id,
                })
                .collect(),
        }
    }

    /// The caret's visual x through the bidi seam (ADR-0189): the same
    /// mapping paint measures with, so the caret at a bidi boundary lands
    /// on the correct run edge.
    fn caret_x(&self, text: &str, font_size: f32, caret: usize) -> f32 {
        with_text(|ctx| ctx.caret_x(text, font_size, caret))
    }

    /// The visual spans of a logical selection through the bidi seam
    /// (ADR-0189): one span per visual run the range intersects.
    fn selection_spans(
        &self,
        text: &str,
        font_size: f32,
        start: usize,
        end: usize,
    ) -> Vec<(f32, f32)> {
        with_text(|ctx| ctx.selection_spans(text, font_size, start, end))
    }

    /// The bidi-aware pointer inverse (ADR-0189): nearest caret position
    /// wins over every scalar-value boundary.
    fn hit_test(&self, text: &str, font_size: f32, x: f32) -> usize {
        with_text(|ctx| ctx.hit_test(text, font_size, x))
    }

    /// The engine's UAX #29 word segmentation (ADR-0019): ICU's
    /// `WordSegmenter` — the same segmenter parley's line breaking adopts,
    /// dictionary-backed for the complex scripts — yields byte offsets with
    /// per-segment classification; the seam converts them into the editing
    /// contract's UTF-16 units. Segments cover the run exactly (the
    /// iterator always breaks at 0 and the length).
    fn word_segments(&self, text: &str) -> Vec<alacer_core::text_seam::WordSegment> {
        let segmenter = icu_segmenter::WordSegmenter::new_auto(
            icu_segmenter::options::WordBreakInvariantOptions::default(),
        );
        let mut segments = Vec::new();
        let mut previous: Option<(usize, icu_segmenter::options::WordType)> = None;
        for (byte, word_type) in segmenter.segment_str(text).iter_with_word_type() {
            if let Some((start_byte, _)) = previous {
                let start = alacer_core::utf16::utf16_offset(text, start_byte);
                let end = alacer_core::utf16::utf16_offset(text, byte);
                if start < end {
                    segments.push(alacer_core::text_seam::WordSegment {
                        start,
                        end,
                        word_like: word_type.is_word_like(),
                    });
                }
            }
            previous = Some((byte, word_type));
        }
        segments
    }
}

#[cfg(test)]
mod tests {
    use super::{
        TextContext, ThreadLocalGlyphSource, ThreadLocalMeasurer, ThreadLocalTextSeam, with_text,
    };
    use alacer_core::style::{MeasureFn, TextSpec};
    use alacer_core::text_seam::TextSeam as _;
    use alacer_core::utf16;

    fn spec(text: &str) -> TextSpec {
        TextSpec {
            text: text.to_string(),
            font_id: 0,
            font_size: 16.0,
        }
    }

    #[test]
    fn text_measures_nonzero_and_monotonic_in_length() {
        let mut ctx = TextContext::new();
        let short = ctx.measure(&spec("hello"), None);
        assert!(short.width > 0.0 && short.height > 0.0, "real font metrics");

        let longer = ctx.measure(&spec("hello world, longer text"), None);
        assert!(longer.width > short.width, "more text is wider");
    }

    #[test]
    fn wrapping_reduces_width_and_increases_height() {
        let mut ctx = TextContext::new();
        let unwrapped = ctx.measure(&spec("aaaa bbbb cccc dddd eeee ffff gggg"), None);
        let wrapped = ctx.measure(&spec("aaaa bbbb cccc dddd eeee ffff gggg"), Some(60.0));
        assert!(wrapped.width <= 60.0 + 8.0, "respects the wrap width");
        assert!(wrapped.height > unwrapped.height, "wrapping adds lines");
    }

    #[test]
    fn line_break_opportunities_pin_soft_wrap_points() {
        let mut ctx = TextContext::new();
        assert_eq!(ctx.line_break_opportunities("aa bb", 16.0), vec![3]);
        assert_eq!(ctx.line_break_opportunities("漢字", 16.0), vec![1]);
        assert_eq!(
            ctx.line_break_opportunities("a\u{00A0}b", 16.0),
            Vec::<usize>::new(),
            "a no-break space offers no opportunity"
        );
        assert_eq!(
            ctx.line_ranges("aa bb", 16.0, 20.0),
            vec![(0, 3), (3, 5)],
            "the line door agrees with the break after the space"
        );
    }

    #[test]
    fn cache_makes_repeat_layouts_cheap() {
        let mut ctx = TextContext::new();
        let first = ctx.layout_text("cache me", 16.0, None);
        let second = ctx.layout_text("cache me", 16.0, None);
        assert_eq!(first, second, "cached result identical");
        assert!(!ctx.cache().is_empty());
    }

    #[test]
    fn glyph_positions_reference_a_registered_font() {
        let mut ctx = TextContext::new();
        let layout = ctx.layout_text("g", 16.0, None);
        assert!(!layout.glyphs.is_empty(), "at least one glyph shaped");
        for glyph in &layout.glyphs {
            let resolved = ctx.registry().font_data(glyph.font_id);
            assert!(resolved.is_some(), "every glyph's font is interned");
        }
    }

    #[test]
    fn thread_local_measurer_implements_the_seam() {
        let measurer = ThreadLocalMeasurer;
        let size = measurer.measure(&spec("seam"), None);
        assert!(size.width > 0.0 && size.height > 0.0);
        let direct = with_text(|ctx| ctx.layout_text("seam", 16.0, None));
        assert_eq!(
            size.width, direct.width,
            "seam routes through the same layout"
        );
        assert_eq!(size.height, direct.height);
    }

    #[test]
    fn thread_local_glyph_source_serves_registered_fonts() {
        use alacer_core::scene::GlyphSource as _;
        let mut source = ThreadLocalGlyphSource;
        let layout = with_text(|ctx| ctx.layout_text("Ag", 20.0, None));
        let glyph = layout.glyphs.first().expect("shaped glyph");
        let bitmap = source.glyph_bitmap(glyph.font_id, glyph.glyph_id, glyph.size);
        assert!(bitmap.is_some(), "real font rasterizes a real glyph");
        let bitmap = bitmap.expect("bitmap");
        assert!(bitmap.width > 0 && bitmap.height > 0);
        assert_eq!(
            bitmap.ink.bytes().len(),
            (bitmap.width * bitmap.height) as usize,
            "coverage is w×h"
        );
    }

    #[test]
    fn hit_test_round_trips_the_prefix_widths_it_inverts() {
        use alacer_core::text_seam::TextSeam as _;
        use alacer_core::utf16;

        let seam = ThreadLocalTextSeam;
        let text = "hello world";
        let total = utf16::len_utf16(text);

        // Clicking exactly on boundary i's prefix width must land on that
        // boundary: the hit-test inverts the same measurements the caret
        // paints from, so the mapping closes (ASCII — every boundary has a
        // distinct advance).
        for i in 0..=total {
            let at = utf16::byte_offset(text, i);
            let x = seam.layout_glyphs(&text[..at], 16.0, None).width;
            assert_eq!(
                seam.hit_test(text, 16.0, x),
                i,
                "the prefix width of boundary {i} maps back to {i}"
            );
        }

        // The clamped edges: before the run is the start, past it the end.
        assert_eq!(seam.hit_test(text, 16.0, -10.0), 0);
        assert_eq!(
            seam.hit_test(
                text,
                16.0,
                with_text(|ctx| ctx.layout_text(text, 16.0, None).width) + 500.0
            ),
            total
        );
    }

    // ---- The word contract (ADR-0019) -----------------------------------

    /// The engine contract every consumer of `word_segments` relies on:
    /// consecutive half-open segments cover the run exactly — first start
    /// 0, no gaps, no overlaps, last end the run's UTF-16 length — and
    /// every edge sits on a scalar-value boundary (surrogate pairs are
    /// never sliced, whatever the segmentation decides).
    fn assert_covers(text: &str, segments: &[alacer_core::text_seam::WordSegment]) {
        let mut units = 0_usize;
        for segment in segments {
            assert_eq!(
                segment.start, units,
                "no gap before {segment:?} in {text:?}"
            );
            assert!(
                segment.start < segment.end,
                "empty segment {segment:?} in {text:?}"
            );
            assert!(
                utf16::is_boundary(text, segment.start) && utf16::is_boundary(text, segment.end),
                "segment {segment:?} slices a scalar value in {text:?}"
            );
            units = segment.end;
        }
        assert_eq!(
            units,
            utf16::len_utf16(text),
            "the segments cover {text:?} exactly"
        );
    }

    #[test]
    fn word_segments_classify_and_cover_the_run() {
        let seam = ThreadLocalTextSeam;

        let hello = seam.word_segments("hello, world");
        assert_covers("hello, world", &hello);
        assert_eq!(
            hello,
            vec![
                seg(0, 5, true),  // hello
                seg(5, 6, false), // ","
                seg(6, 7, false), // " " — UAX #29 breaks between them
                seg(7, 12, true), // world
            ],
            "letters are words; the separator segments are not word-like"
        );

        let plain = seam.word_segments("hello world");
        assert_covers("hello world", &plain);
        assert_eq!(
            plain,
            vec![seg(0, 5, true), seg(5, 6, false), seg(6, 11, true)],
        );
    }

    #[test]
    fn apostrophized_words_stay_one_segment() {
        let seam = ThreadLocalTextSeam;
        let segments = seam.word_segments("don't stop");
        assert_covers("don't stop", &segments);
        assert_eq!(
            segments,
            vec![
                seg(0, 5, true),  // don't — the MidLetter apostrophe joins
                seg(5, 6, false), // space
                seg(6, 10, true), // stop
            ],
            "UAX #29 keeps the contraction whole"
        );
    }

    #[test]
    fn cjk_and_kana_segment_by_script_and_count_one_unit_each() {
        let seam = ThreadLocalTextSeam;
        // The ICU reference run (its doctest): "こんにちは世界" breaks
        // between the kana run and the ideographs — UTF-16 units 5 and 2.
        let segments = seam.word_segments("こんにちは世界");
        assert_covers("こんにちは世界", &segments);
        assert_eq!(
            segments,
            vec![seg(0, 5, true), seg(5, 7, true)],
            "each BMP ideograph is one UTF-16 unit; the script change breaks"
        );
    }

    #[test]
    fn surrogate_pairs_segment_on_scalar_boundaries() {
        let seam = ThreadLocalTextSeam;
        let text = "a\u{1F600}b";
        let segments = seam.word_segments(text);
        assert_covers(text, &segments);
        // Whatever classification the pictograph draws, its two UTF-16
        // units must never split: the coverage property above already pins
        // every edge to a scalar boundary.
    }

    #[test]
    fn dictionary_scripts_break_into_words() {
        let seam = ThreadLocalTextSeam;
        // Thai needs the complex-script dictionary (ICU's own doctest
        // run): the rule-only fallback would keep the run unbroken.
        let segments = seam.word_segments("ทุกสองสัปดาห์");
        assert_covers("ทุกสองสัปดาห์", &segments);
        assert!(
            segments.len() >= 2,
            "the dictionary breaks Thai into words, got {segments:?}"
        );
        assert!(
            segments.iter().all(|s| s.word_like),
            "Thai letters are word-like"
        );
    }

    #[test]
    fn empty_and_separator_only_runs_segment_honestly() {
        let seam = ThreadLocalTextSeam;
        assert!(
            seam.word_segments("").is_empty(),
            "the empty run has no segments"
        );
        let spaces = seam.word_segments("   ");
        assert_covers("   ", &spaces);
        assert!(
            spaces.iter().all(|s| !s.word_like),
            "whitespace is never word-like"
        );
    }

    /// Shorthand for the expected-segment assertions.
    fn seg(start: usize, end: usize, word_like: bool) -> alacer_core::text_seam::WordSegment {
        alacer_core::text_seam::WordSegment {
            start,
            end,
            word_like,
        }
    }

    #[test]
    fn rasterized_glyphs_sit_upright_on_the_baseline() {
        use crate::raster::GlyphRasterizer;
        let mut ctx = TextContext::new();
        let layout = ctx.layout_text("L", 32.0, None);
        let glyph = layout.glyphs.first().expect("L shaped").clone();
        let mut raster = GlyphRasterizer::new();
        let bitmap = raster
            .rasterize(glyph.font_id, glyph.glyph_id, glyph.size, &|tag| {
                ctx.registry().font_data(tag)
            })
            .expect("L rasterizes");
        // An L has no descender: its ink must end exactly at the baseline
        // (the y-down contract: `top` is the bitmap's top row offset).
        assert_eq!(
            bitmap.top + i32::try_from(bitmap.height).expect("raster extents fit i32"),
            0,
            "the L's last row sits on the baseline"
        );
        // Orientation: the L's top row is the bare stem, its bottom row the
        // full-width foot — a vertically flipped buffer inverts the counts.
        let width = bitmap.width as usize;
        let coverage = bitmap.ink.coverage().expect("L rasterizes as coverage");
        let ink = |row: usize| {
            coverage[row * width..(row + 1) * width]
                .iter()
                .filter(|coverage| **coverage > 128)
                .count()
        };
        let top_row = ink(0);
        let bottom_row = ink(bitmap.height as usize - 1);
        assert!(
            top_row * 3 < bottom_row,
            "top row ({top_row}) must be the narrow stem, bottom row ({bottom_row}) the foot"
        );
    }

    // ---- The text-scale effect (ADR-0160) -------------------------------

    /// ADR-0159's deferral, cashed: *"the fact is the decision's input,
    /// the typography a widget's own vocabulary — priced first when a
    /// widget needs it."* A widget needs it now. The multiplier applies
    /// to the declared size at the context's one shaping door: a 16 px
    /// run at 1.25× measures exactly what the 20 px run the ask names
    /// measures — the declared sizes are the base the vocabulary
    /// multiplies.
    #[test]
    fn the_scale_multiplies_the_declared_size() {
        let mut ctx = TextContext::new();
        assert_eq!(ctx.scale(), 1.0, "the base is the declared size");
        assert!(ctx.set_scale(1.25), "the ask lands");
        assert_eq!(ctx.scale(), 1.25);

        let scaled = ctx.measure(&spec("hello world"), None);
        let mut declared = TextContext::new();
        let named = declared.measure(&spec_with_size("hello world", 20.0), None);
        assert_eq!(
            (scaled.width, scaled.height),
            (named.width, named.height),
            "16 px at 1.25× is the 20 px run the ask names — \
             the declared sizes are the base the vocabulary multiplies"
        );

        // The painted glyphs carry the effective size, not the declared
        // one: what paint draws is the geometry measure sized with.
        let layout = ctx.layout_text("g", 16.0, None);
        assert!(
            !layout.glyphs.is_empty(),
            "at least one glyph shaped at the multiplier"
        );
        for glyph in &layout.glyphs {
            assert_eq!(glyph.size, 20.0, "the painted glyph rides the ask");
        }
    }

    /// The cache keys the *effective* size: a context flipped to 1.25×
    /// and back answers each scale its own shape — no stale entry
    /// serves a size the multiplier did not name (§8.3's integral
    /// discipline at the effect tier).
    #[test]
    fn the_cache_answers_each_scale_its_own_shape() {
        let mut ctx = TextContext::new();
        let base = ctx.measure(&spec("flip and back"), None);

        assert!(ctx.set_scale(1.25));
        let scaled = ctx.measure(&spec("flip and back"), None);
        assert!(
            scaled.height > base.height,
            "the multiplier grows the shape"
        );

        assert!(ctx.set_scale(1.0), "the absence returns the base");
        let restored = ctx.measure(&spec("flip and back"), None);
        assert_eq!(
            (restored.width, restored.height),
            (base.width, base.height),
            "the declared size returns exactly"
        );
    }

    /// The effective size is the cache's identity: 16 px at 1.25× and
    /// 20 px at the base are one entry — the multiplier never doubles
    /// the cache's working set (§14.3's discipline at the effect tier).
    #[test]
    fn sixteen_at_the_ask_shares_the_named_run_entry() {
        let mut ctx = TextContext::new();
        assert!(ctx.set_scale(1.25));
        let _ = ctx.measure(&spec_with_size("one shape", 16.0), None);
        let entries_at_ask = ctx.cache().len();
        assert!(ctx.set_scale(1.0));
        let _ = ctx.measure(&spec_with_size("one shape", 20.0), None);
        assert_eq!(
            ctx.cache().len(),
            entries_at_ask,
            "16 px at 1.25× and 20 px at the base are one cache entry"
        );
    }

    /// The door's refusals: a non-finite or non-positive ask never
    /// lands (the numeric discipline — a multiplier that names no size
    /// is refused, not clamped into a guess), and a scale equal to the
    /// installed one is the honest no-op (`false`, the idle rule).
    #[test]
    fn an_invalid_or_equal_ask_is_refused() {
        let mut ctx = TextContext::new();
        for ask in [0.0, -1.0, f32::NAN, f32::INFINITY] {
            assert!(
                !ctx.set_scale(ask),
                "the ask {ask} is refused — the numeric discipline"
            );
        }
        assert_eq!(ctx.scale(), 1.0, "the refusal left the base installed");
        assert!(
            !ctx.set_scale(1.0),
            "the base ask lands nothing — the idle rule"
        );
        assert!(ctx.set_scale(1.5), "a finite, positive, new ask lands");
    }

    /// The caret's mapping closes at the multiplier: `hit_test` inverts
    /// the same scaled widths the paint draws from, so a click on a
    /// scaled run's boundary lands on that boundary — the editing
    /// contract's closure (ADR-0018's rule) at the effect tier.
    #[test]
    fn hit_test_closes_at_the_multiplier() {
        let seam = ThreadLocalTextSeam;
        with_text(|ctx| assert!(ctx.set_scale(1.25), "the ask lands"));
        let text = "hello world";
        let total = alacer_core::utf16::len_utf16(text);

        for i in 0..=total {
            let at = alacer_core::utf16::byte_offset(text, i);
            let x = seam.layout_glyphs(&text[..at], 16.0, None).width;
            assert_eq!(
                seam.hit_test(text, 16.0, x),
                i,
                "the scaled prefix width of boundary {i} maps back to {i}"
            );
        }
        with_text(|ctx| assert!(ctx.set_scale(1.0), "the base returns"));
    }

    /// Shorthand: a spec at a size other than the default 16.
    fn spec_with_size(text: &str, font_size: f32) -> TextSpec {
        TextSpec {
            text: text.to_string(),
            font_id: 0,
            font_size,
        }
    }
}
