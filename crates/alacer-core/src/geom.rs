//! Shared geometry types, euclid-backed, in logical pixels.
//!
//! Layout computes in `f32` end to end; there is exactly one rounding point at
//! compose, per axis, in device pixels (architecture §8.3). All types are tagged
//! with the [`Px`] unit so that logical and physical values cannot mix silently.
//!
//! Since M205 the logical/physical split has a currency: [`ScaleFactor`] is the
//! window's DPI ratio, and the app's coordinates ([`Point`], [`Size`],
//! [`Rect`], [`Vector`]) stay **logical** everywhere inside the pipeline
//! (layout, hit-testing, a11y bounds). Only the platform boundary converts, and
//! it converts through `ScaleFactor`'s methods (ADR-0225).

/// The pixel unit tag. The app's geometry is logical pixels; a window's
/// physical pixels are `logical × ScaleFactor`. The tag keeps the two spaces
/// from mixing silently.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Hash)]
pub struct Px;

/// The logical-to-physical pixel ratio: a window's DPI factor, where `1.0` is
/// 96 DPI and `2.0` is a `HiDPI` (Retina) window.
///
/// The app's coordinates are logical ([`Px`]); the window's framebuffer is
/// physical. The platform boundary is the one conversion point (ADR-0225):
/// physical input divides by the factor on the way in, and the logical scene
/// multiplies by it on the way out. Layout, hit-testing, and a11y bounds never
/// see the factor at all.
///
/// The constructor is total: a non-finite or non-positive factor is not a
/// scale, and answers [`ScaleFactor::ONE`] (the honest default, never a NaN
/// that would poison every coordinate it touched).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ScaleFactor(f64);

impl Default for ScaleFactor {
    fn default() -> Self {
        Self::ONE
    }
}

impl ScaleFactor {
    /// The identity: one logical pixel is one physical pixel.
    pub const ONE: Self = Self(1.0);

    /// A scale from the windowing system's `f64` factor (winit's
    /// `scale_factor`). Non-finite or non-positive answers [`Self::ONE`].
    #[must_use]
    pub fn new(factor: f64) -> Self {
        if factor.is_finite() && factor > 0.0 {
            Self(factor)
        } else {
            Self::ONE
        }
    }

    /// A scale from an `f32` factor (the pipeline's currency).
    #[must_use]
    pub fn from_f32(factor: f32) -> Self {
        Self::new(f64::from(factor))
    }

    /// The raw factor.
    #[must_use]
    pub const fn get(self) -> f64 {
        self.0
    }

    /// Whether this is the identity (`1.0`): the byte-identical baseline.
    ///
    /// The compare is the bit pattern, not a margin: the identity is the
    /// exact constant (the `Compose::is_identity` rule), so a factor that
    /// merely rounds to one never takes the byte-identical path.
    #[must_use]
    pub fn is_one(self) -> bool {
        self.0.to_bits() == 1.0_f64.to_bits()
    }

    /// One logical length in physical pixels.
    #[must_use]
    pub fn to_physical(self, logical: f32) -> f32 {
        crate::num::f64_to_f32(f64::from(logical) * self.0)
    }

    /// One physical length in logical pixels.
    #[must_use]
    pub fn to_logical(self, physical: f32) -> f32 {
        crate::num::f64_to_f32(f64::from(physical) / self.0)
    }

    /// A physical pixel extent (the present target's) in logical pixels.
    #[must_use]
    pub fn size_to_logical(self, size: Size) -> Size {
        Size::new(self.to_logical(size.width), self.to_logical(size.height))
    }

    /// A logical extent in physical pixels.
    #[must_use]
    pub fn size_to_physical(self, size: Size) -> Size {
        Size::new(self.to_physical(size.width), self.to_physical(size.height))
    }

    /// A physical point (the pointer's) in logical coordinates.
    #[must_use]
    pub fn point_to_logical(self, point: Point) -> Point {
        Point::new(self.to_logical(point.x), self.to_logical(point.y))
    }

    /// A logical point in physical coordinates.
    #[must_use]
    pub fn point_to_physical(self, point: Point) -> Point {
        Point::new(self.to_physical(point.x), self.to_physical(point.y))
    }

    /// A logical rect (an a11y bound, a damage region) in physical pixels.
    #[must_use]
    pub fn rect_to_physical(self, rect: Rect) -> Rect {
        Rect::new(
            self.point_to_physical(rect.origin),
            self.size_to_physical(rect.size),
        )
    }

    /// A physical rect in logical coordinates.
    #[must_use]
    pub fn rect_to_logical(self, rect: Rect) -> Rect {
        Rect::new(
            self.point_to_logical(rect.origin),
            self.size_to_logical(rect.size),
        )
    }

    /// A logical displacement in physical pixels.
    #[must_use]
    pub fn vector_to_physical(self, vector: Vector) -> Vector {
        Vector::new(self.to_physical(vector.x), self.to_physical(vector.y))
    }

    /// A physical displacement (a scroll delta) in logical pixels.
    #[must_use]
    pub fn vector_to_logical(self, vector: Vector) -> Vector {
        Vector::new(self.to_logical(vector.x), self.to_logical(vector.y))
    }

    /// A logical extent rounded to the physical pixel grid (the present
    /// target's integer size).
    #[must_use]
    pub fn physical_px(self, logical: f32) -> u32 {
        crate::num::f32_to_u32(self.to_physical(logical))
    }

    /// Whether the factor has a fractional part (M206, ADR-0256).
    ///
    /// A fractional factor maps whole logical edges onto non-integer physical
    /// ones, so the scene needs the snapping rule; an integer factor
    /// (including `1.0`) multiplies exactly and keeps the pre-M206 geometry,
    /// which is also the byte-identical baseline at `1.0`.
    #[must_use]
    pub fn is_fractional(self) -> bool {
        self.0.fract() != 0.0
    }

    /// A logical point snapped onto the physical pixel grid (M206,
    /// ADR-0256): the glyph-origin rule. Each component scales and rounds to
    /// the nearest whole pixel, so a glyph origin lands on the grid its
    /// coverage is rasterized against instead of sitting on a half pixel at a
    /// fractional DPI.
    #[must_use]
    pub fn point_to_physical_snapped(self, point: Point) -> Point {
        Point::new(
            self.to_physical(point.x).round(),
            self.to_physical(point.y).round(),
        )
    }

    /// A logical rect mapped to physical pixels and snapped to the pixel grid
    /// (M206, ADR-0256): each edge rounds independently and the extent is
    /// derived from the rounded edges.
    ///
    /// The rule is the adjacency invariant: two rects sharing a logical edge
    /// scale that edge through the same arithmetic, so both round it to the
    /// same physical coordinate and the shared boundary has no gap and no
    /// overlap. Rounding the origin and the extent separately would not have
    /// that property — each rounded on its own, an adjacent pair can leave a
    /// one-pixel seam or double-cover a column.
    #[must_use]
    pub fn rect_to_physical_snapped(self, rect: Rect) -> Rect {
        let left = self.to_physical(rect.min_x()).round();
        let top = self.to_physical(rect.min_y()).round();
        let right = self.to_physical(rect.max_x()).round();
        let bottom = self.to_physical(rect.max_y()).round();
        Rect::new(
            Point::new(left, top),
            Size::new((right - left).max(0.0), (bottom - top).max(0.0)),
        )
    }
}

/// A 2D point in pixels.
pub type Point = euclid::Point2D<f32, Px>;

/// A 2D size in pixels.
pub type Size = euclid::Size2D<f32, Px>;

/// A 2D displacement vector in pixels.
pub type Vector = euclid::Vector2D<f32, Px>;

/// An axis-aligned rectangle in pixels.
pub type Rect = euclid::Rect<f32, Px>;

/// Whether every component of `size` is finite (neither NaN nor an
/// infinity) — the geometry doors' first question (M169, ADR-0173).
#[must_use]
pub fn size_is_finite(size: Size) -> bool {
    size.width.is_finite() && size.height.is_finite()
}

/// Whether every component of `rect` (origin and size) is finite.
#[must_use]
pub fn rect_is_finite(rect: Rect) -> bool {
    rect.origin.x.is_finite()
        && rect.origin.y.is_finite()
        && rect.size.width.is_finite()
        && rect.size.height.is_finite()
}

/// Sanitizes one coordinate: NaN becomes `0`, an infinity saturates to the
/// finite extreme, and every finite value (including `-0.0`) is returned
/// exactly as given.
///
/// The deterministic answer where the API returns a value and no error
/// channel exists (M169, ADR-0173): a coordinate that names no number
/// names the origin, never a NaN that would poison every comparison it
/// touches.
#[must_use]
pub fn sanitize_coord(v: f32) -> f32 {
    if v.is_nan() {
        0.0
    } else {
        v.clamp(-f32::MAX, f32::MAX)
    }
}

/// Sanitizes one extent (a width, height, radius, or offset magnitude):
/// NaN becomes `0`, a negative value clamps to `0`, `+inf` saturates to
/// `f32::MAX`, and every finite non-negative value is returned exactly as
/// given.
#[must_use]
pub fn sanitize_extent(v: f32) -> f32 {
    if v.is_nan() {
        0.0
    } else {
        v.clamp(0.0, f32::MAX)
    }
}

/// Sanitizes a size: both extents through [`sanitize_extent`], so the
/// result always has finite, non-negative components.
#[must_use]
pub fn sanitize_size(size: Size) -> Size {
    Size::new(sanitize_extent(size.width), sanitize_extent(size.height))
}

/// Sanitizes a point: both coordinates through [`sanitize_coord`], so the
/// result is always finite (a signed coordinate survives).
#[must_use]
pub fn sanitize_point(point: Point) -> Point {
    Point::new(sanitize_coord(point.x), sanitize_coord(point.y))
}

/// Sanitizes a displacement: both coordinates through [`sanitize_coord`]
/// (a scroll offset is signed; only the non-finite is refused).
#[must_use]
pub fn sanitize_vector(vector: Vector) -> Vector {
    Vector::new(sanitize_coord(vector.x), sanitize_coord(vector.y))
}

/// Sanitizes a rect: the origin through [`sanitize_point`], the size
/// through [`sanitize_size`] — the result always names a finite,
/// non-negative area.
#[must_use]
pub fn sanitize_rect(rect: Rect) -> Rect {
    Rect::new(sanitize_point(rect.origin), sanitize_size(rect.size))
}

/// The region's whole-pixel form: integer bounds expanded outward (the
/// floor of the left/top edge, the ceil of the right/bottom), clamped to
/// the frame.
///
/// The partial-paint contract's one line: the clear, the scissor, and the
/// primitive-intersection test must draw the same line. Both backends
/// snap through this function — the software path's tiny-skia non-AA mask
/// fill and rect fill disagree at sub-pixel edges (the Q8 equivalence
/// fuzz caught boundary pixels repainting over stale blends), and the
/// wgpu path's `scissor_rect` must cut at the same pixels the software
/// scissor mask does. Outward is the conservative direction: a pixel the
/// damage nominally touches (its area intersects the rect) is repainted,
/// never skipped.
///
/// A region that names no finite area answers `None` (M169, ADR-0173):
/// there are no pixels to snap, and `None` is the same honest absence an
/// empty region answers.
#[must_use]
pub fn snap_region_to_pixels(region: &Rect, width: u32, height: u32) -> Option<Rect> {
    if !rect_is_finite(*region) {
        return None;
    }
    let max_x = f32::from(u16::try_from(width).unwrap_or(u16::MAX));
    let max_y = f32::from(u16::try_from(height).unwrap_or(u16::MAX));
    let left = region.origin.x.floor().max(0.0);
    let top = region.origin.y.floor().max(0.0);
    let right = region.max_x().ceil().min(max_x);
    let bottom = region.max_y().ceil().min(max_y);
    if right <= left || bottom <= top {
        return None;
    }
    Some(Rect::new(
        Point::new(left, top),
        Size::new(right - left, bottom - top),
    ))
}

/// Expands a region outward to whole pixels (M206, ADR-0256): the floor of the
/// left/top edge and the ceil of the right/bottom.
///
/// This is the damage rule. A region names pixels a change may have touched,
/// so it must cover every one of them and may cover more — outward is the
/// conservative direction, never less. A non-finite region is returned
/// unchanged: the damage builder's poison path owns it (M169, ADR-0173).
#[must_use]
pub fn expand_region_to_pixels(region: Rect) -> Rect {
    if !rect_is_finite(region) {
        return region;
    }
    let left = region.min_x().floor();
    let top = region.min_y().floor();
    let right = region.max_x().ceil();
    let bottom = region.max_y().ceil();
    Rect::new(
        Point::new(left, top),
        Size::new((right - left).max(0.0), (bottom - top).max(0.0)),
    )
}

#[cfg(test)]
mod tests {
    use super::snap_region_to_pixels;
    use super::{
        Point, Rect, ScaleFactor, Size, Vector, rect_is_finite, sanitize_rect, sanitize_size,
        sanitize_vector, size_is_finite,
    };

    /// M205 (ADR-0225): the conversion table is exact at 1.0, the linear
    /// map at fractional scales, and round-trips through logical space.
    #[test]
    fn scale_converts_the_geometry_table_both_ways() {
        let logical = Rect::new(Point::new(10.0, 20.0), Size::new(30.0, 40.0));
        for (factor, origin, size) in [
            (1.0, Point::new(10.0, 20.0), Size::new(30.0, 40.0)),
            (1.25, Point::new(12.5, 25.0), Size::new(37.5, 50.0)),
            (2.0, Point::new(20.0, 40.0), Size::new(60.0, 80.0)),
        ] {
            let scale = ScaleFactor::new(factor);
            let physical = scale.rect_to_physical(logical);
            assert_eq!(physical.origin, origin, "origin at {factor}");
            assert_eq!(physical.size, size, "size at {factor}");
            assert_eq!(
                scale.rect_to_logical(physical),
                logical,
                "physical maps back to the same logical rect at {factor}"
            );
        }
        assert_eq!(
            ScaleFactor::new(2.0).physical_px(320.0),
            640,
            "the present target is the logical extent on the physical grid"
        );
    }

    /// M205 (ADR-0225): a factor that is not a scale is the identity,
    /// never a NaN.
    #[test]
    fn a_malformed_scale_is_the_identity() {
        for factor in [f64::NAN, f64::INFINITY, 0.0, -2.0] {
            assert_eq!(ScaleFactor::new(factor), ScaleFactor::ONE);
        }
        assert!(ScaleFactor::ONE.is_one());
    }

    #[test]
    fn rect_helpers_round_trip() {
        let rect = Rect::new(Point::new(1.0, 2.0), Size::new(10.0, 20.0));
        assert_eq!(rect.origin, Point::new(1.0, 2.0));
        assert_eq!(rect.size, Size::new(10.0, 20.0));
        assert_eq!(rect.max_x(), 11.0);
        assert_eq!(rect.max_y(), 22.0);
        assert!(rect.contains(Point::new(5.0, 5.0)));
        assert!(!rect.contains(Point::new(12.0, 5.0)));
    }

    #[test]
    fn snap_expands_outward_and_clamps_to_the_frame() {
        let region = Rect::new(Point::new(10.5, 10.5), Size::new(5.3, 4.3));
        let snapped = snap_region_to_pixels(&region, 160, 120).expect("region in frame");
        assert_eq!(snapped.origin, Point::new(10.0, 10.0), "left/top floor");
        assert_eq!(snapped.max_x(), 16.0, "right ceil — outward");
        assert_eq!(snapped.max_y(), 15.0, "bottom ceil — outward");
        // A region bleeding past the frame clamps to the pixel bounds.
        let bleeding = Rect::new(Point::new(-3.2, -1.8), Size::new(200.0, 200.0));
        let snapped = snap_region_to_pixels(&bleeding, 160, 120).expect("region intersects frame");
        assert_eq!(snapped.origin, Point::new(0.0, 0.0));
        assert_eq!((snapped.max_x(), snapped.max_y()), (160.0, 120.0));
        // A region wholly outside the frame snaps to nothing.
        let outside = Rect::new(Point::new(200.0, 200.0), Size::new(10.0, 10.0));
        assert!(snap_region_to_pixels(&outside, 160, 120).is_none());
    }

    /// M169 (ADR-0173): a region naming no finite area names no pixels.
    #[test]
    fn snap_refuses_a_non_finite_region() {
        for region in [
            Rect::new(Point::new(f32::NAN, 0.0), Size::new(10.0, 10.0)),
            Rect::new(Point::new(0.0, f32::INFINITY), Size::new(10.0, 10.0)),
            Rect::new(Point::new(0.0, 0.0), Size::new(f32::NAN, 10.0)),
            Rect::new(Point::new(0.0, 0.0), Size::new(10.0, f32::INFINITY)),
        ] {
            assert!(
                snap_region_to_pixels(&region, 160, 120).is_none(),
                "{region:?} must snap to nothing"
            );
        }
    }

    /// M169 (ADR-0173): the sanitizers are total, deterministic, and leave
    /// every finite non-negative value exactly as it was.
    #[test]
    fn sanitizers_are_total_and_leave_finite_geometry_alone() {
        let finite = Rect::new(Point::new(-3.5, 4.25), Size::new(10.0, 0.0));
        assert!(rect_is_finite(finite));
        assert_eq!(
            sanitize_rect(finite),
            finite,
            "finite geometry is untouched"
        );

        let negative_zero = Size::new(-0.0, -0.0);
        assert_eq!(sanitize_size(negative_zero), Size::new(0.0, 0.0));

        let garbage = Rect::new(
            Point::new(f32::NAN, f32::NEG_INFINITY),
            Size::new(f32::INFINITY, -4.0),
        );
        assert!(!rect_is_finite(garbage));
        let clean = sanitize_rect(garbage);
        assert!(
            rect_is_finite(clean),
            "sanitized geometry is finite: {clean:?}"
        );
        assert_eq!(clean.origin, Point::new(0.0, -f32::MAX));
        assert_eq!(clean.size, Size::new(f32::MAX, 0.0));

        assert!(!size_is_finite(Size::new(1.0, f32::NAN)));
        assert_eq!(
            sanitize_vector(Vector::new(f32::NAN, -12.0)),
            Vector::new(0.0, -12.0),
            "a signed finite offset survives"
        );
    }
}
