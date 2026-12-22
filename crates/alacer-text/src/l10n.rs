//! The ICU-backed plural rules for the localization seam (M245, ADR-0200).
//!
//! `alacer-core::l10n` owns the vocabulary and the thread-local seam; this
//! module is the adapter the assembly site installs:
//!
//! ```text
//! alacer_core::l10n::install_plural_rules(std::rc::Rc::new(IcuPluralRules));
//! ```
//!
//! [`IcuPluralRules`] asks ICU4X's CLDR data (`icu_plurals`) for the cardinal
//! category of a count. It resolves the locale through the seam's fallback
//! chain, so `fr-CA` answers with French rules even when ICU has no
//! region-specific rule for it, and a tag no ICU locale can parse answers
//! [`PluralCategory::Other`] (the category every language has) rather than
//! refusing.
//!
//! The same release train carries the numeric and date adapters (M246,
//! ADR-0202): [`IcuDecimalFormatting`] is the [`DecimalFormatting`] seam
//! (locale digits, grouping and decimal separators over `icu_decimal`), and
//! [`format_date`] / [`format_date_time`] are the date seam's first helpers
//! over `icu_datetime` (no widget consumes them yet; M294+'s i18n recipes
//! will). Every adapter resolves the locale through the same fallback chain
//! and answers an honest absence when ICU has no data.

use alacer_core::l10n::{DecimalFormatting, Locale, PluralCategory, PluralRules};
use icu_datetime::DateTimeFormatter;
use icu_datetime::fieldsets;
use icu_datetime::input::{Date, DateTime, Time};
use icu_decimal::DecimalFormatter;
use icu_decimal::input::Decimal;
use icu_decimal::options::{DecimalFormatterOptions, GroupingStrategy};
use icu_decimal::preferences::DecimalFormatterPreferences;
use icu_locale_core::Locale as IcuLocale;
use icu_plurals::PluralCategory as IcuPluralCategory;
use icu_plurals::PluralRules as IcuRules;
use icu_plurals::PluralRulesPreferences;

/// The ICU4X-backed [`PluralRules`] implementation.
///
/// A unit type: the compiled CLDR data is static, and each query constructs
/// the locale's rules (the seam is called at message-format time, not per
/// frame).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct IcuPluralRules;

/// How many resolved locale rule sets the cache keeps (M261): one entry per
/// distinct locale tag a message formats in, oldest evicted past the cap.
const MAX_CACHED_RULES: usize = 8;

thread_local! {
    /// The resolved cardinal rules per ICU locale tag (M261, ADR-0260):
    /// constructing the payload per query allocated; a warm frame reuses it.
    /// Bounded to [`MAX_CACHED_RULES`] entries, oldest evicted.
    static RULES_CACHE: std::cell::RefCell<Vec<(String, std::rc::Rc<IcuRules>)>> =
        const { std::cell::RefCell::new(Vec::new()) };
    /// The decimal text the plural operands parse from (M261): one reused
    /// buffer instead of a fresh `String` per query.
    static DECIMAL_TEXT: std::cell::RefCell<String> =
        const { std::cell::RefCell::new(String::new()) };
}

/// The cached cardinal rules for `tag`, resolving and caching them on a miss.
fn cached_rules(tag: &str) -> Option<std::rc::Rc<IcuRules>> {
    let hit = RULES_CACHE.with_borrow(|cache| {
        cache
            .iter()
            .find(|(key, _)| key == tag)
            .map(|(_, rules)| rules.clone())
    });
    if hit.is_some() {
        return hit;
    }
    let icu_locale = IcuLocale::try_from_str(tag).ok()?;
    let rules = IcuRules::try_new_cardinal(PluralRulesPreferences::from(icu_locale)).ok()?;
    RULES_CACHE.with_borrow_mut(|cache| {
        if cache.len() >= MAX_CACHED_RULES {
            cache.remove(0);
        }
        cache.push((tag.to_string(), std::rc::Rc::new(rules)));
        cache.last().map(|(_, rules)| std::rc::Rc::clone(rules))
    })
}

/// The plural operands for `count`, parsed from a reused decimal buffer.
fn operands_for(count: f64) -> Option<icu_plurals::PluralOperands> {
    DECIMAL_TEXT.with_borrow_mut(|text| {
        use std::fmt::Write as _;
        text.clear();
        write!(text, "{count}").ok()?;
        let decimal = text.parse::<fixed_decimal::Decimal>().ok()?;
        Some(icu_plurals::PluralOperands::from(&decimal))
    })
}

impl IcuPluralRules {
    /// The cardinal rules for the first locale on the chain ICU recognizes.
    ///
    /// The chain is walked as borrowed tag slices (never
    /// `Locale::fallback_chain`'s vector) and each resolved tag is cached.
    fn rules_for(locale: &Locale) -> Option<std::rc::Rc<IcuRules>> {
        let mut candidate = locale.as_str();
        loop {
            if let Some(rules) = cached_rules(candidate) {
                return Some(rules);
            }
            match candidate.rfind('-') {
                Some(index) => candidate = &candidate[..index],
                None => break,
            }
        }
        if candidate == alacer_core::l10n::DEFAULT_LOCALE {
            None
        } else {
            cached_rules(alacer_core::l10n::DEFAULT_LOCALE)
        }
    }
}

impl PluralRules for IcuPluralRules {
    fn category(&self, locale: &Locale, count: f64) -> PluralCategory {
        let Some(rules) = Self::rules_for(locale) else {
            return PluralCategory::Other;
        };
        // The plural operands come from the decimal form: a non-finite or
        // unparsable count has no operands and falls to `other` (the
        // fail-safe the CLDR data names).
        let Some(operands) = operands_for(count) else {
            return PluralCategory::Other;
        };
        match rules.category_for(operands) {
            IcuPluralCategory::Zero => PluralCategory::Zero,
            IcuPluralCategory::One => PluralCategory::One,
            IcuPluralCategory::Two => PluralCategory::Two,
            IcuPluralCategory::Few => PluralCategory::Few,
            IcuPluralCategory::Many => PluralCategory::Many,
            IcuPluralCategory::Other => PluralCategory::Other,
        }
    }
}

/// The ICU4X-backed [`DecimalFormatting`] implementation (M246, ADR-0202).
///
/// A unit type, like [`IcuPluralRules`]: the compiled CLDR data is static, and
/// each query constructs the locale's formatter (the seam is called at
/// value-word time, not per frame). The formatter is the locale's default
/// numbering system, so `ar-EG` writes Arabic-Indic digits, `fr-FR` a narrow
/// no-break space before the grouping and a comma before the fraction, and
/// `en-US` a comma and a period. Grouping is ICU's `Auto` strategy: the
/// locale's own preference, not a forced separator.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct IcuDecimalFormatting;

impl IcuDecimalFormatting {
    /// The decimal formatter for the first locale on the chain ICU
    /// recognizes.
    fn formatter_for(locale: &Locale) -> Option<DecimalFormatter> {
        for candidate in locale.fallback_chain() {
            let Ok(icu_locale) = IcuLocale::try_from_str(candidate.as_str()) else {
                continue;
            };
            let options = DecimalFormatterOptions::from(GroupingStrategy::Auto);
            if let Ok(formatter) =
                DecimalFormatter::try_new(DecimalFormatterPreferences::from(icu_locale), options)
            {
                return Some(formatter);
            }
        }
        None
    }
}

impl DecimalFormatting for IcuDecimalFormatting {
    fn format(&self, locale: &Locale, value: f64) -> Option<String> {
        let formatter = Self::formatter_for(locale)?;
        // The decimal comes from the shortest round-trip text, exactly as the
        // plural adapter builds its operands: `3.0` is `3`, not `3.000`.
        let decimal = value.to_string().parse::<Decimal>().ok()?;
        Some(formatter.format_to_string(&decimal))
    }
}

/// The ICU locale for the first tag on `locale`'s fallback chain ICU parses.
fn icu_locale(locale: &Locale) -> Option<IcuLocale> {
    locale
        .fallback_chain()
        .into_iter()
        .find_map(|candidate| IcuLocale::try_from_str(candidate.as_str()).ok())
}

/// Formats a calendar date for `locale` with `icu_datetime`'s medium
/// year-month-day skeleton (`Mar 15, 2024` in `en-US`).
///
/// This is the date seam's first helper (M246, ADR-0202): the text crate owns
/// the ICU adapter, and no widget consumes it yet. The calendar is the
/// locale's own preference (ICU derives it from the tag), so a locale whose
/// default calendar is not Gregorian formats the ISO instant in that calendar.
///
/// Answers `None` when no locale on the chain parses, when ICU has no
/// datetime data for it, or when the date is not a valid ISO date (month
/// outside `1..=12`, day outside the month). A well-formed tag ICU does not
/// know resolves to ICU's root locale, which still formats its generic
/// pattern.
#[must_use]
pub fn format_date(locale: &Locale, year: i32, month: u8, day: u8) -> Option<String> {
    let locale = icu_locale(locale)?;
    let date = Date::try_new_iso(year, month, day).ok()?;
    let formatter = DateTimeFormatter::try_new(locale.into(), fieldsets::YMD::medium()).ok()?;
    Some(formatter.format(&date).to_string())
}

/// Formats a calendar date and a wall-clock time for `locale` with
/// `icu_datetime`'s medium year-month-day plus hour-minute skeleton
/// (`Mar 15, 2024, 2:30 PM` in `en-US`).
///
/// The same seam as [`format_date`] (M246, ADR-0202): no timezone is carried,
/// so the caller's fields are formatted as given. Answers `None` on the same
/// conditions, plus an invalid time (hour outside `0..=23`, minute outside
/// `0..=59`).
#[must_use]
pub fn format_date_time(
    locale: &Locale,
    year: i32,
    month: u8,
    day: u8,
    hour: u8,
    minute: u8,
) -> Option<String> {
    let locale = icu_locale(locale)?;
    let date = Date::try_new_iso(year, month, day).ok()?;
    let time = Time::try_new(hour, minute, 0, 0).ok()?;
    let formatter =
        DateTimeFormatter::try_new(locale.into(), fieldsets::YMD::medium().with_time_hm()).ok()?;
    Some(formatter.format(&DateTime { date, time }).to_string())
}

#[cfg(test)]
mod tests {
    use super::{IcuDecimalFormatting, IcuPluralRules, format_date, format_date_time};
    use alacer_core::l10n::{DecimalFormatting, Locale, PluralCategory, PluralRules};

    fn category(tag: &str, count: f64) -> PluralCategory {
        IcuPluralRules.category(&Locale::parse(tag).unwrap(), count)
    }

    fn decimal(tag: &str, value: f64) -> String {
        IcuDecimalFormatting
            .format(&Locale::parse(tag).unwrap(), value)
            .expect("the locale's decimal data is present")
    }

    #[test]
    fn decimals_use_locale_separators_and_digits() {
        assert_eq!(decimal("en-US", 1234.5), "1,234.5");
        assert_eq!(decimal("en-US", -1234.5), "-1,234.5");
        assert_eq!(decimal("en-US", 0.0), "0");

        let french = decimal("fr-FR", 1234.5);
        assert!(
            french.contains('\u{202f}'),
            "fr-FR groups with a narrow no-break space, got {french:?}"
        );
        assert!(
            french.ends_with(",5"),
            "fr-FR writes a comma, got {french:?}"
        );

        // Arabic-Indic digits are numbering-system data: this ICU build has
        // them for `ar-EG` (and an explicit `-u-nu-arab`), while bare `ar`
        // resolves to Latin digits. The format table records both honestly.
        assert_eq!(decimal("ar", 1234.5), "1,234.5");
        let arabic = decimal("ar-EG", 1234.5);
        assert_eq!(arabic, "\u{661}\u{66c}\u{662}\u{663}\u{664}\u{66b}\u{665}");
        assert!(
            arabic
                .chars()
                .any(|c| ('\u{0660}'..='\u{0669}').contains(&c)),
            "ar-EG writes Arabic-Indic digits, got {arabic:?}"
        );
        assert!(
            !arabic.chars().any(|c| c.is_ascii_digit()),
            "no ASCII digit survives, got {arabic:?}"
        );
    }

    #[test]
    fn dates_format_per_locale_and_refuse_invalid_input() {
        let english = format_date(&Locale::parse("en-US").unwrap(), 2024, 3, 15)
            .expect("en-US has date data");
        assert!(english.contains("2024"), "got {english:?}");
        assert!(english.contains("15"), "got {english:?}");
        assert!(english.contains("Mar"), "got {english:?}");

        let french = format_date(&Locale::parse("fr-FR").unwrap(), 2024, 3, 15)
            .expect("fr-FR has date data");
        assert!(french.contains("2024"), "got {french:?}");
        assert!(french.contains("mars"), "got {french:?}");

        let with_time = format_date_time(&Locale::parse("en-US").unwrap(), 2024, 3, 15, 14, 30)
            .expect("en-US has datetime data");
        assert!(with_time.contains("2024"), "got {with_time:?}");
        assert!(
            with_time.contains("30") || with_time.contains("2:30"),
            "the minute rides, got {with_time:?}"
        );

        assert_eq!(
            format_date(&Locale::parse("en-US").unwrap(), 2024, 13, 1),
            None,
            "month 13 is not a date"
        );
        assert_eq!(
            format_date_time(&Locale::parse("en-US").unwrap(), 2024, 3, 15, 24, 0),
            None,
            "hour 24 is not a time"
        );
    }

    #[test]
    fn english_and_french_differ_at_zero() {
        assert_eq!(category("en", 1.0), PluralCategory::One);
        assert_eq!(category("en", 0.0), PluralCategory::Other);
        assert_eq!(category("fr", 0.0), PluralCategory::One);
        assert_eq!(category("fr", 2.0), PluralCategory::Other);
    }

    #[test]
    fn region_tags_fall_back_to_the_language() {
        assert_eq!(category("fr-CA", 0.0), category("fr", 0.0));
    }

    #[test]
    fn a_tag_with_no_rules_answers_other() {
        assert_eq!(category("zz", 1.0), PluralCategory::Other);
    }
}
