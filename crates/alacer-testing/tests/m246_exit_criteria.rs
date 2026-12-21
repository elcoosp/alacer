#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]
//! M246 exit criteria (§5, ADR-0202): locale-aware numerics and dates.
//!
//! Pins the format table the milestone names (en-US, fr-FR, ar), the negative
//! and zero forms, the a11y value words the value widgets announce, and the
//! date seam's date-only and date+time helpers.

use alacer_core::l10n::{
    Locale, current_locale, format_number, install_decimal_formatting, set_locale,
};
use alacer_core::widget::{Role, Widget};
use alacer_testing::TestHarness;
use alacer_text::l10n::{IcuDecimalFormatting, format_date, format_date_time};
use alacer_widgets::{BoxedWidget as _, Column, Meter, SpinButton};
use std::rc::Rc;

/// Installs the ICU decimal seam on this test thread (the thread-local seam
/// is per-thread, so every test that formats a number installs its own).
fn install_icu() {
    install_decimal_formatting(Rc::new(IcuDecimalFormatting));
}

/// The number `value` as `tag` writes it.
fn number(tag: &str, value: f64) -> String {
    format_number(&Locale::parse(tag).unwrap(), value)
}

#[test]
fn the_current_locale_defaults_to_english() {
    assert_eq!(current_locale(), Locale::default());
    set_locale(Locale::parse("fr-FR").unwrap());
    assert_eq!(current_locale().as_str(), "fr-fr");
}

#[test]
fn the_format_table_per_locale() {
    install_icu();
    // en-US: comma groups, period decimals.
    assert_eq!(number("en-US", 1234.5), "1,234.5");
    // fr-FR: narrow no-break space groups, comma decimals.
    assert_eq!(number("fr-FR", 1234.5), "1\u{202f}234,5");
    // ar-EG: Arabic-Indic digits, Arabic thousands and decimal separators.
    assert_eq!(
        number("ar-EG", 1234.5),
        "\u{661}\u{66c}\u{662}\u{663}\u{664}\u{66b}\u{665}"
    );
    // bare ar resolves to Latin digits in this ICU build (documented).
    assert_eq!(number("ar", 1234.5), "1,234.5");
}

#[test]
fn negative_and_zero_format_per_locale() {
    install_icu();
    assert_eq!(number("en-US", -1234.5), "-1,234.5");
    assert_eq!(number("en-US", 0.0), "0");
    assert_eq!(number("fr-FR", -1234.5), "-1\u{202f}234,5");
    assert_eq!(number("fr-FR", 0.0), "0");
    assert_eq!(number("ar-EG", 0.0), "\u{660}");
}

#[test]
fn the_value_widgets_announce_the_localized_word() {
    let _guard = alacer_core::flux::batch_test_lock();
    set_locale(Locale::parse("fr-FR").unwrap());
    let mut harness = TestHarness::new(360.0, 240.0);
    let root = harness.mount(Column::new().gap(6.0).boxed());
    let _ = harness.add_child(
        root,
        SpinButton::new("Quantity", 0.0, 2000.0)
            .value(1234.0)
            .boxed(),
    );
    let _ = harness.add_child(
        root,
        Meter::new("Disk usage", 0.0, 2000.0).value(1234.0).boxed(),
    );
    harness.settle();

    let spin = harness.expect_a11y(Role::SpinButton, "Quantity");
    assert_eq!(
        spin.value.as_deref(),
        Some("1\u{202f}234"),
        "the AT reads the fr-FR grouped number"
    );
    assert_eq!(
        spin.numeric_value,
        Some(1234.0),
        "the underlying value stays the numeric type"
    );

    let meter = harness.expect_a11y(Role::Meter, "Disk usage");
    assert_eq!(
        meter.value.as_deref(),
        Some("1\u{202f}234"),
        "the meter's spoken reading is localized too"
    );
    assert_eq!(meter.numeric_value, Some(1234.0));

    // The widget's own contract agrees with the tree.
    let field = SpinButton::new("Quantity", 0.0, 2000.0).value(1234.0);
    assert_eq!(Widget::value(&field).as_deref(), Some("1\u{202f}234"));
    let reading = Meter::new("Disk usage", 0.0, 2000.0).value(1234.0);
    assert_eq!(Widget::value(&reading).as_deref(), Some("1\u{202f}234"));
}

#[test]
fn arabic_digits_reach_the_a11y_word() {
    let _guard = alacer_core::flux::batch_test_lock();
    set_locale(Locale::parse("ar-EG").unwrap());
    let mut harness = TestHarness::new(320.0, 160.0);
    let root = harness.mount(Column::new().boxed());
    let _ = harness.add_child(
        root,
        Meter::new("Disk usage", 0.0, 100.0).value(42.0).boxed(),
    );
    harness.settle();
    let meter = harness.expect_a11y(Role::Meter, "Disk usage");
    assert_eq!(
        meter.value.as_deref(),
        Some("\u{664}\u{662}"),
        "ar-EG writes Arabic-Indic digits"
    );
    assert_eq!(meter.numeric_value, Some(42.0));
}

#[test]
fn the_unformatted_path_stays_available() {
    // A fresh thread has no seam: the documented no-ICU fallback is the
    // plain shortest round-trip decimal, never an empty word. (A thread is
    // spawned because the seam is thread-local and the harness installs one
    // on the test's own thread in the a11y cases.)
    let (installed, french, negative_zero) = std::thread::spawn(|| {
        (
            alacer_core::l10n::decimal_formatting_installed(),
            number("fr-FR", 1234.5),
            number("ar-EG", -0.0),
        )
    })
    .join()
    .unwrap();
    assert!(!installed);
    assert_eq!(french, "1234.5");
    assert_eq!(negative_zero, "-0");
}

#[test]
fn the_date_seam_formats_a_known_instant_per_locale() {
    // 2024-03-15, 14:30, the same instant for every locale.
    let english = Locale::parse("en-US").unwrap();
    assert_eq!(
        format_date(&english, 2024, 3, 15).as_deref(),
        Some("Mar 15, 2024")
    );
    assert_eq!(
        format_date_time(&english, 2024, 3, 15, 14, 30).as_deref(),
        Some("Mar 15, 2024, 2:30\u{202f}PM")
    );

    let french = Locale::parse("fr-FR").unwrap();
    assert_eq!(
        format_date(&french, 2024, 3, 15).as_deref(),
        Some("15 mars 2024")
    );
    assert_eq!(
        format_date_time(&french, 2024, 3, 15, 14, 30).as_deref(),
        Some("15 mars 2024, 14:30")
    );

    // ar-EG writes Arabic-Indic digits and its own date separators.
    let arabic = Locale::parse("ar-EG").unwrap();
    assert_eq!(
        format_date(&arabic, 2024, 3, 15).as_deref(),
        Some("\u{661}\u{665}\u{200f}/\u{660}\u{663}\u{200f}/\u{662}\u{660}\u{662}\u{664}")
    );

    // A well-formed but unknown tag resolves to ICU's root locale, whose
    // pattern is still a date (never a panic, never an empty word); an
    // invalid date declines.
    let unknown = Locale::parse("zz").unwrap();
    let root = format_date(&unknown, 2024, 3, 15).expect("root has date data");
    assert!(root.contains("2024"), "got {root:?}");
    assert_eq!(format_date(&english, 2024, 2, 30), None);
}
