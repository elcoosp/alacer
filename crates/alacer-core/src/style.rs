//! Layout styles: the typed, M0-sized subset the layout engine understands.
//!
//! No runtime CSS engine (architecture §15): these are typed Rust properties
//! with reason-flag recalc semantics. `alacer-layout` converts them to Taffy.

/// Layout display of a node.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Display {
    /// Participates in flex layout.
    #[default]
    Flex,
    /// Skipped by layout entirely.
    None,
}

/// The inline base direction of a subtree (M240, ADR-0194).
///
/// It mirrors the inline axis: a row lays its children out from the start
/// edge (left in [`Direction::Ltr`], right in [`Direction::Rtl`]), and the
/// logical side names below (`*_start` / `*_end`) resolve against it. The
/// value is a layout input only; text shaping resolves its own bidi runs
/// (ADR-0189).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Direction {
    /// Left-to-right: start is the left edge, end the right edge.
    #[default]
    Ltr,
    /// Right-to-left: start is the right edge, end the left edge.
    Rtl,
}

impl Direction {
    /// Whether this is [`Direction::Rtl`].
    #[must_use]
    pub const fn is_rtl(self) -> bool {
        matches!(self, Self::Rtl)
    }
}

/// Four physical edges, in the order a box model reads them.
///
/// The resolution of a logical declaration ([`Style::padding_edges`] and
/// its margin/border siblings): start/end have already been mapped onto the
/// physical sides the subtree's [`Direction`] selects.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Edges {
    /// The top edge.
    pub top: f32,
    /// The right edge.
    pub right: f32,
    /// The bottom edge.
    pub bottom: f32,
    /// The left edge.
    pub left: f32,
}

impl Edges {
    /// The same value on all four edges.
    #[must_use]
    pub const fn uniform(value: f32) -> Self {
        Self {
            top: value,
            right: value,
            bottom: value,
            left: value,
        }
    }
}

/// Resolves a physical base plus logical start/end declarations against
/// `direction` (M240, ADR-0194).
///
/// The physical base fills all four edges; a declared logical side then
/// overrides exactly its resolved physical edge. In LTR start is left and
/// end is right; in RTL start is right and end is left. An undeclared
/// logical side leaves the physical value in place.
fn resolve_edges(base: f32, start: Option<f32>, end: Option<f32>, direction: Direction) -> Edges {
    let mut edges = Edges::uniform(base);
    let (start_edge, end_edge) = match direction {
        Direction::Ltr => (&mut edges.left, &mut edges.right),
        Direction::Rtl => (&mut edges.right, &mut edges.left),
    };
    if let Some(value) = start {
        *start_edge = value;
    }
    if let Some(value) = end {
        *end_edge = value;
    }
    edges
}

/// Main-axis direction of a flex container.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum FlexDirection {
    /// Children run left-to-right.
    #[default]
    Row,
    /// Children run top-to-bottom.
    Column,
}

/// Alignment along the container's main axis.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum MainAxisAlignment {
    /// Pack to the start edge.
    #[default]
    Start,
    /// Center on the main axis.
    Center,
    /// Pack to the end edge.
    End,
}

/// Alignment along the container's cross axis.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum CrossAxisAlignment {
    /// Pack to the start edge.
    Start,
    /// Center on the cross axis.
    Center,
    /// Pack to the end edge.
    End,
    /// Stretch to fill the cross axis.
    #[default]
    Stretch,
}

/// Typed layout styles for one node.
///
/// Paint properties (colors, borders) live on widgets, not here: styles are
/// layout-only, per §7.2 pass 5.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Style {
    /// Display mode; [`Display::None`] removes the node from layout and paint.
    pub display: Display,
    /// The inline base direction this subtree declares, or `None` to inherit
    /// the nearest declared ancestor (the root starts [`Direction::Ltr`]) —
    /// M240, ADR-0194.
    pub direction: Option<Direction>,
    /// Main-axis direction for children.
    pub flex_direction: FlexDirection,
    /// How much this node grows into free space along the parent main axis.
    pub grow: f32,
    /// How much this node shrinks when the parent overflows.
    pub shrink: f32,
    /// Fixed size, when set; `None` axes resolve from content.
    pub size: Size2,
    /// Lower bounds per axis.
    pub min_size: Size2,
    /// Upper bounds per axis.
    pub max_size: Size2,
    /// Uniform padding inset, applied to all four edges.
    ///
    /// This is the physical base (M240, ADR-0194): it lands on every edge
    /// regardless of direction. [`Self::padding_start`] and
    /// [`Self::padding_end`] override its resolved logical sides.
    pub padding: f32,
    /// Logical start padding (`None` keeps the physical base) — the left
    /// edge in LTR, the right in RTL.
    pub padding_start: Option<f32>,
    /// Logical end padding (`None` keeps the physical base) — the right
    /// edge in LTR, the left in RTL.
    pub padding_end: Option<f32>,
    /// Uniform physical margin, the same base rule as [`Self::padding`].
    pub margin: f32,
    /// Logical start margin (`None` keeps the physical base).
    pub margin_start: Option<f32>,
    /// Logical end margin (`None` keeps the physical base).
    pub margin_end: Option<f32>,
    /// Uniform physical border width, the same base rule as [`Self::padding`].
    pub border: f32,
    /// Logical start border (`None` keeps the physical base).
    pub border_start: Option<f32>,
    /// Logical end border (`None` keeps the physical base).
    pub border_end: Option<f32>,
    /// Gap between children along the main axis.
    pub gap: f32,
    /// Main-axis alignment of children.
    pub justify: MainAxisAlignment,
    /// Cross-axis alignment of children.
    pub align: CrossAxisAlignment,
    /// Paint children clipped to this node's bounds (scroll viewports).
    pub clip_overflow: bool,
}

/// A per-axis pair of optional f32 values.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Size2 {
    /// Constraint on the x axis.
    pub width: Option<f32>,
    /// Constraint on the y axis.
    pub height: Option<f32>,
}

impl Size2 {
    /// Both axes unset.
    #[must_use]
    pub const fn auto() -> Self {
        Self {
            width: None,
            height: None,
        }
    }

    /// Both axes set to the same value.
    #[must_use]
    pub const fn uniform(v: f32) -> Self {
        Self {
            width: Some(v),
            height: Some(v),
        }
    }
}

impl Style {
    /// Styles with `flex_direction: Column` — the app-shell default.
    #[must_use]
    pub fn column() -> Self {
        Self {
            flex_direction: FlexDirection::Column,
            ..Self::default()
        }
    }

    /// Styles with `flex_direction: Row`.
    #[must_use]
    pub fn row() -> Self {
        Self {
            flex_direction: FlexDirection::Row,
            ..Self::default()
        }
    }

    /// The physical padding edges this style resolves to under `direction`
    /// (M240, ADR-0194): the uniform physical base, with the declared
    /// logical start/end overriding their resolved sides.
    #[must_use]
    pub fn padding_edges(&self, direction: Direction) -> Edges {
        resolve_edges(
            self.padding,
            self.padding_start,
            self.padding_end,
            direction,
        )
    }

    /// The physical margin edges under `direction`, resolved exactly as
    /// [`Self::padding_edges`] resolves padding.
    #[must_use]
    pub fn margin_edges(&self, direction: Direction) -> Edges {
        resolve_edges(self.margin, self.margin_start, self.margin_end, direction)
    }

    /// The physical border edges under `direction`, resolved exactly as
    /// [`Self::padding_edges`] resolves padding.
    #[must_use]
    pub fn border_edges(&self, direction: Direction) -> Edges {
        resolve_edges(self.border, self.border_start, self.border_end, direction)
    }
}

/// A leaf widget's intrinsic measure request, consumed by the layout engine.
#[derive(Debug, Clone, PartialEq)]
pub enum MeasureSpec {
    /// A fixed intrinsic size (spacer, image placeholder).
    Fixed(crate::geom::Size),
    /// Text whose size depends on font resolution and available width.
    Text(TextSpec),
}

impl MeasureSpec {
    /// The spec with every non-finite geometry number refused (M169,
    /// ADR-0173): a fixed size sanitizes through
    /// [`crate::geom::sanitize_size`] (finite, non-negative), and a text
    /// spec's font size clamps to a finite non-negative extent (`0` names
    /// no size, the measurer's own floor). The text itself is untouched.
    #[must_use]
    pub fn sanitized(self) -> Self {
        match self {
            Self::Fixed(size) => Self::Fixed(crate::geom::sanitize_size(size)),
            Self::Text(mut spec) => {
                spec.font_size = crate::geom::sanitize_extent(spec.font_size);
                Self::Text(spec)
            }
        }
    }
}

/// The parameters a text measurement needs.
#[derive(Debug, Clone, PartialEq)]
pub struct TextSpec {
    /// The text to measure.
    pub text: String,
    /// Interned font tag (see `alacer-text`).
    pub font_id: u64,
    /// Font size in pixels.
    pub font_size: f32,
}

/// The text-measurement seam: implemented by `alacer-text` (parley), consumed
/// by `alacer-layout`'s measure functions. Keeping the trait here means the
/// layout layer never depends on the text layer.
pub trait MeasureFn: Send + Sync + 'static {
    /// Intrinsic size of `spec` when wrapped at `max_width` (`None` = unbounded).
    fn measure(&self, spec: &TextSpec, max_width: Option<f32>) -> crate::geom::Size;
}

#[cfg(test)]
mod tests {
    use super::{CrossAxisAlignment, FlexDirection, Style};

    #[test]
    fn column_builder_sets_direction_only() {
        let s = Style::column();
        assert_eq!(s.flex_direction, FlexDirection::Column);
        assert_eq!(s.grow, 0.0);
        assert_eq!(s.padding, 0.0);
        assert!(!s.clip_overflow);
    }

    #[test]
    fn containers_stretch_children_by_default() {
        // Flexbox/taffy semantics: an unset cross size fills the container.
        // Shrink-wrapping everything made list items and panels collapse to
        // their intrinsic measure width — the broken-corpus layout bug.
        assert_eq!(Style::default().align, CrossAxisAlignment::Stretch);
        assert_eq!(Style::column().align, CrossAxisAlignment::Stretch);
        assert_eq!(Style::row().align, CrossAxisAlignment::Stretch);
    }

    #[test]
    fn row_builder_sets_direction_only() {
        assert_eq!(Style::row().flex_direction, FlexDirection::Row);
    }

    /// M240 (ADR-0194): logical start/end resolve onto the physical sides
    /// the direction selects; the physical base stays everywhere else.
    #[test]
    fn logical_edges_mirror_with_direction() {
        use super::Direction;

        let style = Style {
            padding: 4.0,
            padding_start: Some(10.0),
            padding_end: Some(20.0),
            margin: 1.0,
            margin_start: Some(2.0),
            margin_end: Some(3.0),
            border: 5.0,
            border_start: Some(6.0),
            border_end: Some(7.0),
            ..Style::default()
        };

        let ltr = style.padding_edges(Direction::Ltr);
        assert_eq!((ltr.left, ltr.right), (10.0, 20.0));
        assert_eq!((ltr.top, ltr.bottom), (4.0, 4.0), "physical base holds");

        let rtl = style.padding_edges(Direction::Rtl);
        assert_eq!((rtl.left, rtl.right), (20.0, 10.0), "start is the right");
        assert_eq!((rtl.top, rtl.bottom), (4.0, 4.0));

        let margin = style.margin_edges(Direction::Rtl);
        assert_eq!((margin.left, margin.right), (3.0, 2.0));
        assert_eq!((margin.top, margin.bottom), (1.0, 1.0));

        let border = style.border_edges(Direction::Rtl);
        assert_eq!((border.left, border.right), (7.0, 6.0));
        assert_eq!((border.top, border.bottom), (5.0, 5.0));
    }

    /// An undeclared logical side leaves the physical base on both edges.
    #[test]
    fn undeclared_logical_edges_keep_the_physical_base() {
        use super::Direction;

        let style = Style {
            padding: 8.0,
            ..Style::default()
        };
        for direction in [Direction::Ltr, Direction::Rtl] {
            assert_eq!(style.padding_edges(direction), super::Edges::uniform(8.0));
        }
    }
}
