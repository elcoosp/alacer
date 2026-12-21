// The M167 panic policy (ADR-0172): `unwrap`/`expect`/`panic!` are denied in
// library code, and inline test modules keep them for test ergonomics.
#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]

//! Alacer's widget library: the M0 set the counter and the scrolling list
//! need, the M3 text input (the editing contract's editor — selection,
//! pointer, word, clipboard, and history tiers ride it), the M6 canon
//! (checkbox, data table) the todo and data-table apps need, the M20 value
//! tier's slider, the M21 value tier's read half (the progress indicator
//! the app reports through), the M82 canvas (the app's own paint closure
//! through the paint seam), and the panel/table/list vocabulary the M5
//! tour assembles.
//!
//! Widgets are retained: created once, mutated in place, painted on demand.
//! Reactive text lands through `RenderBinding`s; input lands through
//! `on_pointer_event` + `EventCtx` mask requests. Every widget carries a
//! required role and label (ADR-5).

mod auto_complete;
mod button;
mod canon;
mod canvas;
mod checkbox;
mod column;
mod combo;
mod context_menu;
mod dialog;
mod disclosure;
mod form;
mod heading;
mod icon;
mod image;
mod label;
mod landmark;
mod link;
mod list;
mod menu;
mod meter;
mod panel;
mod progress;
mod radio;
mod registry;
mod shortcut_sheet;
mod slider;
mod spin_button;
mod spinner;
mod split;
mod switch;
mod tab;
mod tab_panel;
mod table;
mod text_input;
mod toast;
mod toolbar;
mod tooltip;
mod tree;
mod virtual_list;

pub use auto_complete::AutoComplete;
pub use button::Button;
pub use canon::{DataTableHandles, TodoFilter, TodoHandles, TodoItem, data_table_app, todo_app};
pub use canvas::Canvas;
pub use checkbox::Checkbox;
pub use column::{Column, Row, Spacer};
pub use combo::{ComboBox, ComboHandle, ListBox, OptionItem, Select};
pub use context_menu::{
    ContextMenuAnchor, ContextMenuController, ContextMenuEntry, ContextMenuHandle, ContextMenuItem,
    ContextMenuPopup, ContextMenuTarget,
};
pub use dialog::Dialog;
pub use disclosure::{
    Accordion, AccordionHandle, AccordionPolicy, DEFAULT_DISCLOSURE_DURATION, Disclosure,
    DisclosurePanel,
};
pub use form::{
    Field, FieldError, FieldHandle, FieldMessage, Form, FormHandle, SubmitOutcome, ValidationState,
};
pub use heading::Heading;
pub use icon::{
    DEFAULT_ICON_CACHE_CAPACITY, DEFAULT_ICON_SIZE, Icon, IconCache, IconCacheStats, IconError,
    IconName, IconSource, MAX_ICON_DIMENSION, Raster,
};
pub use image::Image;
pub use label::Label;
pub use landmark::Landmark;
pub use link::Link;
pub use list::{List, ListHandle};
pub use menu::{Menu, MenuBar, MenuItem};
pub use meter::Meter;
pub use panel::Panel;
pub use progress::Progress;
pub use radio::{Radio, RadioGroup};
pub use registry::default_registry;
pub use shortcut_sheet::{
    ShortcutEntry, ShortcutGroup, ShortcutGrouping, ShortcutSheet, ShortcutSheetHandle,
};
pub use slider::Slider;
pub use spin_button::SpinButton;
pub use spinner::Spinner;
pub use split::{Orientation, SplitHandle, SplitPane, SplitPaneChild, Splitter};
pub use switch::Switch;
pub use tab::{DEFAULT_INDICATOR_DURATION, Tab, TabList, TabStripHandle};
pub use tab_panel::TabPanel;
pub use table::{ColumnHeader, Table, TableCell, TableRow};
pub use text_input::TextInput;
pub use toast::{
    DEFAULT_TOAST_DURATION, Toast, ToastHandle, ToastHost, ToastId, ToastSeverity, ToastUpdate,
};
pub use toolbar::Toolbar;
pub use tooltip::Tooltip;
pub use tree::{Tree, TreeItem};
pub use virtual_list::{RowBuilder, VirtualList, VirtualListHandle, VirtualWindow};

use alacer_core::widget::Widget;

/// Boxes any widget into the arena's erased type.
pub trait BoxedWidget: Widget + Sized + 'static {
    /// Boxes the widget.
    fn boxed(self) -> Box<dyn Widget> {
        Box::new(self)
    }
}

impl<W: Widget> BoxedWidget for W {}

use alacer_core::color::Color;
use alacer_core::scene::PaintCtx;

/// The shared color constants and type sizes every widget reads.
///
/// Since M73 (ADR-0079) these are the **canon pin**, not the paint
/// source: a widget's un-overridden paint roles resolve from the
/// installed [`alacer_core::theme::ThemeSeam`] at paint time
/// ([`alacer_core::theme::Palette::CANON`] pins these exact values, so
/// a default build paints what 0.16 painted), while an app-set color —
/// a builder prop or a `set_*` write — stays the override it was.
/// What remains here are the canon constants themselves and the font
/// metrics (the seam is paint-color-only; runtime font metrics are a
/// pre-registered re-open rule).
pub mod theme {
    use super::Color;

    pub use alacer_core::theme::{
        Density, Palette, Radius, RadiusStep, SpaceStep, Spacing, ThemeTokens, Typography,
    };

    /// Window background.
    #[deprecated(
        note = "use `alacer_core::theme::Palette::CANON.surface` (or `ThemeTokens::COMFORTABLE.color.surface`)"
    )]
    pub const SURFACE: Color = Palette::CANON.surface;
    /// Container background.
    #[deprecated(
        note = "use `alacer_core::theme::Palette::CANON.panel` (or `ThemeTokens::COMFORTABLE.color.panel`)"
    )]
    pub const PANEL: Color = Palette::CANON.panel;
    /// Primary button fill.
    #[deprecated(
        note = "use `alacer_core::theme::Palette::CANON.accent` (or `ThemeTokens::COMFORTABLE.color.accent`)"
    )]
    pub const ACCENT: Color = Palette::CANON.accent;
    /// Primary button fill while pressed.
    #[deprecated(
        note = "use `alacer_core::theme::Palette::CANON.accent_pressed` (or `ThemeTokens::COMFORTABLE.color.accent_pressed`)"
    )]
    pub const ACCENT_PRESSED: Color = Palette::CANON.accent_pressed;
    /// Text-selection highlight: the accent at a quarter opacity, behind
    /// the selected range (M11, ADR-0017).
    #[deprecated(
        note = "use `alacer_core::theme::Palette::CANON.selection` (or `ThemeTokens::COMFORTABLE.color.selection`)"
    )]
    pub const SELECTION: Color = Palette::CANON.selection;
    /// Body text.
    #[deprecated(
        note = "use `alacer_core::theme::Palette::CANON.text` (or `ThemeTokens::COMFORTABLE.color.text`)"
    )]
    pub const TEXT: Color = Palette::CANON.text;
    /// Muted text.
    #[deprecated(
        note = "use `alacer_core::theme::Palette::CANON.text_muted` (or `ThemeTokens::COMFORTABLE.color.text_muted`)"
    )]
    pub const TEXT_MUTED: Color = Palette::CANON.text_muted;
    /// Hairline separators.
    #[deprecated(
        note = "use `alacer_core::theme::Palette::CANON.border` (or `ThemeTokens::COMFORTABLE.color.border`)"
    )]
    pub const BORDER: Color = Palette::CANON.border;
    /// Base font size.
    #[deprecated(
        note = "use `alacer_core::theme::Typography::CANON.body` (or `ThemeTokens::COMFORTABLE.typography.body`)"
    )]
    pub const FONT_SIZE: f32 = Typography::CANON.body;
    /// Line height multiplier baked into text layout.
    #[deprecated(
        note = "use `alacer_core::theme::Typography::CANON.line_height` (or `ThemeTokens::COMFORTABLE.typography.line_height`)"
    )]
    pub const LINE_HEIGHT: f32 = Typography::CANON.line_height;
}

/// Paints a focus ring inside a widget's bounds (M284): a two-pixel
/// outline inset one pixel from the edge, so every ring pixel sits on the
/// widget's own fill instead of straddling the surrounding page. The
/// caller picks a color that contrasts with that fill (WCAG 2.4.7 /
/// 1.4.11: at least 3:1).
pub(crate) fn paint_focus_ring(
    ctx: &mut PaintCtx<'_>,
    size: (f32, f32),
    radius: f32,
    color: Color,
) {
    let inset = 1.0;
    let rect = alacer_core::geom::Rect::new(
        alacer_core::geom::Point::new(inset, inset),
        alacer_core::geom::Size::new(
            (size.0 - inset * 2.0).max(0.0),
            (size.1 - inset * 2.0).max(0.0),
        ),
    );
    ctx.push_quad(alacer_core::scene::Quad {
        rect,
        color: Color::TRANSPARENT,
        corner_radius: (radius - inset).max(0.0),
        border_color: color,
        border_width: 2.0,
        clip: None,
    });
}

/// Paints a solid background quad for a widget's full bounds.
pub(crate) fn paint_background(
    ctx: &mut PaintCtx<'_>,
    size: (f32, f32),
    color: Color,
    radius: f32,
    border: (Color, f32),
) {
    let bounds = alacer_core::geom::Rect::new(
        alacer_core::geom::Point::zero(),
        alacer_core::geom::Size::new(size.0, size.1),
    );
    ctx.push_quad(alacer_core::scene::Quad {
        rect: bounds,
        color,
        corner_radius: radius,
        border_color: border.0,
        border_width: border.1,
        clip: None,
    });
}

#[cfg(test)]
mod tests {
    use super::theme;

    #[test]
    fn theme_colors_are_distinct_enough_for_snapshots() {
        let palette = theme::Palette::CANON;
        assert_ne!(palette.surface, palette.panel);
        assert_ne!(palette.accent, palette.accent_pressed);
        assert_ne!(palette.text, palette.text_muted);
        const {
            assert!(theme::Typography::CANON.body > 0.0);
        }
    }

    #[test]
    #[allow(deprecated)]
    fn the_canon_palette_pins_the_widget_constants() {
        // ADR-0079's pin: the seam's canon palette is byte-identical to
        // the constants this crate shipped through 0.16 — a default
        // build paints what the blessed corpus was blessed with.
        assert_eq!(alacer_core::theme::Palette::CANON.surface, theme::SURFACE);
        assert_eq!(alacer_core::theme::Palette::CANON.panel, theme::PANEL);
        assert_eq!(alacer_core::theme::Palette::CANON.accent, theme::ACCENT);
        assert_eq!(
            alacer_core::theme::Palette::CANON.accent_pressed,
            theme::ACCENT_PRESSED
        );
        assert_eq!(
            alacer_core::theme::Palette::CANON.selection,
            theme::SELECTION
        );
        assert_eq!(alacer_core::theme::Palette::CANON.text, theme::TEXT);
        assert_eq!(
            alacer_core::theme::Palette::CANON.text_muted,
            theme::TEXT_MUTED
        );
        assert_eq!(alacer_core::theme::Palette::CANON.border, theme::BORDER);
    }
}
