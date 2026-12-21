//! The runtime theme seam (§7.2 pass 8, ADR-0079): the palette every
//! widget borrows for its un-overridden paint roles becomes an
//! installed implementation the paint pass resolves — the way the
//! clipboard is a seam ([`crate::clipboard::ClipboardSeam`], ADR-0020)
//! and text measurement is a seam ([`crate::style::MeasureFn`], ADR-9).
//! The palette was ten compile-time constants on
//! `alacer_widgets::theme` — "make it dark" meant rebuilding every
//! widget, and no door answered the ask at all.
//!
//! The seam's shape is the codebase's own: the app installs a
//! [`ThemeSeam`] through [`crate::passes::PassPipeline::set_theme`],
//! the door answers `false` on a swap that lands where the palette
//! already is (the idle-frame property, A1's rule at the theme tier —
//! no broadcast, no record), and lands the swap otherwise: the roles
//! resolve once per paint pass into [`crate::scene::PaintCtx`], the
//! widgets paint the roles their app did not override, and the
//! broadcast rides the one invalidation currency — `Change::PAINT` on
//! every node, the mask's own documented semantics ("a color change
//! repaints this node only"), never a private repaint channel.
//!
//! The swap answers on the causal log: one
//! [`crate::inspect::ThemeRecord`] per swap that landed — the
//! palette's tag, never its colors (the payload rule's shape: the log
//! names the palette, `PaintCtx` carries it) — and since M78 (ADR-0084,
//! ADR-0082's second pre-registered re-open rule reaching the theme
//! tier) the broadcast's node count rides beside the tag (the lengths
//! rule: the count names the swap's reach, the ids never riding, the
//! composed swap naming the same reach the flip's broadcast resolved —
//! one flip, one count) — the route-drop trail's
//! shape (ADR-0063), bounded, drained at the tick's start, silent
//! while nobody listens (the A7 idle contract).
//!
//! ```text
//! // The door (core-only dependency):
//! pipeline.set_theme(Box::new(MyPalette));
//! // The paint half (widgets, per node):
//! let fill = self.fill.unwrap_or(ctx.palette().accent);
//! ```

use std::cell::Cell;
use std::cell::RefCell;
use std::collections::VecDeque;
use std::fmt::Write as _;

use crate::color::{Color, contrast_ratio};
use crate::inspect::ThemeRecord;

/// One step on the spacing scale.
///
/// The scale is the design vocabulary's shared unit: a widget that needs a
/// small inset asks for [`SpaceStep::Sm`] and reads whatever the active
/// [`Density`] resolves it to, never a bare number.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum SpaceStep {
    /// The tightest step: hairline insets.
    Xs,
    /// A small inset: icon-to-label gaps.
    Sm,
    /// The default step: control padding.
    #[default]
    Md,
    /// A large inset: group separation.
    Lg,
    /// The largest step: section separation.
    Xl,
}

/// The spacing scale in logical pixels, one value per [`SpaceStep`].
///
/// The comfortable scale is the canon the widgets were laid out with; the
/// compact scale is the data-dense variant [`Density::Compact`] selects.
/// Every value is non-negative and the compact value never exceeds the
/// comfortable one at the same step.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Spacing {
    /// The extra-small step.
    pub xs: f32,
    /// The small step.
    pub sm: f32,
    /// The medium (default) step.
    pub md: f32,
    /// The large step.
    pub lg: f32,
    /// The extra-large step.
    pub xl: f32,
}

impl Spacing {
    /// The comfortable scale: the canon widget layout.
    pub const COMFORTABLE: Self = Self {
        xs: 2.0,
        sm: 4.0,
        md: 8.0,
        lg: 12.0,
        xl: 16.0,
    };

    /// The compact scale: every step tightened for data-dense screens.
    pub const COMPACT: Self = Self {
        xs: 1.0,
        sm: 2.0,
        md: 4.0,
        lg: 8.0,
        xl: 12.0,
    };

    /// The value at `step`.
    #[must_use]
    pub const fn step(self, step: SpaceStep) -> f32 {
        match step {
            SpaceStep::Xs => self.xs,
            SpaceStep::Sm => self.sm,
            SpaceStep::Md => self.md,
            SpaceStep::Lg => self.lg,
            SpaceStep::Xl => self.xl,
        }
    }
}

impl Default for Spacing {
    fn default() -> Self {
        Self::COMFORTABLE
    }
}

/// One step on the corner-radius scale.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum RadiusStep {
    /// A barely-rounded edge: inline chips.
    Sm,
    /// The default radius: fields and menus.
    #[default]
    Md,
    /// A rounded surface: buttons and cards.
    Lg,
    /// Fully rounded: pills and thumbs.
    Pill,
}

/// The corner-radius scale in logical pixels, one value per
/// [`RadiusStep`].
///
/// These are the radii the widgets already drew (`2.0`, `4.0`, `6.0`); the
/// scale names them so a theme can retune them in one place.
/// [`RadiusStep::Pill`] is a large sentinel the raster clamps to half the
/// painted extent, not a measured size.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Radius {
    /// The small radius.
    pub sm: f32,
    /// The medium (default) radius.
    pub md: f32,
    /// The large radius.
    pub lg: f32,
    /// The pill sentinel.
    pub pill: f32,
}

impl Radius {
    /// The canon radius scale: the values the blessed corpus was drawn with.
    pub const CANON: Self = Self {
        sm: 2.0,
        md: 4.0,
        lg: 6.0,
        pill: 999.0,
    };

    /// The value at `step`.
    #[must_use]
    pub const fn step(self, step: RadiusStep) -> f32 {
        match step {
            RadiusStep::Sm => self.sm,
            RadiusStep::Md => self.md,
            RadiusStep::Lg => self.lg,
            RadiusStep::Pill => self.pill,
        }
    }
}

impl Default for Radius {
    fn default() -> Self {
        Self::CANON
    }
}

/// The typography scale: a body size and the line-height multiplier text
/// layout bakes in.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Typography {
    /// Body font size in pixels.
    pub body: f32,
    /// Line-height multiplier.
    pub line_height: f32,
}

impl Typography {
    /// The canon typography: what `alacer_widgets::theme` shipped through
    /// 0.16 (`FONT_SIZE` 16, `LINE_HEIGHT` 1.25).
    pub const CANON: Self = Self {
        body: 16.0,
        line_height: 1.25,
    };
}

impl Default for Typography {
    fn default() -> Self {
        Self::CANON
    }
}

/// How tightly a layout packs its spacing scale.
///
/// Density is a *variant over the spacing tokens*, never a per-widget
/// switch: [`Self::spacing`] resolves the scale, and a widget reads the
/// scale through [`SpaceStep`]. The comfortable variant is the default and
/// is the canon the blessed snapshot corpus was drawn with.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Density {
    /// The default, roomy scale.
    #[default]
    Comfortable,
    /// A tighter scale for data-dense screens.
    Compact,
}

impl Density {
    /// The spacing scale this density selects.
    #[must_use]
    pub const fn spacing(self) -> Spacing {
        match self {
            Self::Comfortable => Spacing::COMFORTABLE,
            Self::Compact => Spacing::COMPACT,
        }
    }
}

/// The complete theme token set: colors, spacing, radius, typography and
/// the density variant that selects the spacing scale.
///
/// [`Self::COMFORTABLE`] is the canon: its color, radius and typography are
/// byte-identical to what `alacer_widgets::theme` shipped through 0.16, so a
/// default build paints the blessed corpus unchanged.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ThemeTokens {
    /// The paint roles.
    pub color: Palette,
    /// The spacing scale.
    pub spacing: Spacing,
    /// The corner-radius scale.
    pub radius: Radius,
    /// The typography scale.
    pub typography: Typography,
    /// The density variant `spacing` was resolved from.
    pub density: Density,
}

impl ThemeTokens {
    /// The default token set: the canon palette and scales at
    /// [`Density::Comfortable`].
    pub const COMFORTABLE: Self = Self {
        color: Palette::CANON,
        spacing: Spacing::COMFORTABLE,
        radius: Radius::CANON,
        typography: Typography::CANON,
        density: Density::Comfortable,
    };

    /// The data-dense token set: the canon palette and scales at
    /// [`Density::Compact`].
    pub const COMPACT: Self = Self {
        spacing: Spacing::COMPACT,
        density: Density::Compact,
        ..Self::COMFORTABLE
    };

    /// The high-contrast token set: the [`Palette::HIGH_CONTRAST`] paint
    /// roles with every canon scale unchanged (M285). Selecting it is a
    /// palette decision, never a spacing or type one.
    pub const HIGH_CONTRAST: Self = Self {
        color: Palette::HIGH_CONTRAST,
        ..Self::COMFORTABLE
    };

    /// The same tokens with `density` applied to the spacing scale.
    #[must_use]
    pub const fn with_density(self, density: Density) -> Self {
        Self {
            spacing: density.spacing(),
            density,
            ..self
        }
    }
}

impl Default for ThemeTokens {
    fn default() -> Self {
        Self::COMFORTABLE
    }
}

/// The AA minimum for text and images of text (WCAG 1.4.3), as the theme
/// audit measures it.
pub const TEXT_CONTRAST_MINIMUM: f32 = 4.5;

/// The AA minimum for non-text content: UI component boundaries, states,
/// and graphics (WCAG 1.4.11), as the theme audit measures it.
pub const NON_TEXT_CONTRAST_MINIMUM: f32 = 3.0;

/// One pair's audit verdict: its stable name, the measured WCAG ratio, and
/// the AA minimum it had to meet.
pub type ContrastVerdict = (&'static str, f32, f32);

impl ThemeTokens {
    /// The WCAG 2.2 contrast ratio of one `(foreground, background)` pair,
    /// as `f32` for the theme tier's callers.
    ///
    /// Both colors are composited to opaque first (the selection highlight
    /// is translucent), so the answer is exactly what [`crate::color::contrast_ratio`]
    /// measures. The ratio is symmetric and always `1.0..=21.0`.
    #[must_use]
    #[expect(
        clippy::cast_possible_truncation,
        reason = "the ratio is a bounded 1.0..=21.0 measure; f32 keeps more precision than a contrast verdict needs"
    )]
    pub fn contrast(pair: (Color, Color)) -> f32 {
        contrast_ratio(pair.0, pair.1) as f32
    }

    /// Every required AA pair this palette paints that falls below its
    /// minimum: the audit an app runs on its own palette.
    ///
    /// The pair table is the theme's documented set (body, muted, accent,
    /// selection and on-accent text; accent, indicator, border and popup
    /// non-text boundaries), each measured against [`TEXT_CONTRAST_MINIMUM`]
    /// or [`NON_TEXT_CONTRAST_MINIMUM`]. The disabled-label pair is not
    /// audited: WCAG exempts inactive components. The returned verdicts are
    /// `(name, ratio, minimum)`; an empty vector is a passing audit.
    #[must_use]
    pub fn audit(&self) -> Vec<ContrastVerdict> {
        aa_pairs(self.color)
            .into_iter()
            .filter_map(|(name, foreground, background, minimum)| {
                let ratio = Self::contrast((foreground, background));
                (ratio < minimum).then_some((name, ratio, minimum))
            })
            .collect()
    }

    /// The audit as a checked result: `Ok(())` when every required pair
    /// meets AA, the failing verdicts otherwise.
    ///
    /// # Errors
    ///
    /// Returns the non-empty [`Self::audit`] verdict set when at least one
    /// required pair is below its AA minimum.
    pub fn assert_aa(&self) -> Result<(), Vec<ContrastVerdict>> {
        let failures = self.audit();
        if failures.is_empty() {
            Ok(())
        } else {
            Err(failures)
        }
    }

    /// The token set as JSON: the stable `alacer.theme-tokens` schema,
    /// version 1 (ADR-0220).
    ///
    /// Colors are strings: `#RRGGBB` for an opaque color, `#RRGGBBAA` when
    /// the alpha is not 255 (the canon selection is the one translucent
    /// token). Scales are numbers under unit-named keys: `spacing_px` and
    /// `radius_px` are logical pixels, `typography.body_px` is pixels, and
    /// `typography.line_height` is the unitless multiplier. A non-finite
    /// number serializes as `null` (JSON has no NaN or infinity).
    #[must_use]
    pub fn to_json(&self) -> String {
        let mut out = String::from("{\n");
        out.push_str("  \"schema\": \"alacer.theme-tokens\",\n");
        out.push_str("  \"version\": 1,\n");
        let _ = writeln!(out, "  \"density\": \"{}\",", density_name(self.density));

        out.push_str("  \"color\": {\n");
        let colors = [
            ("surface", self.color.surface),
            ("panel", self.color.panel),
            ("accent", self.color.accent),
            ("accent_pressed", self.color.accent_pressed),
            ("selection", self.color.selection),
            ("text", self.color.text),
            ("text_muted", self.color.text_muted),
            ("border", self.color.border),
            ("on_accent", self.color.on_accent),
        ];
        for (index, (name, color)) in colors.iter().enumerate() {
            let comma = if index + 1 == colors.len() { "" } else { "," };
            let _ = writeln!(out, "    \"{name}\": \"{}\"{comma}", hex(*color));
        }
        out.push_str("  },\n");

        out.push_str("  \"spacing_px\": {\n");
        let spacing = [
            ("xs", self.spacing.xs),
            ("sm", self.spacing.sm),
            ("md", self.spacing.md),
            ("lg", self.spacing.lg),
            ("xl", self.spacing.xl),
        ];
        for (index, (name, value)) in spacing.iter().enumerate() {
            let comma = if index + 1 == spacing.len() { "" } else { "," };
            let _ = writeln!(out, "    \"{name}\": {}{comma}", json_number(*value));
        }
        out.push_str("  },\n");

        out.push_str("  \"radius_px\": {\n");
        let radius = [
            ("sm", self.radius.sm),
            ("md", self.radius.md),
            ("lg", self.radius.lg),
            ("pill", self.radius.pill),
        ];
        for (index, (name, value)) in radius.iter().enumerate() {
            let comma = if index + 1 == radius.len() { "" } else { "," };
            let _ = writeln!(out, "    \"{name}\": {}{comma}", json_number(*value));
        }
        out.push_str("  },\n");

        out.push_str("  \"typography\": {\n");
        let _ = writeln!(
            out,
            "    \"body_px\": {},",
            json_number(self.typography.body)
        );
        let _ = writeln!(
            out,
            "    \"line_height\": {}",
            json_number(self.typography.line_height)
        );
        out.push_str("  }\n");
        out.push_str("}\n");
        out
    }

    /// The token set as CSS custom properties on `:root`, the stable
    /// `--alacer-*` vocabulary (ADR-0220).
    ///
    /// Every token is exactly one declaration: colors are hex strings (the
    /// same six/eight-digit rule as [`Self::to_json`]), spacing, radius and
    /// the body size carry a `px` unit, the line height is unitless, and
    /// the density is a bare word.
    #[must_use]
    pub fn to_css(&self) -> String {
        let mut out = String::from(
            "/* Alacer theme tokens: alacer.theme-tokens v1 (ADR-0220). */\n:root {\n",
        );

        let colors = [
            ("surface", self.color.surface),
            ("panel", self.color.panel),
            ("accent", self.color.accent),
            ("accent-pressed", self.color.accent_pressed),
            ("selection", self.color.selection),
            ("text", self.color.text),
            ("text-muted", self.color.text_muted),
            ("border", self.color.border),
            ("on-accent", self.color.on_accent),
        ];
        for (name, color) in colors {
            let _ = writeln!(out, "  --alacer-color-{name}: {};", hex(color));
        }

        let spacing = [
            ("xs", self.spacing.xs),
            ("sm", self.spacing.sm),
            ("md", self.spacing.md),
            ("lg", self.spacing.lg),
            ("xl", self.spacing.xl),
        ];
        for (name, value) in spacing {
            let _ = writeln!(out, "  --alacer-spacing-{name}: {value}px;");
        }

        let radius = [
            ("sm", self.radius.sm),
            ("md", self.radius.md),
            ("lg", self.radius.lg),
            ("pill", self.radius.pill),
        ];
        for (name, value) in radius {
            let _ = writeln!(out, "  --alacer-radius-{name}: {value}px;");
        }

        let _ = writeln!(
            out,
            "  --alacer-typography-body: {}px;",
            self.typography.body
        );
        let _ = writeln!(
            out,
            "  --alacer-typography-line-height: {};",
            self.typography.line_height
        );
        let _ = writeln!(out, "  --alacer-density: {};", density_name(self.density));
        out.push_str("}\n");
        out
    }
}

/// The CSS/JSON word for a density variant.
const fn density_name(density: Density) -> &'static str {
    match density {
        Density::Comfortable => "comfortable",
        Density::Compact => "compact",
    }
}

/// A color as hex: `#RRGGBB` when opaque, `#RRGGBBAA` otherwise.
fn hex(color: Color) -> String {
    if color.a == 255 {
        format!("#{:02X}{:02X}{:02X}", color.r, color.g, color.b)
    } else {
        format!(
            "#{:02X}{:02X}{:02X}{:02X}",
            color.r, color.g, color.b, color.a
        )
    }
}

/// A token number as JSON: the shortest decimal form, `null` when non-finite.
fn json_number(value: f32) -> String {
    if value.is_finite() {
        format!("{value}")
    } else {
        String::from("null")
    }
}

/// The required AA pair table: `(name, foreground, background, minimum)`.
///
/// The selection pair composites the translucent highlight over the surface
/// first, exactly as the paint pass does; the disabled-label pair is absent
/// because WCAG exempts inactive components.
fn aa_pairs(palette: Palette) -> Vec<(&'static str, Color, Color, f32)> {
    let selection_on_surface = palette.selection.over(palette.surface);
    vec![
        (
            "text on surface",
            palette.text,
            palette.surface,
            TEXT_CONTRAST_MINIMUM,
        ),
        (
            "text on panel",
            palette.text,
            palette.panel,
            TEXT_CONTRAST_MINIMUM,
        ),
        (
            "muted text on panel",
            palette.text_muted,
            palette.panel,
            TEXT_CONTRAST_MINIMUM,
        ),
        (
            "muted text on surface",
            palette.text_muted,
            palette.surface,
            TEXT_CONTRAST_MINIMUM,
        ),
        (
            "on-accent text on accent",
            palette.on_accent,
            palette.accent,
            TEXT_CONTRAST_MINIMUM,
        ),
        (
            "on-accent text on accent-pressed",
            palette.on_accent,
            palette.accent_pressed,
            TEXT_CONTRAST_MINIMUM,
        ),
        (
            "accent text on surface",
            palette.accent,
            palette.surface,
            TEXT_CONTRAST_MINIMUM,
        ),
        (
            "text on selection",
            palette.text,
            selection_on_surface,
            TEXT_CONTRAST_MINIMUM,
        ),
        (
            "accent fill on surface",
            palette.accent,
            palette.surface,
            NON_TEXT_CONTRAST_MINIMUM,
        ),
        (
            "accent outline on panel",
            palette.accent,
            palette.panel,
            NON_TEXT_CONTRAST_MINIMUM,
        ),
        (
            "light indicator on accent",
            palette.on_accent,
            palette.accent,
            NON_TEXT_CONTRAST_MINIMUM,
        ),
        (
            "border outline on surface",
            palette.border,
            palette.surface,
            NON_TEXT_CONTRAST_MINIMUM,
        ),
        (
            "border outline on panel",
            palette.border,
            palette.panel,
            NON_TEXT_CONTRAST_MINIMUM,
        ),
        (
            "menu surface on window surface",
            palette.panel,
            palette.surface,
            NON_TEXT_CONTRAST_MINIMUM,
        ),
    ]
}

/// The theme trail's cap: facts carried per thread before the oldest
/// evicts — the journal's own bounded rule (§14.3) applied to the theme
/// tier (a devtools log, not a frame-budget liability; the same order
/// the edit, announcement, and route-drop trails ride).
pub const THEME_TRAIL_CAP: usize = 256;

/// The paint roles one palette owns — the vocabulary the widgets
/// borrow, the canon palette pins, and a retheme re-resolves. Plain
/// data (`Copy`): the paint pass resolves the palette once per pass
/// and hands copies through [`crate::scene::PaintCtx`]; a swap that
/// lands where this value already is queues nothing (the door's
/// `PartialEq` idle rule).
///
/// Each role names the look it paints, not the widget that reads it —
/// a role is borrowed by several widgets (the border hairline on the
/// table, the track, the unavailable rail), and the canon values pin
/// the constants the blessed snapshot corpus was blessed with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Palette {
    /// Window background (the `panel` element's default fill).
    pub surface: Color,
    /// Raised container background; an input's own background.
    pub panel: Color,
    /// The primary action's fill; a control's active accent.
    pub accent: Color,
    /// The accent while the control is pressed.
    pub accent_pressed: Color,
    /// Text-selection highlight behind the selected range (M11,
    /// ADR-0017).
    pub selection: Color,
    /// Body text.
    pub text: Color,
    /// Muted text; a control's unavailable label.
    pub text_muted: Color,
    /// Hairline separators; an unfocused rail; the unavailable fill.
    pub border: Color,
    /// Text sitting on the accent (the button's label default).
    pub on_accent: Color,
}

impl Palette {
    /// The canon palette: the exact constants `alacer_widgets::theme`
    /// shipped through 0.16 — the values the blessed snapshot corpus
    /// was blessed with. A default build (no [`ThemeSeam`] installed)
    /// resolves these, so a retheme never silently re-paints an
    /// untouched app.
    pub const CANON: Self = Self {
        surface: Color::rgb(245, 246, 248),
        panel: Color::rgb(255, 255, 255),
        accent: Color::rgb(37, 99, 235),
        accent_pressed: Color::rgb(29, 78, 216),
        selection: Color {
            r: 37,
            g: 99,
            b: 235,
            a: 64,
        },
        text: Color::rgb(15, 23, 42),
        text_muted: Color::rgb(100, 116, 139),
        border: Color::rgb(203, 213, 225),
        on_accent: Color::WHITE,
    };

    /// The high-contrast variant (M285): a dark palette whose every
    /// documented text pair clears 4.5:1 and every non-text pair clears
    /// 3:1, including the four canon pairs that are below AA
    /// (`text_muted` on `surface`, `border` on both backgrounds, and the
    /// outline-less menu surface). The values are the M280 proposals
    /// applied as a *variant*, so the canon palette and the blessed
    /// snapshot corpus never move: a consumer selects this palette by
    /// the OS fact through [`Self::for_high_contrast`].
    ///
    /// The disabled-label pair (`text_muted` on `border`) stays below AA
    /// exactly as it does in the canon: WCAG exempts inactive components,
    /// and no palette can make a boundary role both a visible outline and
    /// a readable disabled fill.
    pub const HIGH_CONTRAST: Self = Self {
        surface: Color::rgb(0, 0, 0),
        panel: Color::rgb(90, 90, 90),
        accent: Color::rgb(102, 178, 255),
        accent_pressed: Color::rgb(70, 150, 240),
        selection: Color::new(102, 178, 255, 64),
        text: Color::WHITE,
        text_muted: Color::rgb(224, 224, 224),
        border: Color::rgb(176, 176, 176),
        on_accent: Color::BLACK,
    };

    /// The palette for the OS's high-contrast fact: the canon when the
    /// fact is off (the default build's byte-identical answer), the
    /// [`Self::HIGH_CONTRAST`] variant when it is on.
    #[must_use]
    pub const fn for_high_contrast(high_contrast: bool) -> Self {
        if high_contrast {
            Self::HIGH_CONTRAST
        } else {
            Self::CANON
        }
    }

    /// Resolves the OS's reduced-transparency fact: when it is on, the
    /// palette's one translucent role (the text-selection highlight) is
    /// composited over the window surface and made opaque, so nothing
    /// behind the selection shows through. The painted color on the
    /// surface is unchanged (the composite is exactly what the renderer
    /// blended before); only its alpha representation moves to 255. When
    /// the fact is off the palette is returned unchanged.
    #[must_use]
    pub fn with_reduced_transparency(self, reduced_transparency: bool) -> Self {
        if !reduced_transparency {
            return self;
        }
        Self {
            selection: self.selection.over(self.surface),
            ..self
        }
    }

    /// Both accessibility facts at once: the high-contrast variant
    /// selected by [`Self::for_high_contrast`], then the transparency
    /// resolution applied by [`Self::with_reduced_transparency`] (the
    /// order is irrelevant: the selection's composite base is the
    /// variant's own surface).
    #[must_use]
    pub fn resolved(high_contrast: bool, reduced_transparency: bool) -> Self {
        Self::for_high_contrast(high_contrast).with_reduced_transparency(reduced_transparency)
    }
}

/// The theme seam: implemented by the app (or by any palette library
/// on top of it), installed through
/// [`crate::passes::PassPipeline::set_theme`], resolved by the paint
/// pass once per frame. `Send + Sync` like [`crate::style::MeasureFn`]
/// — the pipeline owns the implementation across the platform loop.
///
/// The trait's contract is total: every role answers, every frame. A
/// palette that cannot answer a role is a palette that cannot paint —
/// the [`Palette`] struct is the contract, the trait is the
/// installation.
pub trait ThemeSeam: Send + Sync + 'static {
    /// The roles this palette resolves, re-read once per paint pass —
    /// a palette may answer differently over its lifetime (a
    /// time-of-day tint, an OS setting it polls), the swap door's
    /// equality check prices the values it held at install time.
    fn palette(&self) -> Palette;

    /// The palette's tag — the stable name the causal log's
    /// [`crate::inspect::ThemeRecord`] carries (the wire vocabulary's
    /// naming rule): `""`-free, app-defined (`"canon"`, `"midnight"`,
    /// `"high_contrast"`).
    fn name(&self) -> &'static str;
}

/// The provided canon theme (§13.3, the provided-implementation rule
/// beside every seam — [`crate::trail::TrailLog`]'s precedent): the
/// palette the constants pinned, installable by name so a consumer
/// that swapped away can swap back through the same door it swapped
/// in. Installing it where nothing is installed is the no-op the door
/// answers `false` on.
#[derive(Debug, Clone, Copy, Default)]
pub struct CanonPalette;

impl ThemeSeam for CanonPalette {
    fn palette(&self) -> Palette {
        Palette::CANON
    }

    fn name(&self) -> &'static str {
        "canon"
    }
}

thread_local! {
    /// Whether the trail notes facts: enabled by the dispatching
    /// pipeline when a devtools observer installs
    /// ([`crate::passes`] `PassPipeline::set_observer`), off
    /// otherwise — the disabled trail costs one branch per swap (the
    /// A7 idle contract).
    static TRAIL_ENABLED: Cell<bool> = const { Cell::new(false) };
    /// The facts queued since the last tick drain — the handler side
    /// of the trail, bounded by [`THEME_TRAIL_CAP`] with oldest-first
    /// eviction, so a fact queued where no pipeline will ever drain
    /// still terminates.
    static TRAIL: RefCell<VecDeque<ThemeRecord>> = const { RefCell::new(VecDeque::new()) };
}

/// Enables or disables the theme trail (the pipeline's side of the
/// trail: `PassPipeline::set_observer` turns it on when a devtools
/// observer installs). Disabling never clears the queue — the drain
/// owns that.
pub(crate) fn set_theme_trail_enabled(enabled: bool) {
    TRAIL_ENABLED.with(|slot| slot.set(enabled));
}

/// Notes one theme fact on this thread's trail (the note site's side of
/// the trail, ADR-0079): a no-op while the trail is disabled, an
/// oldest-evicting push while it rides. [`crate::passes`]
/// `PassPipeline::set_theme` calls this at the exact place the swap
/// lands — so a status line, an inspector trail, or a test reads the
/// theme tier without re-implementing the observation at the call
/// site. Public like [`crate::frame_refusal::note_frame_refusal`]: the
/// note site's own door, priced by the bench corpus
/// (`theme/note_disabled`, `theme/note_enabled_bounded`) and usable by
/// a composition that drives its own theme door outside the pipeline.
/// One fact per swap that landed: a swap that lands where the palette
/// already is queues nothing (the door's idle rule), and the record
/// rides *beside* the door's `bool` answer, never instead of it.
pub fn note_theme(record: ThemeRecord) {
    TRAIL_ENABLED.with(|enabled| {
        if !enabled.get() {
            return;
        }
        tracing::trace!(
            target: "alacer::theme",
            palette = %record.palette,
            "theme swap queued for the next tick"
        );
        TRAIL.with(|slot| {
            let mut queue = slot.borrow_mut();
            if queue.len() >= THEME_TRAIL_CAP {
                queue.pop_front();
            }
            queue.push_back(record);
        });
    });
}

/// The dispatching pipeline's drain: every fact queued on this thread
/// since the last tick, oldest first — the whole queue clears (a fact
/// streams once), the records then riding the observer as
/// [`crate::inspect::InspectEvent::Theme`].
pub(crate) fn take_theme_trail() -> Vec<ThemeRecord> {
    TRAIL.with(|slot| slot.borrow_mut().drain(..).collect())
}

#[cfg(test)]
mod tests {
    use super::{
        CanonPalette, Density, Palette, Radius, RadiusStep, SpaceStep, Spacing, THEME_TRAIL_CAP,
        ThemeSeam, ThemeTokens, Typography, note_theme, take_theme_trail,
    };
    use crate::color::Color;
    use crate::inspect::ThemeRecord;

    /// The default token set is the canon at the comfortable density: a
    /// default build paints exactly what 0.16 painted.
    #[test]
    fn the_default_tokens_are_the_canon_at_comfortable_density() {
        let tokens = ThemeTokens::default();
        assert_eq!(tokens, ThemeTokens::COMFORTABLE);
        assert_eq!(tokens.density, Density::Comfortable);
        assert_eq!(tokens.color, Palette::CANON);
        assert_eq!(tokens.radius, Radius::CANON);
        assert_eq!(tokens.typography, Typography::CANON);
        assert_eq!(tokens.spacing, Spacing::COMFORTABLE);
    }

    /// The compact density tightens every spacing step monotonically and
    /// leaves the colors, radius and typography alone.
    #[test]
    fn compact_density_tightens_every_spacing_step() {
        let comfortable = Density::Comfortable.spacing();
        let compact = Density::Compact.spacing();
        for step in [
            SpaceStep::Xs,
            SpaceStep::Sm,
            SpaceStep::Md,
            SpaceStep::Lg,
            SpaceStep::Xl,
        ] {
            assert!(
                compact.step(step) < comfortable.step(step),
                "compact must tighten {step:?}"
            );
        }
        let tokens = ThemeTokens::COMFORTABLE.with_density(Density::Compact);
        assert_eq!(tokens.spacing, Spacing::COMPACT);
        assert_eq!(tokens.color, Palette::CANON, "density never repaints");
        assert_eq!(tokens.radius, Radius::CANON);
        assert_eq!(tokens.typography, Typography::CANON);
    }

    /// The typed step accessors agree with the named fields.
    #[test]
    fn the_typed_step_accessors_read_their_fields() {
        let spacing = Spacing::COMFORTABLE;
        assert_eq!(spacing.step(SpaceStep::Xs), spacing.xs);
        assert_eq!(spacing.step(SpaceStep::Xl), spacing.xl);
        let radius = Radius::CANON;
        assert_eq!(radius.step(RadiusStep::Sm), radius.sm);
        assert_eq!(radius.step(RadiusStep::Pill), radius.pill);
    }

    /// The canon palette pins the constants the blessed snapshot corpus
    /// was blessed with — byte for byte, the corpus's green depends on
    /// it.
    #[test]
    fn the_canon_palette_pins_the_blessed_constants() {
        let canon = Palette::CANON;
        assert_eq!(canon.surface, Color::rgb(245, 246, 248));
        assert_eq!(canon.panel, Color::rgb(255, 255, 255));
        assert_eq!(canon.accent, Color::rgb(37, 99, 235));
        assert_eq!(canon.accent_pressed, Color::rgb(29, 78, 216));
        assert_eq!(canon.selection, Color::new(37, 99, 235, 64));
        assert_eq!(canon.text, Color::rgb(15, 23, 42));
        assert_eq!(canon.text_muted, Color::rgb(100, 116, 139));
        assert_eq!(canon.border, Color::rgb(203, 213, 225));
        assert_eq!(canon.on_accent, Color::WHITE);
        assert_eq!(CanonPalette.palette(), canon);
        assert_eq!(CanonPalette.name(), "canon");
    }

    /// The high-contrast variant is selected by the OS fact and leaves
    /// every non-color token alone.
    #[test]
    fn the_high_contrast_variant_selects_by_the_fact() {
        assert_eq!(Palette::for_high_contrast(false), Palette::CANON);
        assert_eq!(Palette::for_high_contrast(true), Palette::HIGH_CONTRAST);
        assert_ne!(
            Palette::HIGH_CONTRAST,
            Palette::CANON,
            "the variant is a real palette, not an alias"
        );
        let tokens = ThemeTokens::HIGH_CONTRAST;
        assert_eq!(tokens.color, Palette::HIGH_CONTRAST);
        assert_eq!(
            tokens.spacing,
            Spacing::COMFORTABLE,
            "contrast never re-spaces"
        );
        assert_eq!(tokens.radius, Radius::CANON);
        assert_eq!(tokens.typography, Typography::CANON);
        assert_eq!(tokens.density, Density::Comfortable);
        assert_eq!(ThemeTokens::default(), ThemeTokens::COMFORTABLE);
    }

    /// Reduced transparency makes the selection opaque at exactly the
    /// color the renderer already blended on the surface; the off fact is
    /// the identity.
    #[test]
    fn reduced_transparency_makes_the_selection_opaque_in_place() {
        let canon = Palette::CANON;
        assert_eq!(canon.selection.a, 64, "the canon selection is translucent");
        assert_eq!(
            canon.with_reduced_transparency(false),
            canon,
            "the off fact is the identity"
        );
        let resolved = canon.with_reduced_transparency(true);
        assert_eq!(resolved.selection.a, 255, "the resolved fill is opaque");
        assert_eq!(
            resolved.selection,
            canon.selection.over(canon.surface),
            "the painted color on the surface is preserved"
        );
        assert_eq!(resolved.surface, canon.surface);
        assert_eq!(resolved.text, canon.text);

        let high = Palette::HIGH_CONTRAST.with_reduced_transparency(true);
        assert_eq!(high.selection.a, 255);
        assert_eq!(
            high.selection,
            Palette::HIGH_CONTRAST.selection.over(high.surface)
        );
        assert_eq!(
            Palette::resolved(true, true),
            high,
            "the combined resolution is the variant then the fact"
        );
        assert_eq!(Palette::resolved(false, false), canon);
    }

    /// The disabled trail is a no-op: nothing queues, the drain answers
    /// empty (the A7 idle contract, the frame-refusal trail's own test).
    #[test]
    fn the_disabled_trail_notes_nothing() {
        note_theme(ThemeRecord {
            palette: "midnight".to_string(),
            repainted: 0,
        });
        assert!(
            take_theme_trail().is_empty(),
            "no observer, no trail — nothing queued"
        );
    }

    /// The enabled trail queues bounded, oldest-first eviction, and the
    /// drain clears whole: a fact streams once.
    #[test]
    fn the_enabled_trail_queues_bounded_and_drains_once() {
        super::set_theme_trail_enabled(true);
        for i in 0..(THEME_TRAIL_CAP + 8) {
            note_theme(ThemeRecord {
                palette: format!("theme-{i}"),
                repainted: i,
            });
        }
        let drained = take_theme_trail();
        assert_eq!(drained.len(), THEME_TRAIL_CAP, "the cap bounds the trail");
        assert_eq!(
            drained[0].palette, "theme-8",
            "the oldest evicted first (the ninth swap's tag)"
        );
        assert_eq!(
            drained[0].repainted, 8,
            "the count rides beside the tag — the swap's own reach"
        );
        assert!(
            take_theme_trail().is_empty(),
            "the drain clears whole — a fact streams once"
        );
        super::set_theme_trail_enabled(false);
    }
}
