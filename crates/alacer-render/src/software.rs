//! The software rasterizer: one scene snapshot → one RGBA pixmap via
//! tiny-skia (ADR-2: tiny-skia + softbuffer is the headless/CI/low-end
//! backend, and A4: the test rig *is* this backend).
//!
//! Glyphs arrive as coverage bitmaps through the [`GlyphSource`] seam — the
//! exact same bitmaps the GPU backend uploads to its atlas.
//!
//! M3 partial paint (§9.3): [`SoftwareRenderer::render_partial`] repaints
//! only the frame's [`Damage`] regions onto the *persistent* framebuffer —
//! clear each region, redraw the primitives intersecting it in scene order
//! into a full-frame scratch target with no scissor mask (M171), copy the
//! region's rows back — and the equivalence contract (Q8) guarantees the
//! result is pixel-identical to a full re-render. `alacer-testing` fuzzes
//! that equivalence.

use alacer_core::color::Color;
use alacer_core::damage::Damage;
use alacer_core::geom::Point;
use alacer_core::num::{f32_to_i32, f32_to_u8, f32_to_u32, u32_to_f32};
use alacer_core::scene::{
    Glyph, GlyphSource, Image, ImageSampling, Primitive, Quad, SceneSnapshot, primitive_extent,
};
use std::sync::Arc;
use tiny_skia::{
    FillRule, FilterQuality, Mask, Paint, Path, PathBuilder, Pixmap, PixmapPaint,
    PremultipliedColorU8, Rect, Transform,
};

/// Renders scenes into CPU pixmaps.
#[derive(Debug, Default)]
pub struct SoftwareRenderer {
    /// The partial path's scratch target (M171): a full-frame pixmap the
    /// region's primitives are drawn into at their absolute coordinates
    /// with no scissor mask, so the raster pipeline is exactly the full
    /// render's; only the region's rows are copied back into the frame.
    /// Reused across frames, so a warm frame allocates nothing.
    scratch: Option<Pixmap>,
}

impl SoftwareRenderer {
    /// A fresh renderer.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Rasterizes `scene` into a `width × height` pixmap over `background`.
    ///
    /// # Panics
    ///
    /// Never; returns `None` only when the pixmap cannot be allocated (0×0 or
    /// OOM).
    #[must_use]
    pub fn render(
        &mut self,
        scene: &SceneSnapshot,
        width: u32,
        height: u32,
        background: Color,
        glyphs: &mut dyn GlyphSource,
    ) -> Option<Pixmap> {
        let mut pixmap = Pixmap::new(width, height)?;
        pixmap.fill(to_skia(background));
        {
            let mut painter = pixmap.as_mut();
            for primitive in &scene.primitives {
                match primitive {
                    Primitive::Quad(quad) => Self::draw_quad(&mut painter, quad),
                    Primitive::Glyph(glyph) => Self::draw_glyph(&mut painter, glyph, glyphs),
                    Primitive::Image(image) => Self::draw_image(&mut painter, image),
                }
            }
        }
        Some(pixmap)
    }

    /// Repaints only `damage`'s regions onto the persistent `frame`
    /// framebuffer (§9.3, M3): each region is cleared to `background`, then
    /// every primitive whose extent intersects the region is redrawn in
    /// scene order.
    ///
    /// The equivalence contract (Q8): the result is pixel-identical to
    /// [`Self::render`] of the same scene over the same background, provided
    /// `frame` is the previous frame's rendering of the previous scene and
    /// the pipeline's damage covers every changed pixel (old layer extents
    /// are damage too — `PassPipeline::tick` guarantees this).
    ///
    /// `Damage::NONE` is a no-op (the present can be skipped entirely);
    /// `Damage::FULL` clears the whole frame and redraws everything.
    ///
    /// M171 makes the equality exact, not approximate: the region's
    /// primitives are drawn into `scratch` at their **absolute**
    /// coordinates with **no scissor mask**, then the region's rows are
    /// copied into `frame`. The earlier scissor mask was a mask stage in
    /// tiny-skia's raster pipeline, and that stage rounds anti-aliased
    /// coverage one channel unit away from the unmasked full render even
    /// when the mask is fully opaque; the scratch path runs the exact
    /// pipeline a full render runs, so every repainted pixel is the full
    /// render's byte.
    ///
    /// # Panics
    ///
    /// Never; returns `None` only when the frame cannot be allocated (0×0 or
    /// OOM).
    pub fn render_partial(
        &mut self,
        scene: &SceneSnapshot,
        frame: &mut Pixmap,
        damage: &Damage,
        background: Color,
        glyphs: &mut dyn GlyphSource,
    ) -> Option<()> {
        let viewport = alacer_core::geom::Size::new(
            f32::from(u16::try_from(frame.width()).unwrap_or(u16::MAX)),
            f32::from(u16::try_from(frame.height()).unwrap_or(u16::MAX)),
        );
        let regions = damage.regions(viewport);
        if regions.is_empty() {
            return Some(());
        }
        // The scratch carries the frame's dimensions so tiny-skia tiles it
        // identically (the full render's rasterization is the reference),
        // and persists so a warm frame allocates nothing.
        if self.scratch.as_ref().is_none_or(|scratch| {
            scratch.width() != frame.width() || scratch.height() != frame.height()
        }) {
            self.scratch = Some(Pixmap::new(frame.width(), frame.height())?);
        }
        let scratch = self.scratch.as_mut()?;
        for region in regions {
            // One pixel-snapped region drives everything: the clear, the
            // redraw, and the primitive-intersection test draw the same
            // line. Outward is the conservative direction: a pixel the
            // damage nominally touches is repainted, never skipped.
            let Some(snapped) = snap_region_to_pixels(&region, frame.width(), frame.height())
            else {
                continue;
            };
            clear_region(scratch, &snapped, background);
            {
                let mut painter = scratch.as_mut();
                for primitive in &scene.primitives {
                    // Only primitives reaching into this region draw. Clean
                    // ones are redrawn within the region; their pixels
                    // outside keep the previous frame's identical values.
                    if !primitive_extent(primitive).intersects(&snapped) {
                        continue;
                    }
                    match primitive {
                        Primitive::Quad(quad) => Self::draw_quad(&mut painter, quad),
                        Primitive::Glyph(glyph) => {
                            Self::draw_glyph(&mut painter, glyph, glyphs);
                        }
                        Primitive::Image(image) => Self::draw_image(&mut painter, image),
                    }
                }
            }
            copy_region(frame, scratch, &snapped);
        }
        Some(())
    }

    fn draw_quad(painter: &mut tiny_skia::PixmapMut<'_>, quad: &Quad) {
        let Some(rect) = Rect::from_xywh(
            quad.rect.origin.x,
            quad.rect.origin.y,
            quad.rect.size.width,
            quad.rect.size.height,
        ) else {
            return;
        };
        let path = quad_path(rect, quad.corner_radius);
        let clip = clip_mask(quad.clip, painter.width(), painter.height());
        let paint = Paint {
            blend_mode: tiny_skia::BlendMode::SourceOver,
            ..fill_paint(quad.color)
        };
        painter.fill_path(
            &path,
            &paint,
            FillRule::Winding,
            Transform::identity(),
            clip.as_ref(),
        );

        if quad.border_width > 0.0 && quad.border_color.a > 0 {
            // The border is the stroked ring, filled as the **annulus** —
            // the outer rounded rect (the rect stroked by `border_width`)
            // minus the inner one — under `EvenOdd`, through the same AA
            // rasterizer as the fill. tiny-skia's stroker approximates the
            // offset curve by recursive subdivision, so a stroked ring's
            // coverage has no closed form for the wgpu shader to cut at;
            // the annulus is the same two contours analytically — the
            // cross-backend pixel-equal contract (Q8) needs both backends
            // rasterizing the same curve, and the fuzz pins them to it.
            let Some(annulus) = annulus_path(rect, quad.corner_radius, quad.border_width) else {
                return;
            };
            let border_paint = Paint {
                blend_mode: tiny_skia::BlendMode::SourceOver,
                ..fill_paint(quad.border_color)
            };
            painter.fill_path(
                &annulus,
                &border_paint,
                FillRule::EvenOdd,
                Transform::identity(),
                clip.as_ref(),
            );
        }
    }

    fn draw_glyph(
        painter: &mut tiny_skia::PixmapMut<'_>,
        glyph: &Glyph,
        source: &mut dyn GlyphSource,
    ) {
        let Some(bitmap) = source.glyph_bitmap(glyph.font_id, glyph.glyph_id, glyph.size) else {
            return;
        };
        if bitmap.width == 0 || bitmap.height == 0 || bitmap.ink.is_empty() {
            return;
        }
        let Some(mut stamp) = Pixmap::new(bitmap.width, bitmap.height) else {
            return;
        };
        stamp_glyph(&mut stamp, &bitmap, glyph.color);
        let x = f32_to_i32(glyph.position.x) + bitmap.left;
        let y = f32_to_i32(glyph.position.y) + bitmap.top;
        let clip = clip_mask(glyph.clip, painter.width(), painter.height());
        painter.draw_pixmap(
            x,
            y,
            stamp.as_ref(),
            &PixmapPaint {
                opacity: 1.0,
                blend_mode: tiny_skia::BlendMode::SourceOver,
                quality: FilterQuality::Nearest,
            },
            Transform::identity(),
            clip.as_ref(),
        );
    }

    /// Blits one raster image: the source window crops into a premultiplied
    /// stamp, the destination maps it (1:1 blits are pixel-exact integer
    /// copies; scaled ones sample per [`ImageSampling`]), and the mask is
    /// the same combined clip + partial-paint scissor the quads and glyphs
    /// honor — the Q8 equivalence holds for images because the image path
    /// touches only pixels its region owns, exactly like the other kinds.
    ///
    /// The honest refusals draw nothing: missing bytes, bytes that cannot
    /// hold the declared dimensions, an empty source window, a non-positive
    /// destination, or malformed premultiplied pixels (a channel above its
    /// own alpha) — never a guessed pixel.
    fn draw_image(painter: &mut tiny_skia::PixmapMut<'_>, image: &Image) {
        if image.bytes.is_empty() || image.width == 0 || image.height == 0 {
            return;
        }
        let pixels_count = usize::try_from(image.width)
            .ok()
            .and_then(|w| {
                usize::try_from(image.height)
                    .ok()
                    .and_then(|h| w.checked_mul(h))
            })
            .and_then(|pixels| pixels.checked_mul(4));
        let Some(expected) = pixels_count else {
            return;
        };
        if image.bytes.len() < expected {
            return;
        }
        if image.dst.size.width <= 0.0 || image.dst.size.height <= 0.0 {
            return;
        }

        // The source window, clamped to the bitmap's pixel bounds.
        let bitmap_w = i32::try_from(image.width).unwrap_or(i32::MAX);
        let bitmap_h = i32::try_from(image.height).unwrap_or(i32::MAX);
        let x0 = f32_to_i32(image.src.origin.x).clamp(0, bitmap_w);
        let y0 = f32_to_i32(image.src.origin.y).clamp(0, bitmap_h);
        let x1 = f32_to_i32(image.src.origin.x + image.src.size.width).clamp(0, bitmap_w);
        let y1 = f32_to_i32(image.src.origin.y + image.src.size.height).clamp(0, bitmap_h);
        let (src_w, src_h) = (x1 - x0, y1 - y0);
        if src_w <= 0 || src_h <= 0 {
            return;
        }
        let (src_w, src_h) = (
            u32::try_from(src_w).unwrap_or(0),
            u32::try_from(src_h).unwrap_or(0),
        );

        let Some(mut stamp) = Pixmap::new(src_w, src_h) else {
            return;
        };
        {
            let stamp_pixels = stamp.pixels_mut();
            let row_stride = i64::from(bitmap_w);
            for row in 0..src_h {
                for col in 0..src_w {
                    let index = (i64::from(y0 + i32::try_from(row).unwrap_or(0)) * row_stride)
                        + i64::from(x0 + i32::try_from(col).unwrap_or(0));
                    let byte = |offset: i64| -> u8 {
                        let index = usize::try_from(index * 4 + offset).unwrap_or(usize::MAX);
                        image.bytes.get(index).copied().unwrap_or(0)
                    };
                    // The bytes are premultiplied already; a malformed pixel
                    // (a channel above its alpha) is refused by absence.
                    if let Some(pixel) =
                        PremultipliedColorU8::from_rgba(byte(0), byte(1), byte(2), byte(3))
                    {
                        let slot = usize::try_from(row).ok().and_then(|r| {
                            usize::try_from(src_w).ok().and_then(|w| {
                                r.checked_mul(w).and_then(|base| {
                                    base.checked_add(usize::try_from(col).unwrap_or(0))
                                })
                            })
                        });
                        if let Some(slot) = slot
                            && let Some(target) = stamp_pixels.get_mut(slot)
                        {
                            *target = pixel;
                        }
                    }
                }
            }
        }

        let clip = clip_mask(image.clip, painter.width(), painter.height());
        let quality = match image.sampling {
            ImageSampling::Nearest => FilterQuality::Nearest,
            ImageSampling::Bilinear => FilterQuality::Bilinear,
        };
        let scale_x = image.dst.size.width / u32_to_f32(src_w);
        let scale_y = image.dst.size.height / u32_to_f32(src_h);
        let transform = Transform::from_row(
            scale_x,
            0.0,
            0.0,
            scale_y,
            image.dst.origin.x,
            image.dst.origin.y,
        );
        painter.draw_pixmap(
            0,
            0,
            stamp.as_ref(),
            &PixmapPaint {
                opacity: 1.0,
                blend_mode: tiny_skia::BlendMode::SourceOver,
                quality,
            },
            transform,
            clip.as_ref(),
        );
    }
}

fn fill_paint(color: Color) -> Paint<'static> {
    let mut paint = Paint::default();
    paint.set_color(to_skia(color));
    paint.anti_alias = true;
    paint
}

fn to_skia(color: Color) -> tiny_skia::Color {
    tiny_skia::Color::from_rgba8(color.r, color.g, color.b, color.a)
}

/// The mask for one optional clip rect (the primitive's own clip).
fn clip_mask(clip: Option<alacer_core::geom::Rect>, width: u32, height: u32) -> Option<Mask> {
    let clip = clip?;
    rect_mask(clip, width, height)
}

fn rect_mask(clip: alacer_core::geom::Rect, width: u32, height: u32) -> Option<Mask> {
    let mut mask = Mask::new(width, height)?;
    let rect = Rect::from_xywh(
        clip.origin.x,
        clip.origin.y,
        clip.size.width,
        clip.size.height,
    )?;
    let path = PathBuilder::from_rect(rect);
    mask.fill_path(&path, FillRule::Winding, false, Transform::identity());
    Some(mask)
}

/// Clears one region to `background` (the partial path's erase step) in
/// the scratch target. The region is pixel-snapped
/// ([`snap_region_to_pixels`]), so the non-AA fill covers whole pixels
/// exactly.
fn clear_region(frame: &mut Pixmap, region: &alacer_core::geom::Rect, background: Color) {
    let Some(rect) = Rect::from_xywh(
        region.origin.x,
        region.origin.y,
        region.size.width,
        region.size.height,
    ) else {
        return;
    };
    let mut paint = Paint::default();
    paint.set_color(to_skia(background));
    frame.fill_rect(rect, &paint, Transform::identity(), None);
}

/// Copies one pixel-snapped region's rows from the scratch target back into
/// the frame: a plain byte copy, so the region's pixels are the full
/// render's exactly and nothing outside the region is touched.
fn copy_region(frame: &mut Pixmap, source: &Pixmap, region: &alacer_core::geom::Rect) {
    let x0 = f32_to_u32(region.origin.x);
    let y0 = f32_to_u32(region.origin.y);
    let width = f32_to_u32(region.size.width);
    let height = f32_to_u32(region.size.height);
    let stride = usize::try_from(frame.width())
        .unwrap_or(0)
        .saturating_mul(4);
    let row_bytes = usize::try_from(width).unwrap_or(0).saturating_mul(4);
    if row_bytes == 0 || stride == 0 {
        return;
    }
    let source = source.data();
    let frame_data = frame.data_mut();
    for row in 0..usize::try_from(height).unwrap_or(0) {
        let offset = (usize::try_from(y0).unwrap_or(0) + row) * stride
            + usize::try_from(x0).unwrap_or(0) * 4;
        let Some(destination) = frame_data.get_mut(offset..offset + row_bytes) else {
            return;
        };
        let Some(pixels) = source.get(offset..offset + row_bytes) else {
            return;
        };
        destination.copy_from_slice(pixels);
    }
}

/// The region's whole-pixel form: integer bounds expanded outward (the
/// floor of the left/top edge, the ceil of the right/bottom), clamped to
/// the pixmap.
///
/// The clear, the scissor mask, and the primitive-intersection test must
/// draw the same line: tiny-skia's non-AA mask fill and rect fill
/// disagree at sub-pixel edges — the Q8 equivalence fuzz caught boundary
/// pixels repainting over stale blends — and any disagreement shows up
/// as boundary pixels that never match the full render. Outward is the
/// conservative direction: a pixel the damage nominally touches (its
/// area intersects the rect) is repainted, never skipped.
fn snap_region_to_pixels(
    region: &alacer_core::geom::Rect,
    width: u32,
    height: u32,
) -> Option<alacer_core::geom::Rect> {
    alacer_core::geom::snap_region_to_pixels(region, width, height)
}

/// The arc's parabola inset at one row: the quadratic bezier `quad_to`
/// corner arc (control at the rect corner) has the exact closed form
/// `inset(u) = r − 2·√(r·u) + u` for `u` rows past the arc's flat edge —
/// the shared curve both backends rasterize. `u` is clamped into the
/// arc's row span, so a supersample row that only clips the arc's end
/// reads the endpoint the walk itself starts from.
#[must_use]
fn arc_inset(radius: f32, u: f32) -> f32 {
    let u = u.clamp(0.0, radius);
    if radius <= 0.0 || u <= 0.0 {
        return radius;
    }
    radius - 2.0 * (radius * u).sqrt() + u
}

/// Emits one corner arc as a **polyline of quarter-row segments**: the
/// vertices sit on the absolute quarter-pixel row grid (every supersample
/// row the rasterizer walks gets its own vertex), with the arc's two
/// endpoints kept exact. tiny-skia's bezier walk forward-differences the
/// curve in fixed point — a parametrization no closed form can shadow —
/// but a polyline's `LineEdge` per quarter-row segment starts exactly at
/// its vertex, so the scanline's crossing for every supersample row IS
/// the vertex x. The wgpu shader evaluates the same clamped parabola at
/// the same rows: one curve, two backends, pixel-equal (Q8).
fn push_arc(b: &mut PathBuilder, start: Point, end: Point, x_at: impl Fn(f32) -> f32) {
    // Walk the absolute quarter-row grid strictly between the endpoints,
    // in the traversal's y direction; the endpoints themselves stay exact
    // (the endpoint calls below land on them with the exact x). The
    // range arithmetic carries the exclusion a grid-row-equals-endpoint
    // test used to perform: the first interior row past an edge is
    // `floor(q) + 1` and the last is `ceil(q) − 1` — a grid row landing
    // exactly on the edge is excluded whether or not the edge sits on
    // the grid, so the walk never re-lands on a vertex the endpoint
    // calls already own, and the loop needs no float comparison.
    let rows: Vec<i32> = if end.y >= start.y {
        let first = alacer_core::num::f32_to_i32((start.y * 4.0).floor()) + 1;
        let last = alacer_core::num::f32_to_i32((end.y * 4.0).ceil()) - 1;
        (first..=last).collect()
    } else {
        let first = alacer_core::num::f32_to_i32((end.y * 4.0).floor()) + 1;
        let last = alacer_core::num::f32_to_i32((start.y * 4.0).ceil()) - 1;
        (first..=last).rev().collect()
    };
    for m in rows {
        let y = alacer_core::num::i32_to_f32(m) / 4.0;
        b.line_to(x_at(y), y);
    }
    b.line_to(end.x, end.y);
}

/// Builds the quad path — sharp when `radius` is 0, rounded otherwise.
#[must_use]
#[expect(
    clippy::expect_used,
    reason = "a closed path with finite points finishes; the builder refuses only on non-finite input, which the radius clamp rules out (ADR-0172)"
)]
fn quad_path(rect: Rect, radius: f32) -> Path {
    let r = radius
        .max(0.0)
        .min(rect.width() * 0.5)
        .min(rect.height() * 0.5);
    if r <= 0.0 {
        return PathBuilder::from_rect(rect);
    }
    let x0 = rect.left();
    let y0 = rect.top();
    let x1 = rect.right();
    let y1 = rect.bottom();
    let mut b = PathBuilder::new();
    b.move_to(x0 + r, y0);
    b.line_to(x1 - r, y0);
    push_arc(
        &mut b,
        Point::new(x1 - r, y0),
        Point::new(x1, y0 + r),
        |y| x1 - arc_inset(r, y - y0),
    );
    b.line_to(x1, y1 - r);
    push_arc(
        &mut b,
        Point::new(x1, y1 - r),
        Point::new(x1 - r, y1),
        |y| x1 - arc_inset(r, y1 - y),
    );
    b.line_to(x0 + r, y1);
    push_arc(
        &mut b,
        Point::new(x0 + r, y1),
        Point::new(x0, y1 - r),
        |y| x0 + arc_inset(r, y1 - y),
    );
    b.line_to(x0, y0 + r);
    push_arc(
        &mut b,
        Point::new(x0, y0 + r),
        Point::new(x0 + r, y0),
        |y| x0 + arc_inset(r, y - y0),
    );
    b.close();
    b.finish().expect("rounded path")
}

/// Builds the stroked ring as an **annulus path**: the rect stroked by
/// `width` (the outer rounded rect) with the eroded one as a second
/// contour — filled under `EvenOdd`, the second contour subtracts. The
/// contours are the exact analytic curves the wgpu shader's ring branch
/// replicates (`rr_x_interval` at `radius ± width/2` over the stroked
/// extents), so both backends rasterize the same ring.
///
/// `None` when the stroke swallows the shape (the eroded rect collapses)
/// — the caller fills the outer contour alone, the ring there is the
/// whole rect.
#[must_use]
fn annulus_path(rect: Rect, radius: f32, width: f32) -> Option<Path> {
    let band = width * 0.5;
    let mut b = PathBuilder::new();
    let outer = Rect::from_xywh(
        rect.left() - band,
        rect.top() - band,
        rect.width() + width,
        rect.height() + width,
    )?;
    push_contour(&mut b, outer, radius + band);
    let inner = Rect::from_xywh(
        rect.left() + band,
        rect.top() + band,
        rect.width() - width,
        rect.height() - width,
    )?;
    if inner.width() > 0.0 && inner.height() > 0.0 {
        push_contour(&mut b, inner, (radius - band).max(0.0));
    }
    b.finish()
}

/// Pushes one rounded-rect contour (the [`quad_path`] walk — the arcs are
/// quarter-row polylines, see [`push_arc`]).
fn push_contour(b: &mut PathBuilder, rect: Rect, radius: f32) {
    let r = radius
        .max(0.0)
        .min(rect.width() * 0.5)
        .min(rect.height() * 0.5);
    if r <= 0.0 {
        b.push_rect(rect);
        return;
    }
    let x0 = rect.left();
    let y0 = rect.top();
    let x1 = rect.right();
    let y1 = rect.bottom();
    b.move_to(x0 + r, y0);
    b.line_to(x1 - r, y0);
    push_arc(b, Point::new(x1 - r, y0), Point::new(x1, y0 + r), |y| {
        x1 - arc_inset(r, y - y0)
    });
    b.line_to(x1, y1 - r);
    push_arc(b, Point::new(x1, y1 - r), Point::new(x1 - r, y1), |y| {
        x1 - arc_inset(r, y1 - y)
    });
    b.line_to(x0 + r, y1);
    push_arc(b, Point::new(x0 + r, y1), Point::new(x0, y1 - r), |y| {
        x0 + arc_inset(r, y1 - y)
    });
    b.line_to(x0, y0 + r);
    push_arc(b, Point::new(x0, y0 + r), Point::new(x0 + r, y0), |y| {
        x0 + arc_inset(r, y - y0)
    });
}

/// Converts a glyph's ink into a premultiplied RGBA stamp.
///
/// Coverage is tinted by the text color; a color glyph stamps its own RGBA
/// pixels untinted (the text color's RGB is ignored), with the text color's
/// alpha kept as the run's opacity.
fn stamp_glyph(stamp: &mut Pixmap, bitmap: &alacer_core::scene::GlyphBitmap, color: Color) {
    if let alacer_core::scene::GlyphInk::Color(rgba) = &bitmap.ink {
        stamp_color(stamp, rgba, color);
        return;
    }
    let pixels = stamp.pixels_mut();
    let Some(coverage) = bitmap.ink.coverage() else {
        return;
    };
    let cov_scale = f32::from(color.a) / 255.0;
    for (index, coverage) in coverage.iter().enumerate() {
        let Some(pixel) = pixels.get_mut(index) else {
            break;
        };
        if *coverage == 0 {
            continue;
        }
        let alpha = f32::from(*coverage) * cov_scale;
        let a = f32_to_u8(alpha);
        // Premultiplied channels scale by alpha/255 — the raw 0..=255 alpha
        // would push every non-black channel past 255 (clamped to white).
        let ink = alpha / 255.0;
        let premul = PremultipliedColorU8::from_rgba(
            f32_to_u8(f32::from(color.r) * ink),
            f32_to_u8(f32::from(color.g) * ink),
            f32_to_u8(f32::from(color.b) * ink),
            a,
        );
        if let Some(p) = premul {
            *pixel = p;
        }
    }
}

/// Stamps straight RGBA color pixels, premultiplying and folding the run's
/// opacity. The text color's RGB never tints a color glyph.
fn stamp_color(stamp: &mut Pixmap, rgba: &[u8], color: Color) {
    let pixels = stamp.pixels_mut();
    let opacity = u16::from(color.a);
    let (pixels_rgba, _) = rgba.as_chunks::<4>();
    for (index, pixel) in pixels_rgba.iter().enumerate() {
        let Some(dst) = pixels.get_mut(index) else {
            break;
        };
        let alpha = (u16::from(pixel[3]) * opacity) / 255;
        if alpha == 0 {
            continue;
        }
        let alpha = u8::try_from(alpha).unwrap_or(u8::MAX);
        let premultiply = |channel: u8| {
            u8::try_from((u16::from(channel) * u16::from(alpha)) / 255).unwrap_or(u8::MAX)
        };
        if let Some(premul) = PremultipliedColorU8::from_rgba(
            premultiply(pixel[0]),
            premultiply(pixel[1]),
            premultiply(pixel[2]),
            alpha,
        ) {
            *dst = premul;
        }
    }
}

/// A glyph source backed by a closure — for tests and benches.
pub struct ClosureGlyphSource<'a, F>
where
    F: FnMut(u64, u32, f32) -> Option<alacer_core::scene::GlyphBitmap>,
{
    source: &'a mut F,
}

impl<'a, F> ClosureGlyphSource<'a, F>
where
    F: FnMut(u64, u32, f32) -> Option<alacer_core::scene::GlyphBitmap>,
{
    /// Wraps a closure.
    #[must_use]
    pub fn new(source: &'a mut F) -> Self {
        Self { source }
    }
}

impl<F> GlyphSource for ClosureGlyphSource<'_, F>
where
    F: FnMut(u64, u32, f32) -> Option<alacer_core::scene::GlyphBitmap>,
{
    fn glyph_bitmap(
        &mut self,
        font_id: u64,
        glyph_id: u32,
        size: f32,
    ) -> Option<alacer_core::scene::GlyphBitmap> {
        (self.source)(font_id, glyph_id, size)
    }
}

/// Builds a fully-opaque coverage bitmap spanning `w × h` (test helper).
#[must_use]
pub fn solid_bitmap(w: u32, h: u32, left: i32, top: i32) -> alacer_core::scene::GlyphBitmap {
    let len = usize::try_from(w * h).unwrap_or(0);
    alacer_core::scene::GlyphBitmap {
        left,
        top,
        width: w,
        height: h,
        ink: alacer_core::scene::GlyphInk::Coverage(Arc::from(
            vec![255_u8; len].into_boxed_slice(),
        )),
    }
}

/// Decodes a PNG into the raster image primitive's byte contract:
/// premultiplied RGBA8, row-major, beside its pixel dimensions. Returns
/// `None` when `png` is not a decodable PNG — the honest absence, never a
/// guessed raster. This is the consumer door the embedded-asset path rides
/// (`include_bytes!` + this decode = a picture in the journal).
#[must_use]
pub fn decode_png_rgba(png: &[u8]) -> Option<(u32, u32, Arc<[u8]>)> {
    let pixmap = Pixmap::decode_png(png).ok()?;
    let width = pixmap.width();
    let height = pixmap.height();
    // tiny-skia's pixmap rows are already premultiplied RGBA — the
    // primitive's contract verbatim, copied as decoded.
    let rgba = pixmap.data().to_vec();
    Some((width, height, Arc::from(rgba.into_boxed_slice())))
}

#[cfg(test)]
mod tests {
    use super::{ClosureGlyphSource, SoftwareRenderer, solid_bitmap};
    use alacer_core::color::Color;
    use alacer_core::damage::{Damage, DamageBuilder};
    use alacer_core::geom::{Point, Rect, Size};
    use alacer_core::scene::{Glyph, Primitive, Quad, SceneSnapshot, primitive_extent};
    use std::sync::Arc;

    fn render_with<F>(scene: &SceneSnapshot, source: &mut F) -> Option<tiny_skia::Pixmap>
    where
        F: FnMut(u64, u32, f32) -> Option<alacer_core::scene::GlyphBitmap>,
    {
        let mut src = ClosureGlyphSource::new(source);
        SoftwareRenderer::new().render(scene, 40, 30, Color::WHITE, &mut src)
    }

    /// Renders `scene` partially onto `prev` with `damage` and compares the
    /// result pixel-by-pixel with a full render of the same scene.
    fn assert_partial_equals_full(
        prev_scene: &SceneSnapshot,
        scene: &SceneSnapshot,
        damage: &Damage,
        source: &mut dyn alacer_core::scene::GlyphSource,
        width: u32,
        height: u32,
    ) {
        let mut full_renderer = SoftwareRenderer::new();
        let mut partial_renderer = SoftwareRenderer::new();
        let expected = full_renderer
            .render(scene, width, height, Color::WHITE, source)
            .expect("full render");
        let mut no_glyphs =
            |_f: u64, _g: u32, _s: f32| -> Option<alacer_core::scene::GlyphBitmap> { None };
        let mut prev = full_renderer
            .render(
                prev_scene,
                width,
                height,
                Color::WHITE,
                &mut ClosureGlyphSource::new(&mut no_glyphs),
            )
            .expect("prev render");
        partial_renderer
            .render_partial(scene, &mut prev, damage, Color::WHITE, source)
            .expect("partial render");
        for y in 0..height {
            for x in 0..width {
                let a = prev.pixel(x, y).expect("in bounds");
                let b = expected.pixel(x, y).expect("in bounds");
                assert_eq!(
                    (a.red(), a.green(), a.blue()),
                    (b.red(), b.green(), b.blue()),
                    "partial != full at ({x},{y})"
                );
            }
        }
    }

    #[test]
    fn partial_repaint_matches_full_repaint_on_a_color_flip() {
        let prev_scene = SceneSnapshot {
            primitives: vec![Primitive::Quad(Quad::filled(
                Rect::new(Point::new(4.0, 4.0), Size::new(20.0, 16.0)),
                Color::rgb(255, 0, 0),
            ))],
        };
        let scene = SceneSnapshot {
            primitives: vec![Primitive::Quad(Quad::filled(
                Rect::new(Point::new(4.0, 4.0), Size::new(20.0, 16.0)),
                Color::rgb(0, 0, 255),
            ))],
        };
        let mut damage = DamageBuilder::new();
        damage.add(Rect::new(Point::new(4.0, 4.0), Size::new(20.0, 16.0)));
        let damage = damage.finish(Size::new(40.0, 30.0));
        assert!(!damage.is_full());
        let mut glyphs =
            |_f: u64, _g: u32, _s: f32| -> Option<alacer_core::scene::GlyphBitmap> { None };
        let mut source = ClosureGlyphSource::new(&mut glyphs);
        assert_partial_equals_full(&prev_scene, &scene, &damage, &mut source, 40, 30);
    }

    #[test]
    fn partial_repaint_matches_full_repaint_on_a_move() {
        let prev_scene = SceneSnapshot {
            primitives: vec![Primitive::Quad(Quad::filled(
                Rect::new(Point::new(2.0, 2.0), Size::new(12.0, 12.0)),
                Color::rgb(30, 200, 30),
            ))],
        };
        let scene = SceneSnapshot {
            primitives: vec![Primitive::Quad(Quad::filled(
                Rect::new(Point::new(24.0, 14.0), Size::new(12.0, 12.0)),
                Color::rgb(30, 200, 30),
            ))],
        };
        let mut damage = DamageBuilder::new();
        damage.add(Rect::new(Point::new(2.0, 2.0), Size::new(12.0, 12.0)));
        damage.add(Rect::new(Point::new(24.0, 14.0), Size::new(12.0, 12.0)));
        let damage = damage.finish(Size::new(40.0, 30.0));
        let mut glyphs =
            |_f: u64, _g: u32, _s: f32| -> Option<alacer_core::scene::GlyphBitmap> { None };
        let mut source = ClosureGlyphSource::new(&mut glyphs);
        assert_partial_equals_full(&prev_scene, &scene, &damage, &mut source, 40, 30);
    }

    #[test]
    fn partial_repaint_matches_full_repaint_with_glyphs() {
        let glyph = |x: f32| {
            Primitive::Glyph(Glyph {
                position: Point::new(x, 20.0),
                size: 16.0,
                color: Color::BLACK,
                font_id: 1,
                glyph_id: 65,
                clip: None,
            })
        };
        let prev_scene = SceneSnapshot {
            primitives: vec![glyph(4.0), glyph(12.0)],
        };
        let scene = SceneSnapshot {
            primitives: vec![glyph(4.0), glyph(26.0)],
        };
        let mut damage = DamageBuilder::new();
        // The pipeline damages the old layer extents and the new ones.
        for primitive in scene.primitives.iter().chain(prev_scene.primitives.iter()) {
            damage.add(primitive_extent(primitive));
        }
        let damage = damage.finish(Size::new(40.0, 30.0));
        let mut glyphs = |_f: u64, _g: u32, _s: f32| Some(solid_bitmap(6, 12, 0, -10));
        let mut source = ClosureGlyphSource::new(&mut glyphs);
        assert_partial_equals_full(&prev_scene, &scene, &damage, &mut source, 40, 30);
    }

    #[test]
    fn full_damage_repaints_everything() {
        let prev_scene = SceneSnapshot {
            primitives: vec![Primitive::Quad(Quad::filled(
                Rect::new(Point::new(0.0, 0.0), Size::new(40.0, 30.0)),
                Color::rgb(10, 10, 10),
            ))],
        };
        let scene = SceneSnapshot::default();
        let mut prev = SoftwareRenderer::new()
            .render(
                &prev_scene,
                40,
                30,
                Color::WHITE,
                &mut ClosureGlyphSource::new(&mut |_f, _g, _s| None),
            )
            .expect("prev");
        let expected = SoftwareRenderer::new()
            .render(
                &scene,
                40,
                30,
                Color::WHITE,
                &mut ClosureGlyphSource::new(&mut |_f, _g, _s| None),
            )
            .expect("expected");
        SoftwareRenderer::new()
            .render_partial(
                &scene,
                &mut prev,
                &Damage::FULL,
                Color::WHITE,
                &mut ClosureGlyphSource::new(&mut |_f, _g, _s| None),
            )
            .expect("partial");
        for y in 0..30_u32 {
            for x in 0..40_u32 {
                let a = prev.pixel(x, y).expect("in bounds");
                let b = expected.pixel(x, y).expect("in bounds");
                assert_eq!(
                    (a.red(), a.green(), a.blue()),
                    (b.red(), b.green(), b.blue())
                );
            }
        }
    }

    #[test]
    fn none_damage_leaves_the_frame_untouched() {
        let prev_scene = SceneSnapshot {
            primitives: vec![Primitive::Quad(Quad::filled(
                Rect::new(Point::new(0.0, 0.0), Size::new(40.0, 30.0)),
                Color::rgb(10, 10, 10),
            ))],
        };
        let scene = SceneSnapshot::default();
        let mut prev = SoftwareRenderer::new()
            .render(
                &prev_scene,
                40,
                30,
                Color::WHITE,
                &mut ClosureGlyphSource::new(&mut |_f, _g, _s| None),
            )
            .expect("prev");
        SoftwareRenderer::new()
            .render_partial(
                &scene,
                &mut prev,
                &Damage::NONE,
                Color::WHITE,
                &mut ClosureGlyphSource::new(&mut |_f, _g, _s| None),
            )
            .expect("partial");
        let pixel = prev.pixel(1, 1).expect("in bounds");
        assert_eq!((pixel.red(), pixel.green(), pixel.blue()), (10, 10, 10));
    }

    /// A tiny deterministic LCG — the equivalence fuzz (Q8) needs
    /// reproducible pseudo-randomness, no external crate.
    struct Lcg(u64);

    impl Lcg {
        fn next(&mut self) -> u64 {
            self.0 = self
                .0
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            self.0 >> 11
        }

        fn below(&mut self, bound: u64) -> u64 {
            self.next() % bound
        }
    }

    #[test]
    #[expect(
        clippy::too_many_lines,
        reason = "the fuzz loop is one seeded scenario script; splitting it would separate the generator from its invariants"
    )]
    fn equivalence_fuzz_partial_matches_full_over_random_edits() {
        let mut rng = Lcg(0x5EED);
        let width = 64_u32;
        let height = 48_u32;
        let viewport = Size::new(
            f32::from(u16::try_from(width).unwrap_or(0)),
            f32::from(u16::try_from(height).unwrap_or(0)),
        );

        let mut prev_scene = SceneSnapshot::default();
        let mut prev = SoftwareRenderer::new()
            .render(
                &prev_scene,
                width,
                height,
                Color::WHITE,
                &mut ClosureGlyphSource::new(&mut |_f, _g, _s| None),
            )
            .expect("initial frame");

        let mut renderer = SoftwareRenderer::new();
        for _step in 0..64 {
            // Mutate the scene: move/recolor one or two quads, add or remove.
            let mut primitives = prev_scene.primitives.clone();
            let action = rng.below(4);
            match action {
                0 if !primitives.is_empty() => {
                    let index = rng.below(u64::try_from(primitives.len()).unwrap_or(1));
                    if let Some(Primitive::Quad(quad)) =
                        primitives.get_mut(usize::try_from(index).expect("in range"))
                    {
                        quad.color = Color::rgb(
                            u8::try_from(rng.below(256)).unwrap_or(0),
                            u8::try_from(rng.below(256)).unwrap_or(0),
                            u8::try_from(rng.below(256)).unwrap_or(0),
                        );
                    }
                }
                1 if !primitives.is_empty() => {
                    let index = rng.below(u64::try_from(primitives.len()).unwrap_or(1));
                    if let Some(Primitive::Quad(quad)) =
                        primitives.get_mut(usize::try_from(index).expect("in range"))
                    {
                        quad.rect = Rect::new(
                            Point::new(
                                f32::from(u8::try_from(rng.below(50)).unwrap_or(0)),
                                f32::from(u8::try_from(rng.below(38)).unwrap_or(0)),
                            ),
                            Size::new(
                                f32::from(u8::try_from(rng.below(20)).unwrap_or(1)) + 1.0,
                                f32::from(u8::try_from(rng.below(20)).unwrap_or(1)) + 1.0,
                            ),
                        );
                    }
                }
                2 => {
                    primitives.push(Primitive::Quad(Quad::filled(
                        Rect::new(
                            Point::new(
                                f32::from(u8::try_from(rng.below(50)).unwrap_or(0)),
                                f32::from(u8::try_from(rng.below(38)).unwrap_or(0)),
                            ),
                            Size::new(
                                f32::from(u8::try_from(rng.below(16)).unwrap_or(1)) + 1.0,
                                f32::from(u8::try_from(rng.below(16)).unwrap_or(1)) + 1.0,
                            ),
                        ),
                        Color::rgb(
                            u8::try_from(rng.below(256)).unwrap_or(0),
                            u8::try_from(rng.below(256)).unwrap_or(0),
                            u8::try_from(rng.below(256)).unwrap_or(0),
                        ),
                    )));
                }
                _ if !primitives.is_empty() => {
                    let index = rng.below(u64::try_from(primitives.len()).unwrap_or(1));
                    primitives.remove(usize::try_from(index).expect("in range"));
                }
                _ => {}
            }
            let scene = SceneSnapshot { primitives };

            // The pipeline's damage rule: every old and new primitive extent.
            let mut damage = DamageBuilder::new();
            for primitive in prev_scene.primitives.iter().chain(scene.primitives.iter()) {
                damage.add(primitive_extent(primitive));
            }
            let damage = damage.finish(viewport);

            let expected = SoftwareRenderer::new()
                .render(
                    &scene,
                    width,
                    height,
                    Color::WHITE,
                    &mut ClosureGlyphSource::new(&mut |_f, _g, _s| None),
                )
                .expect("full render");
            let mut glyphs =
                |_f: u64, _g: u32, _s: f32| -> Option<alacer_core::scene::GlyphBitmap> { None };
            let mut source = ClosureGlyphSource::new(&mut glyphs);
            renderer
                .render_partial(&scene, &mut prev, &damage, Color::WHITE, &mut source)
                .expect("partial render");

            for y in 0..height {
                for x in 0..width {
                    let a = prev.pixel(x, y).expect("in bounds");
                    let b = expected.pixel(x, y).expect("in bounds");
                    assert_eq!(
                        (a.red(), a.green(), a.blue()),
                        (b.red(), b.green(), b.blue()),
                        "step fuzz partial != full at ({x},{y}) after step {action}"
                    );
                }
            }
            prev_scene = scene;
        }
    }

    #[test]
    fn blank_scene_renders_the_background() {
        let pixmap = render_with(
            &SceneSnapshot::default(),
            &mut |_f: u64, _g: u32, _s: f32| None,
        )
        .expect("pixmap");
        let pixel = pixmap.pixel(20, 15).expect("in bounds");
        assert_eq!((pixel.red(), pixel.green(), pixel.blue()), (255, 255, 255));
    }

    #[test]
    fn quad_fill_lands_on_expected_pixels() {
        let scene = SceneSnapshot {
            primitives: vec![Primitive::Quad(Quad::filled(
                Rect::new(Point::new(5.0, 5.0), Size::new(20.0, 10.0)),
                Color::rgb(255, 0, 0),
            ))],
        };
        let pixmap = render_with(&scene, &mut |_f: u64, _g: u32, _s: f32| None).expect("pixmap");
        let inside = pixmap.pixel(15, 10).expect("in bounds");
        assert_eq!((inside.red(), inside.green(), inside.blue()), (255, 0, 0));
        let outside = pixmap.pixel(2, 2).expect("in bounds");
        assert_eq!(outside.red(), 255, "background untouched outside the quad");
        assert_eq!(outside.green(), 255);
    }

    #[test]
    fn rounded_corners_leave_the_sharp_corner_untouched() {
        let scene = SceneSnapshot {
            primitives: vec![Primitive::Quad(Quad {
                rect: Rect::new(Point::new(5.0, 5.0), Size::new(20.0, 20.0)),
                color: Color::BLACK,
                corner_radius: 10.0,
                border_color: Color::TRANSPARENT,
                border_width: 0.0,
                clip: None,
            })],
        };
        let pixmap = render_with(&scene, &mut |_f: u64, _g: u32, _s: f32| None).expect("pixmap");
        let corner = pixmap.pixel(6, 6).expect("in bounds");
        assert!(
            corner.red() > 200,
            "sharp corner outside the radius stays background"
        );
        let center = pixmap.pixel(15, 15).expect("in bounds");
        assert!(center.red() < 50, "center is filled");
    }

    #[test]
    fn glyphs_blend_coverage_with_color() {
        let scene = SceneSnapshot {
            primitives: vec![Primitive::Glyph(Glyph {
                position: Point::new(10.0, 20.0),
                size: 16.0,
                color: Color::BLACK,
                font_id: 1,
                glyph_id: 65,
                clip: None,
            })],
        };
        let mut source = |_f: u64, _g: u32, _s: f32| Some(solid_bitmap(4, 4, 0, 0));
        let pixmap = render_with(&scene, &mut source).expect("pixmap");
        let inked = pixmap.pixel(10, 20).expect("in bounds");
        assert!(inked.red() < 50, "full coverage paints the glyph color");
    }

    #[test]
    fn glyph_color_channels_survive_the_coverage_blend() {
        // Non-black colors catch premultiply overflows: every channel scaled
        // by the raw 0..=255 alpha would clamp to white.
        let scene = SceneSnapshot {
            primitives: vec![Primitive::Glyph(Glyph {
                position: Point::new(10.0, 20.0),
                size: 16.0,
                color: Color::rgb(200, 30, 40),
                font_id: 1,
                glyph_id: 65,
                clip: None,
            })],
        };
        let mut source = |_f: u64, _g: u32, _s: f32| Some(solid_bitmap(4, 4, 0, 0));
        let pixmap = render_with(&scene, &mut source).expect("pixmap");
        let inked = pixmap.pixel(10, 20).expect("in bounds");
        assert!(
            (i32::from(inked.red()) - 200).abs() <= 6,
            "red channel must match the glyph color, got {}",
            inked.red()
        );
        assert!(
            (i32::from(inked.green()) - 30).abs() <= 6,
            "green channel must match the glyph color, got {}",
            inked.green()
        );
        assert!(
            (i32::from(inked.blue()) - 40).abs() <= 6,
            "blue channel must match the glyph color, got {}",
            inked.blue()
        );
        assert_eq!(inked.alpha(), 255, "full coverage is fully opaque");
    }

    #[test]
    fn half_coverage_blends_to_half_alpha() {
        let scene = SceneSnapshot {
            primitives: vec![Primitive::Glyph(Glyph {
                position: Point::new(10.0, 20.0),
                size: 16.0,
                color: Color::rgb(200, 30, 40),
                font_id: 1,
                glyph_id: 65,
                clip: None,
            })],
        };
        let mut source = |_f: u64, _g: u32, _s: f32| {
            let mut bitmap = solid_bitmap(2, 2, 0, 0);
            bitmap.ink = alacer_core::scene::GlyphInk::Coverage(Arc::from(
                vec![128_u8; 4].into_boxed_slice(),
            ));
            Some(bitmap)
        };
        let pixmap = render_with(&scene, &mut source).expect("pixmap");
        let blended = pixmap.pixel(10, 20).expect("in bounds");
        // Source-over onto the opaque white background: the result stays
        // opaque, and red = premul_src + (1 - a_src)·dst
        //             = 200·128/255 + (1 − 128/255)·255 ≈ 100 + 127 = 227.
        assert!(
            (i32::from(blended.red()) - 227).abs() <= 8,
            "half coverage blends src over dst, got {}",
            blended.red()
        );
        // A black stamp at the same coverage proves the dst contribution is
        // the background, not a color error: 0 + 127 ≈ 127.
        let scene_dark = SceneSnapshot {
            primitives: vec![Primitive::Glyph(Glyph {
                position: Point::new(10.0, 20.0),
                size: 16.0,
                color: Color::BLACK,
                font_id: 1,
                glyph_id: 65,
                clip: None,
            })],
        };
        let pixmap_dark = render_with(&scene_dark, &mut source).expect("pixmap");
        let dark = pixmap_dark.pixel(10, 20).expect("in bounds");
        assert!(
            (i32::from(dark.red()) - 127).abs() <= 8,
            "black at half coverage leaves the white background at half strength, got {}",
            dark.red()
        );
    }

    #[test]
    fn clip_keeps_glyphs_inside_the_region() {
        let scene = SceneSnapshot {
            primitives: vec![Primitive::Glyph(Glyph {
                position: Point::new(10.0, 20.0),
                size: 16.0,
                color: Color::BLACK,
                font_id: 1,
                glyph_id: 65,
                clip: Some(Rect::new(Point::new(0.0, 0.0), Size::new(5.0, 5.0))),
            })],
        };
        let mut source = |_f: u64, _g: u32, _s: f32| Some(solid_bitmap(4, 4, 0, 0));
        let pixmap = render_with(&scene, &mut source).expect("pixmap");
        let outside = pixmap.pixel(10, 20).expect("in bounds");
        assert!(
            outside.red() > 200,
            "glyph outside the clip stays background"
        );
    }

    #[test]
    fn borders_stroke_the_outline() {
        let scene = SceneSnapshot {
            primitives: vec![Primitive::Quad(Quad {
                rect: Rect::new(Point::new(5.0, 5.0), Size::new(20.0, 20.0)),
                color: Color::WHITE,
                corner_radius: 0.0,
                border_color: Color::BLACK,
                border_width: 2.0,
                clip: None,
            })],
        };
        let pixmap = render_with(&scene, &mut |_f: u64, _g: u32, _s: f32| None).expect("pixmap");
        // The stroke is centered on the path: the rect edge sits at x=5, so the
        // darkest pixels are exactly on the edge line.
        let edge = pixmap.pixel(5, 15).expect("in bounds");
        assert!(edge.red() < 100, "border stroke darkens the edge");
        let middle = pixmap.pixel(15, 15).expect("in bounds");
        assert!(middle.red() > 200, "fill stays background inside");
    }
}
