//! Shared geometry types, euclid-backed, in logical pixels.
//!
//! Layout computes in `f32` end to end; there is exactly one rounding point at
//! compose, per axis, in device pixels (architecture §8.3). All types are tagged
//! with the [`Px`] unit so that logical and physical values cannot mix silently.

/// The pixel unit tag. M0 assumes a 1:1 logical-to-physical scale; the tag keeps
/// the door open for a `ScaleFactor` conversion without changing call sites.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Hash)]
pub struct Px;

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

#[cfg(test)]
mod tests {
    use super::snap_region_to_pixels;
    use super::{
        Point, Rect, Size, Vector, rect_is_finite, sanitize_rect, sanitize_size, sanitize_vector,
        size_is_finite,
    };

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
