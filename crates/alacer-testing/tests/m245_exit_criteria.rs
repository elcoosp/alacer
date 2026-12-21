#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]
//! M245 exit criteria (§5, ADR-0200): the localization seam.
//!
//! Pins the four contracts the milestone names: the locale fallback chain
//! (`fr-CA → fr → en`), CLDR plural categories for English, French, Arabic
//! and Japanese, the named miss a missing message answers, and argument
//! interpolation (text and number) through the minimal template grammar.
//!
//! The plural cases install the ICU-backed seam the assembly sites install
//! (`alacer_text::l10n::IcuPluralRules`); the catalog cases need no seam.

use alacer_core::l10n::{
    Arguments, Locale, MessageCatalog, PluralCategory, PluralRules as _, install_plural_rules,
};
use alacer_text::l10n::IcuPluralRules;
use std::rc::Rc;

/// Installs the ICU plural rules on this test thread (the thread-local seam
/// is per-thread, so every test that formats a plural installs its own).
fn install_icu() {
    install_plural_rules(Rc::new(IcuPluralRules));
}

/// The category ICU answers for `tag` at `count`.
fn category(tag: &str, count: f64) -> PluralCategory {
    IcuPluralRules.category(&Locale::parse(tag).unwrap(), count)
}

#[test]
fn locale_fallback_chain_is_fr_ca_then_fr_then_en() {
    let locale = Locale::parse("fr-CA").unwrap();
    let chain: Vec<String> = locale
        .fallback_chain()
        .iter()
        .map(ToString::to_string)
        .collect();
    assert_eq!(chain, ["fr-ca", "fr", "en"]);

    // The chain is the lookup's order: a catalog with only `fr` answers a
    // `fr-CA` reader, and one with only `en` answers the rest.
    let catalog = MessageCatalog::new()
        .with("greeting", Locale::parse("fr").unwrap(), "Bonjour")
        .with("greeting", Locale::parse("en").unwrap(), "Hello");
    let french = catalog.format(&locale, "greeting", &Arguments::new());
    assert_eq!(french.text(), "Bonjour");

    let german = catalog.format(
        &Locale::parse("de-DE").unwrap(),
        "greeting",
        &Arguments::new(),
    );
    assert_eq!(german.text(), "Hello", "de → en, the chain's tail");
}

#[test]
fn plural_categories_match_cldr_for_en_fr_ar_ja() {
    install_icu();

    // English: one at 1, other everywhere else.
    assert_eq!(category("en", 1.0), PluralCategory::One);
    assert_eq!(category("en", 0.0), PluralCategory::Other);
    assert_eq!(category("en", 2.0), PluralCategory::Other);

    // French: one at 0 and 1, other from 2.
    assert_eq!(category("fr", 0.0), PluralCategory::One);
    assert_eq!(category("fr", 1.0), PluralCategory::One);
    assert_eq!(category("fr", 2.0), PluralCategory::Other);

    // Arabic carries all six: zero 0, one 1, two 2, few 3, many 11, other 100.
    assert_eq!(category("ar", 0.0), PluralCategory::Zero);
    assert_eq!(category("ar", 1.0), PluralCategory::One);
    assert_eq!(category("ar", 2.0), PluralCategory::Two);
    assert_eq!(category("ar", 3.0), PluralCategory::Few);
    assert_eq!(category("ar", 11.0), PluralCategory::Many);
    assert_eq!(category("ar", 100.0), PluralCategory::Other);

    // Japanese has no plural distinction: everything is other.
    for count in [0.0, 1.0, 2.0, 3.0, 11.0, 100.0] {
        assert_eq!(category("ja", count), PluralCategory::Other, "ja {count}");
    }
}

#[test]
fn missing_message_is_a_named_miss_never_empty() {
    let catalog = MessageCatalog::new();
    let message = catalog.format(&Locale::parse("fr").unwrap(), "nope", &Arguments::new());
    assert!(message.is_miss());
    assert!(
        !message.text().is_empty(),
        "a miss is never the empty string"
    );
    assert!(message.text().contains("nope"), "the miss names the id");
    let miss = message.miss().unwrap();
    assert_eq!(miss.id, "nope");
    assert_eq!(miss.locale.as_str(), "fr");
}

#[test]
fn arguments_interpolate_text_and_numbers() {
    let catalog = MessageCatalog::new().with(
        "score",
        Locale::parse("en").unwrap(),
        "{name} scored {points} points",
    );
    let whole = catalog.format(
        &Locale::parse("en").unwrap(),
        "score",
        &Arguments::new().text("name", "Ada").number("points", 3.0),
    );
    assert_eq!(whole.text(), "Ada scored 3 points");

    let fractional = catalog.format(
        &Locale::parse("en").unwrap(),
        "score",
        &Arguments::new().text("name", "Ada").number("points", 2.5),
    );
    assert_eq!(fractional.text(), "Ada scored 2.5 points");
}

#[test]
fn plural_messages_render_by_locale() {
    install_icu();
    let catalog = MessageCatalog::new()
        .with(
            "items",
            Locale::parse("en").unwrap(),
            "{count, plural, one {# item} other {# items}}",
        )
        .with(
            "items",
            Locale::parse("fr").unwrap(),
            "{count, plural, one {# article} other {# articles}}",
        )
        .with(
            "items",
            Locale::parse("ar").unwrap(),
            "{count, plural, zero {no items} one {# item} two {# pair} few {# few} many {# many} other {# items}}",
        );

    let english = catalog.format(
        &Locale::parse("en").unwrap(),
        "items",
        &Arguments::new().number("count", 1.0),
    );
    assert_eq!(english.text(), "1 item");

    // fr-CA resolves French rules through the chain.
    let french = catalog.format(
        &Locale::parse("fr-CA").unwrap(),
        "items",
        &Arguments::new().number("count", 0.0),
    );
    assert_eq!(french.text(), "0 article");

    let arabic_zero = catalog.format(
        &Locale::parse("ar").unwrap(),
        "items",
        &Arguments::new().number("count", 0.0),
    );
    assert_eq!(arabic_zero.text(), "no items");
    let arabic_two = catalog.format(
        &Locale::parse("ar").unwrap(),
        "items",
        &Arguments::new().number("count", 2.0),
    );
    assert_eq!(arabic_two.text(), "2 pair");
}

#[test]
fn exact_selectors_win_over_the_category() {
    install_icu();
    let catalog = MessageCatalog::new().with(
        "items",
        Locale::parse("en").unwrap(),
        "{count, plural, =0 {none} one {# item} other {# items}}",
    );
    let none = catalog.format(
        &Locale::parse("en").unwrap(),
        "items",
        &Arguments::new().number("count", 0.0),
    );
    assert_eq!(none.text(), "none");
}
