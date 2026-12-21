#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]
//! M277 exit-criteria integration tests (ADR-0220): theme token export and
//! the contrast audit in the theme API.
//!
//! Four claims, each executable:
//!
//! - **the JSON export parses and round-trips every token** - the stable
//!   `alacer.theme-tokens` v1 document is valid JSON and every color, scale
//!   and typography value compares equal to the Rust token it came from;
//! - **the CSS export has one declaration per token** - the `--alacer-*`
//!   vocabulary is exactly the token set, each name declared once, with the
//!   documented units;
//! - **the contrast API agrees with the M280 helper** - `ThemeTokens::contrast`
//!   and `alacer_testing::wcag::contrast_ratio` measure the same ratio on
//!   every canonical pair, in the canon and high-contrast tables;
//! - **a low-contrast palette is refused** - a constructed washed-out
//!   palette fails the audit, while the high-contrast variant passes it.

use alacer_core::color::Color;
use alacer_core::theme::{Palette, ThemeTokens};
use alacer_testing::wcag::{canonical_pairs, contrast_ratio, high_contrast_pairs};
use serde_json::Value;

/// The three shipped token sets: canon, compact, high contrast.
fn shipped() -> [ThemeTokens; 3] {
    [
        ThemeTokens::COMFORTABLE,
        ThemeTokens::COMPACT,
        ThemeTokens::HIGH_CONTRAST,
    ]
}

/// Parses the export's hex rule: `#RRGGBB` is opaque, `#RRGGBBAA` carries
/// the alpha.
fn parse_hex(text: &str) -> Color {
    let digits = text.strip_prefix('#').expect("a hex color starts with #");
    let channel = |index: usize| {
        u8::from_str_radix(&digits[index..index + 2], 16).expect("two hex digits per channel")
    };
    match digits.len() {
        6 => Color::rgb(channel(0), channel(2), channel(4)),
        8 => Color::new(channel(0), channel(2), channel(4), channel(6)),
        other => panic!("a hex color has 6 or 8 digits, not {other}"),
    }
}

/// Asserts a JSON number is the Rust token within the export's precision.
fn assert_number(value: &Value, expected: f32, name: &str) {
    let parsed = value
        .as_f64()
        .unwrap_or_else(|| panic!("{name} is a number"));
    assert!(
        (parsed - f64::from(expected)).abs() < 1e-6,
        "{name}: exported {parsed}, token {expected}"
    );
}

/// The JSON document is valid and every token in it equals the Rust value.
#[test]
fn the_json_export_round_trips_every_token() {
    for tokens in shipped() {
        let json: Value =
            serde_json::from_str(&tokens.to_json()).expect("the export is valid JSON");
        assert_eq!(json["schema"], "alacer.theme-tokens");
        assert_eq!(json["version"], 1);
        let density = match tokens.density {
            alacer_core::theme::Density::Comfortable => "comfortable",
            alacer_core::theme::Density::Compact => "compact",
        };
        assert_eq!(json["density"], density);

        let colors = [
            ("surface", tokens.color.surface),
            ("panel", tokens.color.panel),
            ("accent", tokens.color.accent),
            ("accent_pressed", tokens.color.accent_pressed),
            ("selection", tokens.color.selection),
            ("text", tokens.color.text),
            ("text_muted", tokens.color.text_muted),
            ("border", tokens.color.border),
            ("on_accent", tokens.color.on_accent),
        ];
        for (name, expected) in colors {
            let exported = json["color"][name]
                .as_str()
                .unwrap_or_else(|| panic!("color.{name} is a string"));
            assert_eq!(parse_hex(exported), expected, "color.{name}");
        }

        let spacing = [
            ("xs", tokens.spacing.xs),
            ("sm", tokens.spacing.sm),
            ("md", tokens.spacing.md),
            ("lg", tokens.spacing.lg),
            ("xl", tokens.spacing.xl),
        ];
        for (name, expected) in spacing {
            assert_number(&json["spacing_px"][name], expected, name);
        }

        let radius = [
            ("sm", tokens.radius.sm),
            ("md", tokens.radius.md),
            ("lg", tokens.radius.lg),
            ("pill", tokens.radius.pill),
        ];
        for (name, expected) in radius {
            assert_number(&json["radius_px"][name], expected, name);
        }

        assert_number(
            &json["typography"]["body_px"],
            tokens.typography.body,
            "body",
        );
        assert_number(
            &json["typography"]["line_height"],
            tokens.typography.line_height,
            "line_height",
        );
    }
}

/// The CSS sheet declares every token exactly once, with the documented
/// units, and nothing else.
#[test]
fn the_css_export_has_one_declaration_per_token() {
    let tokens = ThemeTokens::COMFORTABLE;
    let css = tokens.to_css();

    let expected = [
        "color-surface",
        "color-panel",
        "color-accent",
        "color-accent-pressed",
        "color-selection",
        "color-text",
        "color-text-muted",
        "color-border",
        "color-on-accent",
        "spacing-xs",
        "spacing-sm",
        "spacing-md",
        "spacing-lg",
        "spacing-xl",
        "radius-sm",
        "radius-md",
        "radius-lg",
        "radius-pill",
        "typography-body",
        "typography-line-height",
        "density",
    ];

    let declared: Vec<&str> = css
        .lines()
        .filter_map(|line| line.trim().strip_prefix("--alacer-"))
        .map(|rest| rest.split(':').next().expect("a declaration has a colon"))
        .collect();

    assert_eq!(
        declared.len(),
        expected.len(),
        "one declaration per token: {declared:?}"
    );
    let mut unique = declared.clone();
    unique.sort_unstable();
    unique.dedup();
    assert_eq!(unique.len(), declared.len(), "no token is declared twice");
    for name in expected {
        assert_eq!(
            declared
                .iter()
                .filter(|declared| **declared == name)
                .count(),
            1,
            "--alacer-{name} is declared exactly once"
        );
    }

    assert!(css.contains("--alacer-color-surface: #F5F6F8;"));
    assert!(css.contains("--alacer-color-selection: #2563EB40;"));
    assert!(css.contains("--alacer-spacing-md: 8px;"));
    assert!(css.contains("--alacer-radius-pill: 999px;"));
    assert!(css.contains("--alacer-typography-body: 16px;"));
    assert!(css.contains("--alacer-typography-line-height: 1.25;"));
    assert!(css.contains("--alacer-density: comfortable;"));
}

/// The theme API and the M280 helper measure the same ratio on every pair,
/// in both the canon and the high-contrast tables.
#[test]
fn the_theme_contrast_api_agrees_with_the_m280_helper() {
    let mut checked = 0;
    for pair in canonical_pairs().into_iter().chain(high_contrast_pairs()) {
        let theme = ThemeTokens::contrast((pair.foreground, pair.background));
        let helper = contrast_ratio(pair.foreground, pair.background);
        assert!(
            (f64::from(theme) - helper).abs() < 1e-4,
            "{}: theme {theme}, helper {helper}",
            pair.name
        );
        checked += 1;
    }
    assert!(checked >= 30, "both tables were measured ({checked} pairs)");
}

/// A washed-out palette is refused: the audit names the pairs, and
/// `assert_aa` is the error.
#[test]
fn a_low_contrast_palette_is_refused_by_the_audit() {
    let wash = Color::rgb(250, 250, 250);
    let low = ThemeTokens {
        color: Palette {
            surface: wash,
            panel: wash,
            accent: wash,
            accent_pressed: wash,
            selection: wash,
            text: wash,
            text_muted: wash,
            border: wash,
            on_accent: wash,
        },
        ..ThemeTokens::COMFORTABLE
    };

    let failures = low.audit();
    assert!(!failures.is_empty(), "a washed-out palette cannot pass");
    assert!(
        failures.iter().any(|(name, ..)| *name == "text on surface"),
        "the audit names the body-text pair: {failures:?}"
    );
    assert!(low.assert_aa().is_err(), "assert_aa refuses the palette");
}

/// The high-contrast variant passes the theme audit, and the canon's
/// failing set is exactly the four pairs ADR-0208 documented.
#[test]
fn the_shipped_palettes_audit_as_documented() {
    assert!(
        ThemeTokens::HIGH_CONTRAST.assert_aa().is_ok(),
        "the high-contrast variant clears every required pair"
    );

    let mut canon: Vec<&str> = ThemeTokens::COMFORTABLE
        .audit()
        .into_iter()
        .map(|(name, ..)| name)
        .collect();
    canon.sort_unstable();
    assert_eq!(
        canon,
        vec![
            "border outline on panel",
            "border outline on surface",
            "menu surface on window surface",
            "muted text on surface",
        ],
        "the canon's below-AA set is the documented four"
    );
}
