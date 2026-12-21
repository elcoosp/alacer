//! WCAG 2.2 AA mapping (M280, ADR-0208): the contrast math, the color
//! pairs the theme and the widgets paint, and the per-widget conformance
//! matrix the G25 gate is built from.
//!
//! Three pieces, all plain data:
//!
//! - **The math** ([`contrast_ratio`], [`check_contrast`]): the WCAG 2.2
//!   relative-luminance formula on sRGB channels, alpha composited over
//!   the background first (the selection highlight is translucent), and
//!   the two AA minimums ([`TEXT_CONTRAST_MINIMUM`] 4.5:1,
//!   [`NON_TEXT_CONTRAST_MINIMUM`] 3:1).
//! - **The pair table** ([`canonical_pairs`]): every foreground/background
//!   pair the canon palette paints, each classified as [`PairStatus`]:
//!   `Required` (must meet the minimum), `Exempt` (WCAG exempts it, the
//!   reason says why), or `AcceptedFailure` (documented below AA, the
//!   fix proposed in ADR-0208 and tracked to M284).
//! - **The widget matrix** ([`MATRIX`]): one row per element in
//!   `alacer_widgets::default_registry`, one verdict per [`Criterion`].
//!   A verdict is never assumed: a criterion the toolkit cannot judge
//!   headlessly is [`Verdict::Unverified`], not a pass.

use alacer_core::color::Color;
use alacer_core::theme::{Palette, ThemeTokens};

/// The AA minimum for text and images of text (WCAG 1.4.3).
pub const TEXT_CONTRAST_MINIMUM: f64 = 4.5;

/// The AA minimum for non-text content: UI component boundaries, states,
/// and graphics (WCAG 1.4.11).
pub const NON_TEXT_CONTRAST_MINIMUM: f64 = 3.0;

/// The minimum pointer target in logical pixels (WCAG 2.5.8, AA).
pub const TARGET_SIZE_MINIMUM: f32 = 24.0;

/// Whether a color pair carries text or a non-text indicator: selects the
/// AA minimum.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ContentKind {
    /// Text, or an image of text: 4.5:1.
    Text,
    /// A UI component boundary, state, or meaningful graphic: 3:1.
    NonText,
}

impl ContentKind {
    /// The AA minimum for this kind of content.
    #[must_use]
    pub const fn minimum(self) -> f64 {
        match self {
            Self::Text => TEXT_CONTRAST_MINIMUM,
            Self::NonText => NON_TEXT_CONTRAST_MINIMUM,
        }
    }
}

/// Composites a (possibly translucent) foreground over an opaque
/// background: source-over in non-premultiplied 8-bit RGBA.
///
/// The math is [`Color::over`]'s, in core, so the audit and the
/// reduced-transparency resolution measure and paint the same composite.
#[must_use]
pub fn composite(foreground: Color, background: Color) -> Color {
    foreground.over(background)
}

/// The WCAG 2.2 relative luminance of an opaque color.
///
/// The alpha channel is not part of the formula: composite a translucent
/// color first ([`composite`], or call [`contrast_ratio`], which does it).
#[must_use]
pub fn relative_luminance(color: Color) -> f64 {
    let channel = |value: u8| {
        let c = f64::from(value) / 255.0;
        if c <= 0.040_45 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126_f64.mul_add(
        channel(color.r),
        0.7152_f64.mul_add(channel(color.g), 0.0722 * channel(color.b)),
    )
}

/// The WCAG 2.2 contrast ratio between a foreground and a background,
/// both composited to opaque first.
///
/// The ratio is `(L1 + 0.05) / (L2 + 0.05)` with `L1` the lighter
/// luminance: always `1.0..=21.0`, order-independent, and symmetric.
#[must_use]
pub fn contrast_ratio(foreground: Color, background: Color) -> f64 {
    let opaque_background = composite(background, Color::WHITE);
    let opaque_foreground = composite(foreground, opaque_background);
    let first = relative_luminance(opaque_foreground);
    let second = relative_luminance(opaque_background);
    let (lighter, darker) = if first >= second {
        (first, second)
    } else {
        (second, first)
    };
    (lighter + 0.05) / (darker + 0.05)
}

/// A pair below its AA minimum: the measured ratio and the minimum it missed.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ContrastFailure {
    /// The measured contrast ratio.
    pub ratio: f64,
    /// The AA minimum the pair had to meet.
    pub minimum: f64,
}

impl std::fmt::Display for ContrastFailure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "contrast {:.2}:1 is below the {:.2}:1 minimum",
            self.ratio, self.minimum
        )
    }
}

impl std::error::Error for ContrastFailure {}

/// Checks one pair against its AA minimum: the ratio on success, a
/// [`ContrastFailure`] carrying both numbers otherwise.
///
/// # Errors
///
/// Returns [`ContrastFailure`] when the ratio is below
/// [`ContentKind::minimum`].
pub fn check_contrast(
    foreground: Color,
    background: Color,
    kind: ContentKind,
) -> Result<f64, ContrastFailure> {
    let ratio = contrast_ratio(foreground, background);
    let minimum = kind.minimum();
    if ratio >= minimum {
        Ok(ratio)
    } else {
        Err(ContrastFailure { ratio, minimum })
    }
}

/// How the pair table treats one color pair.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PairStatus {
    /// The pair must meet its AA minimum; a failure fails the G25 gate.
    Required,
    /// WCAG exempts the pair; the reason is the exemption's argument.
    Exempt(&'static str),
    /// The pair is documented below AA; the reason names the proposed fix
    /// (ADR-0208) and the gate pins the exact set so it cannot grow.
    AcceptedFailure(&'static str),
}

/// One foreground/background pair the canon paints, with its AA class.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ColorPair {
    /// The stable name the audit and the doc use.
    pub name: &'static str,
    /// The painted foreground.
    pub foreground: Color,
    /// The painted background (already composited if it was translucent).
    pub background: Color,
    /// Text or non-text: selects the minimum.
    pub kind: ContentKind,
    /// The AA class.
    pub status: PairStatus,
}

/// One pair's audit result: the pair, its measured ratio, and its minimum.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PairVerdict {
    /// The audited pair.
    pub pair: ColorPair,
    /// The measured contrast ratio.
    pub ratio: f64,
}

impl PairVerdict {
    /// The AA minimum this pair was measured against.
    #[must_use]
    pub fn minimum(&self) -> f64 {
        self.pair.kind.minimum()
    }

    /// Whether the measured ratio meets the minimum.
    #[must_use]
    pub fn meets(&self) -> bool {
        self.ratio >= self.minimum()
    }

    /// Whether this is a `Required` pair that missed its minimum: the G25
    /// gate is red exactly when any such verdict exists.
    #[must_use]
    pub fn is_required_failure(&self) -> bool {
        self.pair.status == PairStatus::Required && !self.meets()
    }
}

/// One pair, spelled compactly in the table below.
const fn pair(
    name: &'static str,
    foreground: Color,
    background: Color,
    kind: ContentKind,
    status: PairStatus,
) -> ColorPair {
    ColorPair {
        name,
        foreground,
        background,
        kind,
        status,
    }
}

/// The canon pair table: every foreground/background pair the theme and the
/// widget canon paint, read from [`ThemeTokens::COMFORTABLE`].
///
/// The table is the theme's, not a widget's copy: a token change moves every
/// pair at once, which is exactly the coupling the gate must see.
#[must_use]
pub fn canonical_pairs() -> Vec<ColorPair> {
    let palette = ThemeTokens::COMFORTABLE.color;
    let selection_on_surface = composite(palette.selection, palette.surface);
    let mut pairs = text_pairs(palette, selection_on_surface, false);
    pairs.extend(non_text_pairs(palette, false));
    pairs
}

/// The same pair table against [`Palette::HIGH_CONTRAST`] (M285), with
/// every non-exempt pair held to AA.
///
/// The names and content kinds are the canon table's, so a pair means the
/// same thing in both: only the palette and the status differ. The four
/// canon `AcceptedFailure`s become `Required` here - the variant exists to
/// pass them - while the disabled label stays `Exempt` (WCAG exempts
/// inactive components, and no palette can make one shared role both a
/// visible outline and a readable disabled fill).
#[must_use]
pub fn high_contrast_pairs() -> Vec<ColorPair> {
    let palette = Palette::HIGH_CONTRAST;
    let selection_on_surface = composite(palette.selection, palette.surface);
    let mut pairs = text_pairs(palette, selection_on_surface, true);
    pairs.extend(non_text_pairs(palette, true));
    pairs
}

/// The text pairs: body, muted, on-accent, accent, selection, and the
/// exempt disabled label.
///
/// `strict` is the high-contrast variant's table: the canon's documented
/// below-AA pair is `Required` instead of an `AcceptedFailure`.
fn text_pairs(palette: Palette, selection_on_surface: Color, strict: bool) -> Vec<ColorPair> {
    vec![
        pair(
            "text on surface",
            palette.text,
            palette.surface,
            ContentKind::Text,
            PairStatus::Required,
        ),
        pair(
            "text on panel",
            palette.text,
            palette.panel,
            ContentKind::Text,
            PairStatus::Required,
        ),
        pair(
            "muted text on panel",
            palette.text_muted,
            palette.panel,
            ContentKind::Text,
            PairStatus::Required,
        ),
        pair(
            "muted text on surface",
            palette.text_muted,
            palette.surface,
            ContentKind::Text,
            if strict {
                PairStatus::Required
            } else {
                // Darkening `text_muted` enough to clear 4.5:1 re-blesses the
                // snapshot corpus, so the change is proposed, not applied.
                PairStatus::AcceptedFailure(
                    "4.40:1, 0.10 under AA; a token darkening re-blesses the corpus (proposed in ADR-0208, tracked to M284)",
                )
            },
        ),
        pair(
            "on-accent text on accent",
            palette.on_accent,
            palette.accent,
            ContentKind::Text,
            PairStatus::Required,
        ),
        pair(
            "on-accent text on accent-pressed",
            palette.on_accent,
            palette.accent_pressed,
            ContentKind::Text,
            PairStatus::Required,
        ),
        pair(
            "accent text on surface",
            palette.accent,
            palette.surface,
            ContentKind::Text,
            PairStatus::Required,
        ),
        pair(
            "text on selection",
            palette.text,
            selection_on_surface,
            ContentKind::Text,
            PairStatus::Required,
        ),
        pair(
            "disabled label on disabled fill",
            palette.text_muted,
            palette.border,
            ContentKind::Text,
            PairStatus::Exempt(
                "inactive UI components are exempt from 1.4.3 (WCAG's incidental rule)",
            ),
        ),
    ]
}

/// The non-text pairs: the accent fills and outlines that pass, and the
/// border/popup boundaries that do not in the canon (they are `Required`
/// in the high-contrast variant).
fn non_text_pairs(palette: Palette, strict: bool) -> Vec<ColorPair> {
    vec![
        pair(
            "accent fill on surface",
            palette.accent,
            palette.surface,
            ContentKind::NonText,
            PairStatus::Required,
        ),
        pair(
            "accent outline on panel",
            palette.accent,
            palette.panel,
            ContentKind::NonText,
            PairStatus::Required,
        ),
        pair(
            "light indicator on accent",
            palette.on_accent,
            palette.accent,
            ContentKind::NonText,
            PairStatus::Required,
        ),
        pair(
            "border outline on surface",
            palette.border,
            palette.surface,
            ContentKind::NonText,
            if strict {
                PairStatus::Required
            } else {
                PairStatus::AcceptedFailure(
                    "1.37:1; the only boundary of the unchecked box and the off switch; darkening `border` re-blesses the corpus (proposed in ADR-0208, tracked to M284)",
                )
            },
        ),
        pair(
            "border outline on panel",
            palette.border,
            palette.panel,
            ContentKind::NonText,
            if strict {
                PairStatus::Required
            } else {
                PairStatus::AcceptedFailure(
                    "1.48:1; the only boundary of an unfocused input; darkening `border` re-blesses the corpus (proposed in ADR-0208, tracked to M284)",
                )
            },
        ),
        pair(
            "menu surface on window surface",
            palette.panel,
            palette.surface,
            ContentKind::NonText,
            if strict {
                PairStatus::Required
            } else {
                PairStatus::AcceptedFailure(
                    "1.08:1; the popup menu paints no outline; an outline token is proposed in ADR-0208, tracked to M284",
                )
            },
        ),
    ]
}

/// Audits every pair: one verdict per pair, in table order.
#[must_use]
pub fn audit(pairs: &[ColorPair]) -> Vec<PairVerdict> {
    pairs
        .iter()
        .map(|pair| PairVerdict {
            pair: *pair,
            ratio: contrast_ratio(pair.foreground, pair.background),
        })
        .collect()
}

/// The `Required` pairs that miss their minimum: the G25 failure set,
/// empty when the gate is green.
#[must_use]
pub fn required_failures(pairs: &[ColorPair]) -> Vec<PairVerdict> {
    audit(pairs)
        .into_iter()
        .filter(PairVerdict::is_required_failure)
        .collect()
}

/// One WCAG 2.2 AA criterion the toolkit maps.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Criterion {
    /// 1.4.3 Contrast (Minimum): text and images of text, 4.5:1.
    ContrastText,
    /// 1.4.11 Non-text Contrast: component boundaries and states, 3:1.
    ContrastNonText,
    /// 2.4.7 Focus Visible: the keyboard focus indicator is visible.
    FocusVisible,
    /// 2.4.11 Focus Not Obscured (Minimum): the focused component is not
    /// entirely hidden.
    FocusNotObscured,
    /// 2.5.8 Target Size (Minimum): pointer targets are at least 24×24.
    TargetSize,
    /// 1.4.10 Reflow: content re-wraps at 320 CSS px without two-dimensional
    /// scrolling (data tables excepted).
    Reflow,
    /// 1.4.12 Text Spacing: content survives user text-spacing overrides.
    TextSpacing,
    /// 2.1.1 Keyboard: all functionality is keyboard-operable.
    Keyboard,
    /// 4.1.2 Name, Role, Value.
    NameRoleValue,
}

impl Criterion {
    /// Every mapped criterion, in matrix column order.
    pub const ALL: [Self; 9] = [
        Self::ContrastText,
        Self::ContrastNonText,
        Self::FocusVisible,
        Self::FocusNotObscured,
        Self::TargetSize,
        Self::Reflow,
        Self::TextSpacing,
        Self::Keyboard,
        Self::NameRoleValue,
    ];

    /// How many criteria the matrix maps.
    pub const COUNT: usize = Self::ALL.len();

    /// The WCAG success-criterion number.
    #[must_use]
    pub const fn id(self) -> &'static str {
        match self {
            Self::ContrastText => "1.4.3",
            Self::ContrastNonText => "1.4.11",
            Self::FocusVisible => "2.4.7",
            Self::FocusNotObscured => "2.4.11",
            Self::TargetSize => "2.5.8",
            Self::Reflow => "1.4.10",
            Self::TextSpacing => "1.4.12",
            Self::Keyboard => "2.1.1",
            Self::NameRoleValue => "4.1.2",
        }
    }

    /// The criterion's short title.
    #[must_use]
    pub const fn title(self) -> &'static str {
        match self {
            Self::ContrastText => "Contrast (Minimum)",
            Self::ContrastNonText => "Non-text Contrast",
            Self::FocusVisible => "Focus Visible",
            Self::FocusNotObscured => "Focus Not Obscured (Minimum)",
            Self::TargetSize => "Target Size (Minimum)",
            Self::Reflow => "Reflow",
            Self::TextSpacing => "Text Spacing",
            Self::Keyboard => "Keyboard",
            Self::NameRoleValue => "Name, Role, Value",
        }
    }

    /// The column index in [`WidgetRow::verdicts`].
    #[must_use]
    pub const fn index(self) -> usize {
        match self {
            Self::ContrastText => 0,
            Self::ContrastNonText => 1,
            Self::FocusVisible => 2,
            Self::FocusNotObscured => 3,
            Self::TargetSize => 4,
            Self::Reflow => 5,
            Self::TextSpacing => 6,
            Self::Keyboard => 7,
            Self::NameRoleValue => 8,
        }
    }
}

/// One cell's verdict.
///
/// The vocabulary is closed: `Pass`, `Fail(reason)`,
/// `NotApplicable(reason)`, and `Unverified(reason)` — the honest fourth,
/// for a criterion that needs a live assistive technology or a manual
/// audit. A reason is never empty and `Pass` carries none.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    /// The criterion is met, with evidence recorded in the doc.
    Pass,
    /// The criterion is not met; the reason says what fails.
    Fail(&'static str),
    /// The criterion does not apply; the reason says why.
    NotApplicable(&'static str),
    /// The toolkit cannot judge the criterion headlessly; the reason says
    /// what evidence is missing.
    Unverified(&'static str),
}

impl Verdict {
    /// The verdict's one-letter code (`P`, `F`, `N`, `U`), for the matrix.
    #[must_use]
    pub const fn code(self) -> &'static str {
        match self {
            Self::Pass => "P",
            Self::Fail(_) => "F",
            Self::NotApplicable(_) => "N",
            Self::Unverified(_) => "U",
        }
    }

    /// The verdict's reason: `None` for a pass, a non-empty argument for
    /// every other verdict.
    #[must_use]
    pub const fn reason(self) -> Option<&'static str> {
        match self {
            Self::Pass => None,
            Self::Fail(reason) | Self::NotApplicable(reason) | Self::Unverified(reason) => {
                Some(reason)
            }
        }
    }
}

/// One element's matrix row: its registry name and one verdict per
/// [`Criterion`], in [`Criterion::ALL`] order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WidgetRow {
    /// The element name in `alacer_widgets::default_registry`.
    pub element: &'static str,
    /// One verdict per criterion.
    pub verdicts: [Verdict; Criterion::COUNT],
}

impl WidgetRow {
    /// The verdict for one criterion.
    #[must_use]
    pub fn verdict(&self, criterion: Criterion) -> Verdict {
        self.verdicts[criterion.index()]
    }
}

/// Looks a matrix row up by element name.
#[must_use]
pub fn matrix_row(element: &str) -> Option<&'static WidgetRow> {
    MATRIX.iter().find(|row| row.element == element)
}

// The matrix vocabulary: each shorthand is one verdict reused across rows.
const P: Verdict = Verdict::Pass;
const NA_NO_TEXT: Verdict = Verdict::NotApplicable("paints no text of its own");
const NA_NO_INDICATOR: Verdict = Verdict::NotApplicable("paints no non-text indicator or boundary");
const NA_NOT_FOCUSABLE: Verdict = Verdict::NotApplicable("not a focus candidate");
const NA_NO_FOCUS: Verdict =
    Verdict::NotApplicable("not a focus candidate: nothing to keep unobscured");
const NA_NOT_A_TARGET: Verdict = Verdict::NotApplicable("not a pointer target");
const NA_NO_TEXT_BLOCK: Verdict = Verdict::NotApplicable("no text block of its own");
const NA_NO_FUNCTION: Verdict = Verdict::NotApplicable("no user-operable functionality");
const NA_APP_PAINT: Verdict =
    Verdict::NotApplicable("app-owned paint: the toolkit cannot judge the content");
const NA_TABLE_2D: Verdict =
    Verdict::NotApplicable("two-dimensional data table: 1.4.10's exception");
const NA_SCROLL: Verdict =
    Verdict::NotApplicable("scroll container: content scrolls vertically by design");
const NA_DECORATION: Verdict = Verdict::NotApplicable("decoration: no name or value to expose");
const U_TEXT_SPACING: Verdict = Verdict::Unverified(
    "no user text-spacing override channel in a native toolkit; needs a manual audit",
);

/// The per-widget matrix: one row per element in
/// `alacer_widgets::default_registry`, one verdict per [`Criterion`].
///
/// The element set is the registry's own vocabulary; the G25 suite parses
/// `registry.rs` and fails when the two sets disagree, so a new element
/// cannot land without a row. A verdict is evidence-bound: `Pass` only
/// where the doc records the proof, `Unverified` where the proof needs a
/// live AT or a human, and `Fail` where the audit found a gap (the doc
/// names the tracking milestone).
pub const MATRIX: &[WidgetRow] = &[
    WidgetRow {
        element: "label",
        verdicts: [
            P,
            NA_NO_INDICATOR,
            NA_NOT_FOCUSABLE,
            NA_NO_FOCUS,
            NA_NOT_A_TARGET,
            P,
            U_TEXT_SPACING,
            NA_NO_FUNCTION,
            P,
        ],
    },
    WidgetRow {
        element: "button",
        verdicts: [
            P,
            P,
            Verdict::Fail(
                "no focus indicator is painted; the focused flag only arms keyboard activation",
            ),
            P,
            P,
            P,
            U_TEXT_SPACING,
            P,
            P,
        ],
    },
    WidgetRow {
        element: "column",
        verdicts: [
            NA_NO_TEXT,
            NA_NO_INDICATOR,
            NA_NOT_FOCUSABLE,
            NA_NO_FOCUS,
            NA_NOT_A_TARGET,
            P,
            NA_NO_TEXT_BLOCK,
            NA_NO_FUNCTION,
            P,
        ],
    },
    WidgetRow {
        element: "row",
        verdicts: [
            NA_NO_TEXT,
            NA_NO_INDICATOR,
            NA_NOT_FOCUSABLE,
            NA_NO_FOCUS,
            NA_NOT_A_TARGET,
            P,
            NA_NO_TEXT_BLOCK,
            NA_NO_FUNCTION,
            P,
        ],
    },
    WidgetRow {
        element: "spacer",
        verdicts: [
            NA_NO_TEXT,
            NA_NO_INDICATOR,
            NA_NOT_FOCUSABLE,
            NA_NO_FOCUS,
            NA_NOT_A_TARGET,
            P,
            NA_NO_TEXT_BLOCK,
            NA_NO_FUNCTION,
            NA_DECORATION,
        ],
    },
    WidgetRow {
        element: "panel",
        verdicts: [
            NA_NO_TEXT,
            NA_NO_INDICATOR,
            NA_NOT_FOCUSABLE,
            NA_NO_FOCUS,
            NA_NOT_A_TARGET,
            P,
            NA_NO_TEXT_BLOCK,
            NA_NO_FUNCTION,
            NA_DECORATION,
        ],
    },
    WidgetRow {
        element: "list",
        verdicts: [
            NA_NO_TEXT,
            NA_NO_INDICATOR,
            NA_NOT_FOCUSABLE,
            NA_NO_FOCUS,
            Verdict::NotApplicable("scroll container: the whole area is the target"),
            NA_SCROLL,
            NA_NO_TEXT_BLOCK,
            Verdict::Fail(
                "no keyboard scroll handler: scrolling is pointer, wheel and a11y action only",
            ),
            P,
        ],
    },
    WidgetRow {
        element: "checkbox",
        verdicts: [
            P,
            Verdict::Fail("the unchecked box outline is border on surface, 1.37:1"),
            P,
            P,
            P,
            P,
            U_TEXT_SPACING,
            P,
            P,
        ],
    },
    WidgetRow {
        element: "text_input",
        verdicts: [
            P,
            Verdict::Fail("the field outline is border on panel, 1.48:1"),
            P,
            P,
            P,
            P,
            U_TEXT_SPACING,
            P,
            P,
        ],
    },
    WidgetRow {
        element: "table",
        verdicts: [
            NA_NO_TEXT,
            NA_DECORATION,
            NA_NOT_FOCUSABLE,
            NA_NO_FOCUS,
            NA_NOT_A_TARGET,
            NA_TABLE_2D,
            NA_NO_TEXT_BLOCK,
            NA_NO_FUNCTION,
            P,
        ],
    },
    WidgetRow {
        element: "table_row",
        verdicts: [
            NA_NO_TEXT,
            NA_NO_INDICATOR,
            NA_NOT_FOCUSABLE,
            NA_NO_FOCUS,
            NA_NOT_A_TARGET,
            NA_TABLE_2D,
            NA_NO_TEXT_BLOCK,
            NA_NO_FUNCTION,
            P,
        ],
    },
    WidgetRow {
        element: "table_cell",
        verdicts: [
            P,
            NA_NO_INDICATOR,
            NA_NOT_FOCUSABLE,
            NA_NO_FOCUS,
            NA_NOT_A_TARGET,
            NA_TABLE_2D,
            U_TEXT_SPACING,
            NA_NO_FUNCTION,
            P,
        ],
    },
    WidgetRow {
        element: "column_header",
        verdicts: [
            P,
            NA_NO_INDICATOR,
            NA_NOT_FOCUSABLE,
            NA_NO_FOCUS,
            NA_NOT_A_TARGET,
            NA_TABLE_2D,
            U_TEXT_SPACING,
            NA_NO_FUNCTION,
            P,
        ],
    },
    WidgetRow {
        element: "slider",
        verdicts: [
            P,
            Verdict::Fail("the track rail is border on surface, 1.37:1"),
            P,
            P,
            P,
            P,
            U_TEXT_SPACING,
            P,
            P,
        ],
    },
    WidgetRow {
        element: "progress",
        verdicts: [
            P,
            Verdict::NotApplicable("the track is decorative: the reading is printed and announced"),
            NA_NOT_FOCUSABLE,
            NA_NO_FOCUS,
            NA_NOT_A_TARGET,
            P,
            U_TEXT_SPACING,
            NA_NO_FUNCTION,
            P,
        ],
    },
    WidgetRow {
        element: "meter",
        verdicts: [
            P,
            Verdict::NotApplicable("the rail is decorative: the reading is printed and announced"),
            NA_NOT_FOCUSABLE,
            NA_NO_FOCUS,
            NA_NOT_A_TARGET,
            P,
            U_TEXT_SPACING,
            NA_NO_FUNCTION,
            P,
        ],
    },
    WidgetRow {
        element: "canvas",
        verdicts: [
            NA_APP_PAINT,
            NA_APP_PAINT,
            NA_NOT_FOCUSABLE,
            NA_NO_FOCUS,
            NA_NOT_A_TARGET,
            Verdict::NotApplicable("app-owned size"),
            NA_NO_TEXT_BLOCK,
            NA_NO_FUNCTION,
            P,
        ],
    },
    WidgetRow {
        element: "radio",
        verdicts: [
            P,
            Verdict::Fail("the ring outline is border on surface, 1.37:1"),
            P,
            P,
            P,
            P,
            U_TEXT_SPACING,
            P,
            P,
        ],
    },
    WidgetRow {
        element: "radio_group",
        verdicts: [
            NA_NO_TEXT,
            NA_NO_INDICATOR,
            NA_NOT_FOCUSABLE,
            NA_NO_FOCUS,
            NA_NOT_A_TARGET,
            P,
            NA_NO_TEXT_BLOCK,
            NA_NO_FUNCTION,
            P,
        ],
    },
    WidgetRow {
        element: "link",
        verdicts: [
            P,
            P,
            P,
            P,
            Verdict::Fail("22 px tall (measured): under 24, no WCAG exception applies"),
            P,
            U_TEXT_SPACING,
            P,
            P,
        ],
    },
    WidgetRow {
        element: "heading",
        verdicts: [
            P,
            NA_NO_INDICATOR,
            NA_NOT_FOCUSABLE,
            NA_NO_FOCUS,
            NA_NOT_A_TARGET,
            P,
            U_TEXT_SPACING,
            NA_NO_FUNCTION,
            P,
        ],
    },
    WidgetRow {
        element: "tab",
        verdicts: [
            P,
            P,
            Verdict::Fail("set_focused records the flag but the paint reads no focused state"),
            P,
            Verdict::Fail("22 px tall (measured): under 24, no WCAG exception applies"),
            P,
            U_TEXT_SPACING,
            P,
            P,
        ],
    },
    WidgetRow {
        element: "tab_list",
        verdicts: [
            NA_NO_TEXT,
            NA_NO_INDICATOR,
            NA_NOT_FOCUSABLE,
            NA_NO_FOCUS,
            NA_NOT_A_TARGET,
            P,
            NA_NO_TEXT_BLOCK,
            NA_NO_FUNCTION,
            P,
        ],
    },
    WidgetRow {
        element: "spin_button",
        verdicts: [
            P,
            Verdict::Fail("the field outline is border on surface, 1.37:1"),
            P,
            P,
            Verdict::Fail("the stepper sub-targets are 18x10 (STEP_WIDTH x STEP_HEIGHT)"),
            P,
            U_TEXT_SPACING,
            P,
            P,
        ],
    },
    WidgetRow {
        element: "toolbar",
        verdicts: [
            NA_NO_TEXT,
            NA_NO_INDICATOR,
            NA_NOT_FOCUSABLE,
            NA_NO_FOCUS,
            NA_NOT_A_TARGET,
            P,
            NA_NO_TEXT_BLOCK,
            NA_NO_FUNCTION,
            P,
        ],
    },
    WidgetRow {
        element: "switch",
        verdicts: [
            P,
            Verdict::Fail(
                "the track outline is border on surface, 1.37:1; the off track is panel on surface, 1.08:1",
            ),
            P,
            P,
            P,
            P,
            U_TEXT_SPACING,
            P,
            P,
        ],
    },
    WidgetRow {
        element: "tab_panel",
        verdicts: [
            NA_NO_TEXT,
            NA_NO_INDICATOR,
            NA_NOT_FOCUSABLE,
            NA_NO_FOCUS,
            NA_NOT_A_TARGET,
            P,
            NA_NO_TEXT_BLOCK,
            NA_NO_FUNCTION,
            P,
        ],
    },
    WidgetRow {
        element: "dialog",
        verdicts: [
            NA_NO_TEXT,
            NA_NO_INDICATOR,
            NA_NOT_FOCUSABLE,
            NA_NO_FOCUS,
            NA_NOT_A_TARGET,
            P,
            NA_NO_TEXT_BLOCK,
            NA_NO_FUNCTION,
            P,
        ],
    },
    WidgetRow {
        element: "tree",
        verdicts: [
            NA_NO_TEXT,
            NA_NO_INDICATOR,
            NA_NOT_FOCUSABLE,
            NA_NO_FOCUS,
            NA_NOT_A_TARGET,
            NA_SCROLL,
            NA_NO_TEXT_BLOCK,
            NA_NO_FUNCTION,
            P,
        ],
    },
    WidgetRow {
        element: "tree_item",
        verdicts: [
            NA_NO_TEXT,
            NA_NO_INDICATOR,
            NA_NOT_FOCUSABLE,
            NA_NO_FOCUS,
            NA_NOT_A_TARGET,
            NA_SCROLL,
            NA_NO_TEXT_BLOCK,
            NA_NO_FUNCTION,
            P,
        ],
    },
    WidgetRow {
        element: "tooltip",
        verdicts: [
            NA_NO_TEXT,
            NA_NO_INDICATOR,
            NA_NOT_FOCUSABLE,
            NA_NO_FOCUS,
            NA_NOT_A_TARGET,
            P,
            NA_NO_TEXT_BLOCK,
            NA_NO_FUNCTION,
            P,
        ],
    },
    WidgetRow {
        element: "menu_bar",
        verdicts: [
            NA_NO_TEXT,
            NA_NO_INDICATOR,
            NA_NOT_FOCUSABLE,
            NA_NO_FOCUS,
            NA_NOT_A_TARGET,
            P,
            NA_NO_TEXT_BLOCK,
            NA_NO_FUNCTION,
            P,
        ],
    },
    WidgetRow {
        element: "menu",
        verdicts: [
            NA_NO_TEXT,
            Verdict::Fail("the popup surface is panel on surface, 1.08:1 with no outline"),
            NA_NOT_FOCUSABLE,
            NA_NO_FOCUS,
            NA_NOT_A_TARGET,
            P,
            NA_NO_TEXT_BLOCK,
            NA_NO_FUNCTION,
            P,
        ],
    },
    WidgetRow {
        element: "menu_item",
        verdicts: [
            P,
            P,
            Verdict::Fail("no focus indicator is painted"),
            P,
            P,
            P,
            U_TEXT_SPACING,
            P,
            P,
        ],
    },
    WidgetRow {
        element: "image",
        verdicts: [
            NA_APP_PAINT,
            NA_APP_PAINT,
            NA_NOT_FOCUSABLE,
            NA_NO_FOCUS,
            NA_NOT_A_TARGET,
            P,
            NA_NO_TEXT_BLOCK,
            NA_NO_FUNCTION,
            P,
        ],
    },
    WidgetRow {
        element: "banner",
        verdicts: [
            NA_NO_TEXT,
            NA_NO_INDICATOR,
            NA_NOT_FOCUSABLE,
            NA_NO_FOCUS,
            NA_NOT_A_TARGET,
            P,
            NA_NO_TEXT_BLOCK,
            NA_NO_FUNCTION,
            P,
        ],
    },
    WidgetRow {
        element: "navigation",
        verdicts: [
            NA_NO_TEXT,
            NA_NO_INDICATOR,
            NA_NOT_FOCUSABLE,
            NA_NO_FOCUS,
            NA_NOT_A_TARGET,
            P,
            NA_NO_TEXT_BLOCK,
            NA_NO_FUNCTION,
            P,
        ],
    },
    WidgetRow {
        element: "main",
        verdicts: [
            NA_NO_TEXT,
            NA_NO_INDICATOR,
            NA_NOT_FOCUSABLE,
            NA_NO_FOCUS,
            NA_NOT_A_TARGET,
            P,
            NA_NO_TEXT_BLOCK,
            NA_NO_FUNCTION,
            P,
        ],
    },
    WidgetRow {
        element: "content_info",
        verdicts: [
            NA_NO_TEXT,
            NA_NO_INDICATOR,
            NA_NOT_FOCUSABLE,
            NA_NO_FOCUS,
            NA_NOT_A_TARGET,
            P,
            NA_NO_TEXT_BLOCK,
            NA_NO_FUNCTION,
            P,
        ],
    },
    WidgetRow {
        element: "complementary",
        verdicts: [
            NA_NO_TEXT,
            NA_NO_INDICATOR,
            NA_NOT_FOCUSABLE,
            NA_NO_FOCUS,
            NA_NOT_A_TARGET,
            P,
            NA_NO_TEXT_BLOCK,
            NA_NO_FUNCTION,
            P,
        ],
    },
    WidgetRow {
        element: "form",
        verdicts: [
            NA_NO_TEXT,
            NA_NO_INDICATOR,
            NA_NOT_FOCUSABLE,
            NA_NO_FOCUS,
            NA_NOT_A_TARGET,
            P,
            NA_NO_TEXT_BLOCK,
            NA_NO_FUNCTION,
            P,
        ],
    },
    WidgetRow {
        element: "region",
        verdicts: [
            NA_NO_TEXT,
            NA_NO_INDICATOR,
            NA_NOT_FOCUSABLE,
            NA_NO_FOCUS,
            NA_NOT_A_TARGET,
            P,
            NA_NO_TEXT_BLOCK,
            NA_NO_FUNCTION,
            P,
        ],
    },
    WidgetRow {
        element: "search",
        verdicts: [
            NA_NO_TEXT,
            NA_NO_INDICATOR,
            NA_NOT_FOCUSABLE,
            NA_NO_FOCUS,
            NA_NOT_A_TARGET,
            P,
            NA_NO_TEXT_BLOCK,
            NA_NO_FUNCTION,
            P,
        ],
    },
];

/// One measured pointer target: an interactive widget (or one of its parts)
/// and its laid-out extent in logical pixels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TargetSize {
    /// The element name in the registry.
    pub element: &'static str,
    /// Which part of the element: `"field"` for the widget itself, a finer
    /// word for a sub-target.
    pub part: &'static str,
    /// The measured width.
    pub width: f32,
    /// The measured height.
    pub height: f32,
    /// Why an undersized target is accepted for now; `None` when it meets
    /// [`TARGET_SIZE_MINIMUM`].
    pub accepted_below_minimum: Option<&'static str>,
}

impl TargetSize {
    /// Whether both axes reach [`TARGET_SIZE_MINIMUM`].
    #[must_use]
    pub const fn meets(&self) -> bool {
        self.width >= TARGET_SIZE_MINIMUM && self.height >= TARGET_SIZE_MINIMUM
    }
}

/// The target-size audit (2.5.8): every interactive widget and every
/// discrete sub-target, measured through the headless harness.
///
/// The G25 suite re-measures the mountable entries and fails when a
/// verdict drifts; the entries that do not meet the minimum are pinned by
/// count so a new one cannot hide among them.
pub const TARGET_SIZES: &[TargetSize] = &[
    TargetSize {
        element: "button",
        part: "field",
        width: 60.0,
        height: 40.0,
        accepted_below_minimum: None,
    },
    TargetSize {
        element: "text_input",
        part: "field",
        width: 180.0,
        height: 40.0,
        accepted_below_minimum: None,
    },
    TargetSize {
        element: "checkbox",
        part: "field",
        width: 78.0,
        height: 26.0,
        accepted_below_minimum: None,
    },
    TargetSize {
        element: "slider",
        part: "field",
        width: 180.0,
        height: 40.0,
        accepted_below_minimum: None,
    },
    TargetSize {
        element: "radio",
        part: "field",
        width: 53.0,
        height: 26.0,
        accepted_below_minimum: None,
    },
    TargetSize {
        element: "link",
        part: "field",
        width: 38.0,
        height: 22.0,
        accepted_below_minimum: Some(
            "no WCAG exception applies (a standalone link is not inline text); M284 tracks the padding fix",
        ),
    },
    TargetSize {
        element: "tab",
        part: "field",
        width: 36.0,
        height: 22.0,
        accepted_below_minimum: Some(
            "no WCAG exception applies (tabs sit edge to edge); M284 tracks the padding fix",
        ),
    },
    TargetSize {
        element: "spin_button",
        part: "field",
        width: 180.0,
        height: 46.0,
        accepted_below_minimum: None,
    },
    TargetSize {
        element: "spin_button",
        part: "stepper",
        width: 18.0,
        height: 10.0,
        accepted_below_minimum: Some(
            "each stacked stepper is 18x10 with a 2 px gap; M284 tracks the enlargement",
        ),
    },
    TargetSize {
        element: "switch",
        part: "field",
        width: 77.0,
        height: 28.0,
        accepted_below_minimum: None,
    },
    TargetSize {
        element: "menu_item",
        part: "field",
        width: 64.0,
        height: 36.0,
        accepted_below_minimum: None,
    },
];
