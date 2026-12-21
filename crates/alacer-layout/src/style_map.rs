//! Typed style conversion: Alacer's core `Style` → Taffy's `Style`.
//!
//! One conversion, one direction, no leakage of Taffy types above this crate.

use alacer_core::style::{
    CrossAxisAlignment, Direction, Display, FlexDirection, MainAxisAlignment, Style,
};
use taffy::style_helpers::length;
use taffy::{
    AlignContent, AlignItems, AvailableSpace, Dimension, Display as TaffyDisplay,
    FlexDirection as TaffyFlexDirection, JustifyContent, LengthPercentageAuto, Rect,
    Style as TaffyStyle,
};

/// Converts an Alacer style to its Taffy equivalent under `direction`.
///
/// `direction` is the subtree's effective inline direction (M240,
/// ADR-0194): it rides Taffy's own `Direction` so row order, start/end
/// alignment and inline overflow mirror, and it resolves the logical
/// padding/margin/border sides onto their physical edges. Physical
/// declarations stay physical.
///
/// Every numeric field passes a geometry guard first (M169, ADR-0173):
/// NaN names no length, so it becomes the honest default (`auto` for
/// sizes, `0` for padding/gap/factors); a negative length clamps to `0`
/// (Taffy's box model has no negative padding or gap); an infinity
/// saturates. A finite, non-negative style maps exactly as before.
#[must_use]
pub fn to_taffy(style: &Style, direction: Direction) -> TaffyStyle {
    let extent = alacer_core::geom::sanitize_extent;
    let padding = style.padding_edges(direction);
    let margin = style.margin_edges(direction);
    let border = style.border_edges(direction);
    TaffyStyle {
        direction: match direction {
            Direction::Ltr => taffy::Direction::Ltr,
            Direction::Rtl => taffy::Direction::Rtl,
        },
        display: match style.display {
            Display::Flex => TaffyDisplay::Flex,
            Display::None => TaffyDisplay::None,
        },
        flex_direction: match style.flex_direction {
            FlexDirection::Row => TaffyFlexDirection::Row,
            FlexDirection::Column => TaffyFlexDirection::Column,
        },
        flex_grow: extent(style.grow),
        flex_shrink: extent(style.shrink),
        size: map_size(style.size),
        min_size: map_min_max(style.min_size),
        max_size: map_min_max(style.max_size),
        padding: Rect {
            left: length(extent(padding.left)),
            right: length(extent(padding.right)),
            top: length(extent(padding.top)),
            bottom: length(extent(padding.bottom)),
        },
        margin: Rect {
            left: LengthPercentageAuto::length(extent(margin.left)),
            right: LengthPercentageAuto::length(extent(margin.right)),
            top: LengthPercentageAuto::length(extent(margin.top)),
            bottom: LengthPercentageAuto::length(extent(margin.bottom)),
        },
        border: Rect {
            left: length(extent(border.left)),
            right: length(extent(border.right)),
            top: length(extent(border.top)),
            bottom: length(extent(border.bottom)),
        },
        gap: taffy::Size {
            width: length(extent(style.gap)),
            height: length(0.0),
        },
        justify_content: match style.justify {
            MainAxisAlignment::Start => JustifyContent::FLEX_START,
            MainAxisAlignment::Center => JustifyContent::CENTER,
            MainAxisAlignment::End => JustifyContent::FLEX_END,
        },
        align_items: match style.align {
            CrossAxisAlignment::Start => AlignItems::FLEX_START,
            CrossAxisAlignment::Center => AlignItems::CENTER,
            CrossAxisAlignment::End => AlignItems::FLEX_END,
            CrossAxisAlignment::Stretch => AlignItems::STRETCH,
        },
        align_content: AlignContent::FLEX_START,
        ..TaffyStyle::default()
    }
}

fn map_size(s: alacer_core::style::Size2) -> taffy::Size<Dimension> {
    taffy::Size {
        width: map_dimension(s.width),
        height: map_dimension(s.height),
    }
}

/// One fixed size as a Taffy dimension (M169, ADR-0173): a number that
/// names no finite, non-negative size is no declared size — `auto`, the axis
/// resolving from content, never a NaN or collapsing zero.
fn map_dimension(value: Option<f32>) -> Dimension {
    match value {
        Some(v) if v.is_finite() && v >= 0.0 => Dimension::length(v),
        _ => Dimension::auto(),
    }
}

fn map_min_max(s: alacer_core::style::Size2) -> taffy::Size<LengthPercentageAuto> {
    taffy::Size {
        width: map_bound(s.width),
        height: map_bound(s.height),
    }
}

/// One min/max bound as a Taffy length-percentage-auto (M169, ADR-0173):
/// non-finite names no bound (`auto`), and a negative bound clamps to `0`
/// (the tightest honest wall) rather than riding into Taffy's arithmetic.
fn map_bound(value: Option<f32>) -> LengthPercentageAuto {
    match value {
        Some(v) if v.is_finite() && v >= 0.0 => LengthPercentageAuto::length(v),
        Some(v) if v.is_finite() => LengthPercentageAuto::length(0.0),
        _ => LengthPercentageAuto::auto(),
    }
}

/// The available width as an `Option<f32>`, the measure seam's vocabulary.
#[must_use]
pub fn definite_width(space: AvailableSpace) -> Option<f32> {
    match space {
        AvailableSpace::Definite(w) => Some(w),
        AvailableSpace::MaxContent | AvailableSpace::MinContent => None,
    }
}

#[cfg(test)]
mod tests {
    use super::to_taffy;
    use alacer_core::style::{CrossAxisAlignment, Direction, Display, FlexDirection, Style};

    #[test]
    fn column_styles_map_to_taffy() {
        let alacer = Style {
            flex_direction: FlexDirection::Column,
            grow: 1.0,
            padding: 8.0,
            gap: 4.0,
            align: CrossAxisAlignment::Center,
            ..Style::default()
        };
        let t = to_taffy(&alacer, Direction::Ltr);
        assert_eq!(t.flex_direction, taffy::FlexDirection::Column);
        assert_eq!(t.flex_grow, 1.0);
        assert_eq!(t.padding.left, taffy::LengthPercentage::length(8.0));
        assert_eq!(t.gap.width, taffy::LengthPercentage::length(4.0));
        assert_eq!(t.align_items, taffy::AlignItems::CENTER);
    }

    #[test]
    fn display_none_maps() {
        let t = to_taffy(
            &Style {
                display: Display::None,
                ..Style::default()
            },
            Direction::Ltr,
        );
        assert_eq!(t.display, taffy::Display::None);
    }

    #[test]
    fn fixed_sizes_map_to_lengths() {
        let s = Style {
            size: alacer_core::style::Size2::uniform(40.0),
            ..Style::default()
        };
        let t = to_taffy(&s, Direction::Ltr);
        assert_eq!(t.size.width, taffy::Dimension::length(40.0));
        assert_eq!(t.size.height, taffy::Dimension::length(40.0));
    }

    /// M169 (ADR-0173): a style naming no finite number maps to the honest
    /// defaults, never into Taffy's arithmetic.
    #[test]
    fn non_finite_styles_map_to_defaults() {
        let s = Style {
            grow: f32::NAN,
            shrink: f32::INFINITY,
            size: alacer_core::style::Size2 {
                width: Some(f32::NAN),
                height: Some(-5.0),
            },
            min_size: alacer_core::style::Size2 {
                width: Some(f32::INFINITY),
                height: Some(-5.0),
            },
            padding: f32::NAN,
            gap: f32::NEG_INFINITY,
            ..Style::default()
        };
        let t = to_taffy(&s, Direction::Ltr);
        assert_eq!(t.flex_grow, 0.0, "NaN grow is no growth");
        assert!(t.flex_shrink.is_finite(), "an infinity saturates");
        assert_eq!(t.size.width, taffy::Dimension::auto(), "NaN size is auto");
        assert_eq!(
            t.size.height,
            taffy::Dimension::auto(),
            "negative size is auto"
        );
        assert_eq!(t.min_size.width, taffy::LengthPercentageAuto::auto());
        assert_eq!(
            t.min_size.height,
            taffy::LengthPercentageAuto::length(0.0),
            "a negative bound clamps to zero"
        );
        assert_eq!(t.padding.left, taffy::LengthPercentage::length(0.0));
        assert_eq!(t.gap.width, taffy::LengthPercentage::length(0.0));
    }

    /// M240 (ADR-0194): the direction rides Taffy's own, and start/end
    /// resolve onto the physical sides it selects.
    #[test]
    fn rtl_maps_direction_and_mirrors_logical_edges() {
        let s = Style {
            padding: 2.0,
            padding_start: Some(10.0),
            padding_end: Some(20.0),
            margin_start: Some(1.0),
            border_end: Some(3.0),
            ..Style::default()
        };
        let t = to_taffy(&s, Direction::Rtl);
        assert_eq!(t.direction, taffy::Direction::Rtl);
        assert_eq!(t.padding.right, taffy::LengthPercentage::length(10.0));
        assert_eq!(t.padding.left, taffy::LengthPercentage::length(20.0));
        assert_eq!(t.padding.top, taffy::LengthPercentage::length(2.0));
        assert_eq!(
            t.margin.right,
            taffy::LengthPercentageAuto::length(1.0),
            "start margin is the right edge in RTL"
        );
        assert_eq!(
            t.border.left,
            taffy::LengthPercentage::length(3.0),
            "end border is the left edge in RTL"
        );
        let ltr = to_taffy(&s, Direction::Ltr);
        assert_eq!(ltr.direction, taffy::Direction::Ltr);
        assert_eq!(ltr.padding.left, taffy::LengthPercentage::length(10.0));
        assert_eq!(ltr.padding.right, taffy::LengthPercentage::length(20.0));
    }
}
