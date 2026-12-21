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

use alacer_core::l10n::{Locale, PluralCategory, PluralRules};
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

impl IcuPluralRules {
    /// The cardinal rules for the first locale on the chain ICU recognizes.
    fn rules_for(locale: &Locale) -> Option<IcuRules> {
        for candidate in locale.fallback_chain() {
            let Ok(icu_locale) = IcuLocale::try_from_str(candidate.as_str()) else {
                continue;
            };
            if let Ok(rules) = IcuRules::try_new_cardinal(PluralRulesPreferences::from(icu_locale))
            {
                return Some(rules);
            }
        }
        None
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
        let Ok(decimal) = count.to_string().parse::<fixed_decimal::Decimal>() else {
            return PluralCategory::Other;
        };
        let operands = icu_plurals::PluralOperands::from(&decimal);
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

#[cfg(test)]
mod tests {
    use super::IcuPluralRules;
    use alacer_core::l10n::{Locale, PluralCategory, PluralRules};

    fn category(tag: &str, count: f64) -> PluralCategory {
        IcuPluralRules.category(&Locale::parse(tag).unwrap(), count)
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
