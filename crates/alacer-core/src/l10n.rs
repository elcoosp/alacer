//! The localization seam (M245): a locale tag, a message catalog, and plural
//! formatting over ICU's CLDR rules.
//!
//! The shape is the text seam's (ADR-9, ADR-0172): widgets live two layers
//! below the engine that knows a language's plural rules, so this module owns
//! the *vocabulary* (a [`Locale`], a [`MessageCatalog`], the template grammar)
//! and a thread-local [`PluralRules`] seam. The assembly site installs the
//! ICU-backed implementation (`alacer_text::l10n::IcuPluralRules`) exactly the
//! way it installs the text and clipboard seams:
//!
//! ```text
//! // Assembly (facade/testing/platform):
//! alacer_core::l10n::install_plural_rules(std::rc::Rc::new(
//!     alacer_text::l10n::IcuPluralRules,
//! ));
//!
//! // A widget or app (core-only dependencies):
//! let catalog = MessageCatalog::new()
//!     .with("items", Locale::parse("en")?, "{count, plural, one {# item} other {# items}}")
//!     .with("items", Locale::parse("fr")?, "{count, plural, one {# article} other {# articles}}");
//! let message = catalog.format(&Locale::parse("fr-CA")?, "items", &Arguments::new().number("count", 3.0));
//! assert_eq!(message.text(), "3 articles");
//! ```
//!
//! ## The template grammar (minimal, own)
//!
//! The grammar is deliberately tiny, and the ADR (ADR-0200) records why it is
//! not Fluent or ICU `MessageFormat`:
//!
//! - `{name}` substitutes an argument: text as written, a number in plain
//!   decimal (`1.5` stays `1.5`). Locale-aware numerics are the
//!   [`DecimalFormatting`] seam's (M246), which a widget calls through
//!   [`format_number`]; the message grammar keeps the plain form so a
//!   catalog's text is stable regardless of the thread's locale.
//! - `{name, plural, <selector> {<body>} ...}` selects a body by the plural
//!   category [`PluralRules`] answers for `name`'s number, with `=N` exact
//!   matches first and `other` the CLDR-required fallback. Inside a selected
//!   body `#` is the number.
//! - `{{` and `}}` are a literal brace.
//!
//! An absent argument or a malformed field renders the field verbatim
//! (`{name}`), never the empty string: a missing word is visible, not silent.
//!
//! ## Fallback
//!
//! [`Locale::fallback_chain`] truncates the tag one subtag at a time and ends
//! at [`DEFAULT_LOCALE`] (`en`): `fr-CA → fr → en`. A catalog lookup walks the
//! chain in order, so a `fr-CA` reader gets `fr`'s message when only `fr` is
//! catalogued, and `en`'s when neither is. A message that resolves nowhere is
//! a *named miss* ([`MessageMiss`]) whose text still names the id.
//!
//! ## Numerics and the current locale (M246)
//!
//! [`DecimalFormatting`] is the second ICU seam: a widget formats a number
//! through [`format_number`], which asks the installed implementation for
//! locale digits, grouping and decimal separators and otherwise answers the
//! plain decimal form. The thread's locale ([`set_locale`], [`current_locale`])
//! is what a widget that has no locale of its own formats for; it defaults to
//! [`DEFAULT_LOCALE`]. The no-ICU fallback is deliberate and documented: with
//! no seam installed (or when the implementation declines a locale) the
//! number renders exactly as Rust's shortest round-trip decimal, so a widget
//! still speaks a number rather than nothing.

use std::cell::RefCell;
use std::cmp::Ordering;
use std::fmt;
use std::rc::Rc;
use std::str::FromStr;

/// The locale every fallback chain ends at: English.
pub const DEFAULT_LOCALE: &str = "en";

/// A BCP 47 language tag, normalized for matching.
///
/// The tag is lowercased and `_` is normalized to `-`, because BCP 47 tags are
/// case-insensitive and matching must not depend on how an app spelled one.
/// The subtags are otherwise kept verbatim (this is not a full BCP 47
/// canonicalization: no likely-subtags or extension processing).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Locale {
    tag: String,
}

/// Why a string is not a locale tag.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum LocaleError {
    /// The tag was empty (after trimming).
    #[error("a locale tag cannot be empty")]
    Empty,
    /// A subtag was empty, too long, or carried a non-alphanumeric character.
    #[error("`{subtag}` is not a BCP 47 subtag in `{tag}`")]
    BadSubtag {
        /// The tag as given.
        tag: String,
        /// The offending subtag.
        subtag: String,
    },
    /// The language (first) subtag was not 2–8 ASCII letters.
    #[error("`{language}` is not a BCP 47 language subtag in `{tag}`")]
    BadLanguage {
        /// The tag as given.
        tag: String,
        /// The offending first subtag.
        language: String,
    },
}

impl Locale {
    /// Parses a BCP 47 language tag, normalizing case and `_` separators.
    ///
    /// # Errors
    ///
    /// [`LocaleError`] when the tag is empty, the language subtag is not
    /// 2–8 ASCII letters, or any subtag is empty, longer than 8 characters,
    /// or not ASCII alphanumeric.
    pub fn parse(tag: &str) -> Result<Self, LocaleError> {
        let trimmed = tag.trim();
        if trimmed.is_empty() {
            return Err(LocaleError::Empty);
        }
        let normalized = trimmed.replace('_', "-").to_ascii_lowercase();
        for (index, subtag) in normalized.split('-').enumerate() {
            if subtag.is_empty()
                || subtag.len() > 8
                || !subtag.chars().all(|c| c.is_ascii_alphanumeric())
            {
                return Err(LocaleError::BadSubtag {
                    tag: trimmed.to_string(),
                    subtag: subtag.to_string(),
                });
            }
            if index == 0 && (subtag.len() < 2 || !subtag.chars().all(|c| c.is_ascii_alphabetic()))
            {
                return Err(LocaleError::BadLanguage {
                    tag: trimmed.to_string(),
                    language: subtag.to_string(),
                });
            }
        }
        Ok(Self { tag: normalized })
    }

    /// The normalized tag (`fr-ca` for `fr-CA`).
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.tag
    }

    /// The language subtag (`fr` for `fr-CA`).
    #[must_use]
    pub fn language(&self) -> &str {
        self.tag.split('-').next().unwrap_or(&self.tag)
    }

    /// The lookup chain: this tag, each parent by truncating one subtag, then
    /// [`DEFAULT_LOCALE`] when it is not already on the chain (`fr-CA → fr →
    /// en`). Truncation is literal, so a private or extension subtag is
    /// dropped one piece at a time rather than by BCP 47 grammar.
    #[must_use]
    pub fn fallback_chain(&self) -> Vec<Self> {
        let mut chain = Vec::new();
        let mut current = self.tag.clone();
        loop {
            chain.push(Self {
                tag: current.clone(),
            });
            match current.rfind('-') {
                Some(index) => current.truncate(index),
                None => break,
            }
        }
        if !chain.iter().any(|locale| locale.tag == DEFAULT_LOCALE) {
            chain.push(Self {
                tag: DEFAULT_LOCALE.to_string(),
            });
        }
        chain
    }
}

impl fmt::Display for Locale {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.tag)
    }
}

impl FromStr for Locale {
    type Err = LocaleError;

    fn from_str(tag: &str) -> Result<Self, Self::Err> {
        Self::parse(tag)
    }
}

impl Default for Locale {
    fn default() -> Self {
        Self {
            tag: DEFAULT_LOCALE.to_string(),
        }
    }
}

/// One message argument: borrowed text or a number.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Argument<'a> {
    /// Text, substituted exactly as written.
    Text(&'a str),
    /// A number: the plural count, or a plain decimal when interpolated.
    Number(f64),
}

impl Argument<'_> {
    /// The argument as the template renders it.
    #[must_use]
    pub fn render(self) -> String {
        match self {
            Self::Text(text) => text.to_string(),
            Self::Number(number) => render_number(number),
        }
    }
}

/// The named arguments one message formats with.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Arguments<'a> {
    entries: Vec<(&'a str, Argument<'a>)>,
}

impl<'a> Arguments<'a> {
    /// No arguments.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds (or replaces) a text argument.
    #[must_use]
    pub fn text(mut self, name: &'a str, value: &'a str) -> Self {
        self.insert(name, Argument::Text(value));
        self
    }

    /// Adds (or replaces) a numeric argument.
    #[must_use]
    pub fn number(mut self, name: &'a str, value: f64) -> Self {
        self.insert(name, Argument::Number(value));
        self
    }

    fn insert(&mut self, name: &'a str, value: Argument<'a>) {
        if let Some(entry) = self.entries.iter_mut().find(|(key, _)| *key == name) {
            entry.1 = value;
        } else {
            self.entries.push((name, value));
        }
    }

    /// The argument named `name`, when present.
    #[must_use]
    pub fn get(&self, name: &str) -> Option<Argument<'a>> {
        self.entries
            .iter()
            .find(|(key, _)| *key == name)
            .map(|(_, value)| *value)
    }
}

/// A CLDR plural category.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PluralCategory {
    /// The `zero` category (Arabic 0, Latvian 0).
    Zero,
    /// The `one` category (English 1, French 0 and 1).
    One,
    /// The `two` category (Arabic 2).
    Two,
    /// The `few` category (Arabic 3, Polish 2).
    Few,
    /// The `many` category (Arabic 11, Polish 5).
    Many,
    /// The `other` category every language has: the catch-all.
    Other,
}

impl PluralCategory {
    /// The CLDR selector name (`zero`, `one`, `two`, `few`, `many`, `other`).
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Zero => "zero",
            Self::One => "one",
            Self::Two => "two",
            Self::Few => "few",
            Self::Many => "many",
            Self::Other => "other",
        }
    }

    /// The category a selector name denotes, when it names one.
    #[must_use]
    pub fn from_name(name: &str) -> Option<Self> {
        match name.trim() {
            "zero" => Some(Self::Zero),
            "one" => Some(Self::One),
            "two" => Some(Self::Two),
            "few" => Some(Self::Few),
            "many" => Some(Self::Many),
            "other" => Some(Self::Other),
            _ => None,
        }
    }
}

/// The plural-rules seam: the one question the message engine asks of a
/// language, answered by the assembly's implementation.
///
/// The trait is intentionally one method: category selection is the whole
/// CLDR contract a message needs, and keeping it here means core never learns
/// "icu" (ADR-9, the text seam's shape).
pub trait PluralRules: 'static {
    /// The plural category `count` falls in for `locale`.
    ///
    /// An implementation that does not know `locale` should answer
    /// [`PluralCategory::Other`] rather than refuse: every language has it.
    fn category(&self, locale: &Locale, count: f64) -> PluralCategory;
}

thread_local! {
    static PLURAL_RULES: RefCell<Option<Rc<dyn PluralRules>>> = const { RefCell::new(None) };
}

/// Installs the thread's plural-rules seam. Re-installing replaces the
/// previous one (tests may swap implementations; production installs once).
pub fn install_plural_rules(rules: Rc<dyn PluralRules>) {
    PLURAL_RULES.with(|cell| *cell.borrow_mut() = Some(rules));
}

/// Whether a plural-rules seam is installed on this thread.
#[must_use]
pub fn plural_rules_installed() -> bool {
    PLURAL_RULES.with_borrow(Option::is_some)
}

/// Runs `f` with the installed plural-rules seam.
///
/// # Panics
///
/// Panics with an actionable message when no seam was installed: a message
/// with a plural block was formatted before assembly installed one, which is
/// a wiring bug, not a runtime condition.
pub fn with_plural_rules<R>(f: impl FnOnce(&dyn PluralRules) -> R) -> R {
    PLURAL_RULES.with_borrow(|rules| {
        #[expect(
            clippy::panic,
            reason = "a missing seam is a wiring bug: a plural formatted before assembly installed plural rules (ADR-0172)"
        )]
        let Some(rules) = rules.as_ref() else {
            panic!(
                "no plural-rules seam installed — call \
                 `alacer_core::l10n::install_plural_rules` (e.g. with \
                 `alacer_text::l10n::IcuPluralRules`) before formatting a plural message"
            );
        };
        f(rules.as_ref())
    })
}

/// The locale-aware decimal seam: the one question a number asks of a
/// locale, answered by the assembly's implementation.
///
/// The trait is one method, like [`PluralRules`]: formatting a decimal with
/// the locale's digits, grouping and decimal separators is the whole CLDR
/// contract a value word needs, and keeping it here means core never learns
/// "icu" (ADR-9, the text seam's shape). The adapter lives in
/// `alacer_text::l10n` (`IcuDecimalFormatting`) and is installed with
/// [`install_decimal_formatting`].
pub trait DecimalFormatting: 'static {
    /// Formats `value` for `locale`, or answers `None` when the
    /// implementation has no data for any locale on its fallback chain.
    ///
    /// `None` is not a refusal of the number: every language can write one.
    /// It is the honest absence of locale data, and [`format_number`] then
    /// answers the plain decimal form rather than guessing a format.
    fn format(&self, locale: &Locale, value: f64) -> Option<String>;
}

thread_local! {
    static DECIMAL_FORMATTING: RefCell<Option<Rc<dyn DecimalFormatting>>> = const { RefCell::new(None) };
    static CURRENT_LOCALE: RefCell<Option<Locale>> = const { RefCell::new(None) };
}

/// Installs the thread's decimal-formatting seam. Re-installing replaces the
/// previous one (tests may swap implementations; production installs once).
pub fn install_decimal_formatting(formatting: Rc<dyn DecimalFormatting>) {
    DECIMAL_FORMATTING.with(|cell| *cell.borrow_mut() = Some(formatting));
}

/// Whether a decimal-formatting seam is installed on this thread.
#[must_use]
pub fn decimal_formatting_installed() -> bool {
    DECIMAL_FORMATTING.with_borrow(Option::is_some)
}

/// Sets the thread's locale: the one a widget with no locale of its own
/// formats for. It defaults to [`DEFAULT_LOCALE`].
pub fn set_locale(locale: Locale) {
    CURRENT_LOCALE.with(|cell| *cell.borrow_mut() = Some(locale));
}

/// The thread's locale.
#[must_use]
pub fn current_locale() -> Locale {
    CURRENT_LOCALE.with_borrow(|locale| locale.clone().unwrap_or_default())
}

/// Formats `value` for `locale` through the installed [`DecimalFormatting`
/// seam, or in plain decimal when no seam is installed (or it declines the
/// locale).
///
/// The fallback is Rust's shortest round-trip form (`3`, `2.5`, `-1000`):
/// the C-locale decimal the message grammar has always rendered. It is
/// documented rather than hidden because it is a real answer, not an error —
/// a value widget without ICU data still speaks its number.
#[must_use]
pub fn format_number(locale: &Locale, value: f64) -> String {
    DECIMAL_FORMATTING
        .with_borrow(|formatting| {
            formatting
                .as_ref()
                .and_then(|formatting| formatting.format(locale, value))
        })
        .unwrap_or_else(|| render_number(value))
}

/// Formats `value` for the thread's [`current_locale`] — the form a widget
/// with no locale of its own uses.
#[must_use]
pub fn format_number_for_current_locale(value: f64) -> String {
    format_number(&current_locale(), value)
}

thread_local! {
    /// The document's active locale (M250, ADR-0203): the language the app
    /// is currently showing its messages in. Absent until an assembly site
    /// installs one; the a11y tier reads the absence as [`DEFAULT_LOCALE`].
    static ACTIVE_LOCALE: RefCell<Option<Locale>> = const { RefCell::new(None) };
}

/// Installs the thread's active locale (M250, ADR-0203): the document
/// language messages format in and the a11y tier announces by default.
///
/// Re-installing replaces it — an app switching language installs again;
/// production installs once at assembly. The absence is not an error: the
/// a11y tier reads no installed locale as [`DEFAULT_LOCALE`] (`en`), the
/// same tail every [`Locale::fallback_chain`] ends at.
pub fn install_active_locale(locale: Locale) {
    ACTIVE_LOCALE.with(|cell| *cell.borrow_mut() = Some(locale));
}

/// The thread's active locale, when an assembly site installed one (M250,
/// ADR-0203).
#[must_use]
pub fn active_locale() -> Option<Locale> {
    ACTIVE_LOCALE.with_borrow(Clone::clone)
}

/// A catalogued message: its id, the locale it is written in, and its
/// template.
#[derive(Debug, Clone, PartialEq, Eq)]
struct CatalogEntry {
    id: String,
    locale: Locale,
    template: String,
}

/// A message catalog: templates per id and locale, resolved through a
/// locale's fallback chain.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MessageCatalog {
    entries: Vec<CatalogEntry>,
}

impl MessageCatalog {
    /// An empty catalog.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Inserts a template, replacing an existing one for the same id and
    /// locale.
    pub fn insert(&mut self, id: impl Into<String>, locale: Locale, template: impl Into<String>) {
        let id = id.into();
        self.entries
            .retain(|entry| !(entry.id == id && entry.locale == locale));
        self.entries.push(CatalogEntry {
            id,
            locale,
            template: template.into(),
        });
    }

    /// Builder form of [`Self::insert`].
    #[must_use]
    pub fn with(
        mut self,
        id: impl Into<String>,
        locale: Locale,
        template: impl Into<String>,
    ) -> Self {
        self.insert(id, locale, template);
        self
    }

    /// The first template for `id` on `locale`'s fallback chain, with the
    /// locale it was found in.
    #[must_use]
    pub fn lookup(&self, locale: &Locale, id: &str) -> Option<(&Locale, &str)> {
        self.lookup_entry(locale, id)
            .map(|entry| (&entry.locale, entry.template.as_str()))
    }

    /// The entry `id` resolves to on `locale`'s fallback chain.
    ///
    /// This walks the chain as borrowed tag slices instead of materializing
    /// [`Locale::fallback_chain`]'s vector: a warm format asks the same
    /// chain every frame and must not allocate to do it.
    fn lookup_entry(&self, locale: &Locale, id: &str) -> Option<&CatalogEntry> {
        let mut candidate = locale.as_str();
        loop {
            if let Some(entry) = self.find(id, candidate) {
                return Some(entry);
            }
            match candidate.rfind('-') {
                Some(index) => candidate = &candidate[..index],
                None => break,
            }
        }
        if candidate == DEFAULT_LOCALE {
            None
        } else {
            self.find(id, DEFAULT_LOCALE)
        }
    }

    /// The first entry for `id` written in exactly `tag`.
    fn find(&self, id: &str, tag: &str) -> Option<&CatalogEntry> {
        self.entries
            .iter()
            .find(|entry| entry.id == id && entry.locale.as_str() == tag)
    }

    /// Formats `id` for `locale`, or answers a named miss.
    ///
    /// # Panics
    ///
    /// Panics when the template carries a plural block and no plural-rules
    /// seam is installed ([`with_plural_rules`]).
    #[must_use]
    pub fn format(&self, locale: &Locale, id: &str, args: &Arguments<'_>) -> Message {
        let mut text = String::new();
        let miss = self.format_into(locale, id, args, &mut text);
        Message { text, miss }
    }

    /// Formats `id` for `locale` into a caller-owned buffer, reusing its
    /// capacity, and answers the miss when the lookup resolved nowhere.
    ///
    /// `out` is cleared first and then filled; a caller that formats the same
    /// message every frame keeps one `String` and pays no allocation after its
    /// first growth. This is [`Self::format`] with the text buffer hoisted out
    /// of the loop, and its rendered text is identical.
    ///
    /// # Panics
    ///
    /// Panics when the template carries a plural block and no plural-rules
    /// seam is installed ([`with_plural_rules`]).
    pub fn format_into(
        &self,
        locale: &Locale,
        id: &str,
        args: &Arguments<'_>,
        out: &mut String,
    ) -> Option<MessageMiss> {
        out.clear();
        if let Some(entry) = self.lookup_entry(locale, id) {
            render_into(&entry.template, args, &entry.locale, None, out);
            None
        } else {
            out.push_str("[missing: ");
            out.push_str(id);
            out.push(']');
            Some(MessageMiss {
                id: id.to_string(),
                locale: locale.clone(),
            })
        }
    }
}

/// The named miss a lookup answers when no locale on the chain has the id.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct MessageMiss {
    /// The id that resolved nowhere.
    pub id: String,
    /// The locale the lookup started from.
    pub locale: Locale,
}

/// A formatted message: its text, and the miss when it was one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Message {
    text: String,
    miss: Option<MessageMiss>,
}

impl Message {
    /// The rendered text. A miss's text names the id (`[missing: id]`) and is
    /// never empty.
    #[must_use]
    pub fn text(&self) -> &str {
        &self.text
    }

    /// The miss, when no locale on the chain had the id.
    #[must_use]
    pub fn miss(&self) -> Option<&MessageMiss> {
        self.miss.as_ref()
    }

    /// Whether this message was a miss.
    #[must_use]
    pub fn is_miss(&self) -> bool {
        self.miss.is_some()
    }
}

/// Renders a plain decimal: Rust's shortest round-trip form, so an integral
/// count prints without a fraction (`3`, not `3.0`). This is the documented
/// no-ICU fallback of [`format_number`], and the message grammar's stable
/// number form.
fn render_number(number: f64) -> String {
    let mut out = String::new();
    write_number(&mut out, number);
    out
}

/// Writes a number in the message grammar's stable decimal form into `out`,
/// without the intermediate `String` `to_string` would allocate.
fn write_number(out: &mut String, number: f64) {
    use std::fmt::Write as _;
    let _ = write!(out, "{number}");
}

/// Renders `template` into `out`, replacing `#` with `number` when a plural
/// supplied it.
fn render_into(
    template: &str,
    args: &Arguments<'_>,
    locale: &Locale,
    number: Option<f64>,
    out: &mut String,
) {
    let mut rest = template;
    while let Some(current) = rest.chars().next() {
        match current {
            '{' if rest.starts_with("{{") => {
                out.push('{');
                rest = &rest[2..];
            }
            '}' if rest.starts_with("}}") => {
                out.push('}');
                rest = &rest[2..];
            }
            '{' => {
                if let Some(length) = matching_brace(rest) {
                    render_field_into(&rest[1..length - 1], args, locale, out);
                    rest = &rest[length..];
                } else {
                    out.push('{');
                    rest = &rest[1..];
                }
            }
            '#' => {
                if let Some(count) = number {
                    write_number(out, count);
                } else {
                    out.push('#');
                }
                rest = &rest[1..];
            }
            other => {
                out.push(other);
                rest = &rest[other.len_utf8()..];
            }
        }
    }
}

/// The length of the brace-delimited run starting at `input`'s first `{`,
/// including the closing `}`, when it is balanced.
fn matching_brace(input: &str) -> Option<usize> {
    let mut depth = 0_usize;
    for (index, character) in input.char_indices() {
        match character {
            '{' => depth += 1,
            '}' => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    return Some(index + 1);
                }
            }
            _ => {}
        }
    }
    None
}

/// Splits a `{...}` field at its first two top-level commas (commas inside
/// braces stay in place), borrowing the slices instead of collecting them.
///
/// The first answer is the name; the second, when the field has a second
/// top-level comma, is the kind and the remainder exactly as it was spelled
/// (the selectors, joined by the commas that stayed in place).
fn split_field(field: &str) -> (&str, Option<(&str, &str)>) {
    let mut depth = 0_usize;
    let mut first = None;
    for (index, character) in field.char_indices() {
        match character {
            '{' => depth += 1,
            '}' => depth = depth.saturating_sub(1),
            ',' if depth == 0 => {
                if let Some(start) = first {
                    return (
                        &field[..start],
                        Some((&field[start + 1..index], &field[index + 1..])),
                    );
                }
                first = Some(index);
            }
            _ => {}
        }
    }
    match first {
        Some(start) => (&field[..start], Some((&field[start + 1..], ""))),
        None => (field, None),
    }
}

/// Renders one `{...}` field into `out`: an interpolation or a plural block.
fn render_field_into(field: &str, args: &Arguments<'_>, locale: &Locale, out: &mut String) {
    match split_field(field) {
        (name, None) => {
            let name = name.trim();
            if let Some(argument) = args.get(name) {
                write_argument(out, argument);
            } else {
                out.push('{');
                out.push_str(name);
                out.push('}');
            }
        }
        (name, Some((kind, selectors))) if kind.trim() == "plural" && !selectors.is_empty() => {
            render_plural_into(name.trim(), selectors, args, locale, out);
        }
        _ => {
            out.push('{');
            out.push_str(field);
            out.push('}');
        }
    }
}

/// Writes one interpolated argument into `out` without an intermediate
/// `String`.
fn write_argument(out: &mut String, argument: Argument<'_>) {
    match argument {
        Argument::Text(text) => out.push_str(text),
        Argument::Number(number) => write_number(out, number),
    }
}

/// Renders a plural block into `out`: the exact `=N` selector, then the
/// category the seam answers, then `other` (CLDR's required fallback); with
/// no matching body, the number alone (never the empty string).
fn render_plural_into(
    name: &str,
    body: &str,
    args: &Arguments<'_>,
    locale: &Locale,
    out: &mut String,
) {
    let Some(Argument::Number(count)) = args.get(name) else {
        out.push('{');
        out.push_str(name);
        out.push_str(", plural, ");
        out.push_str(body);
        out.push('}');
        return;
    };
    let category = with_plural_rules(|rules| rules.category(locale, count));
    let mut exact = None;
    let mut matching_category = None;
    let mut other = None;
    for (selector, selected) in (Selectors { body }) {
        if exact.is_none()
            && selector
                .strip_prefix('=')
                .and_then(|exact| exact.trim().parse::<f64>().ok())
                .is_some_and(|exact| exact.total_cmp(&count) == Ordering::Equal)
        {
            exact = Some(selected);
        }
        if matching_category.is_none() && PluralCategory::from_name(selector) == Some(category) {
            matching_category = Some(selected);
        }
        if other.is_none() && selector.trim() == "other" {
            other = Some(selected);
        }
    }
    match exact.or(matching_category).or(other) {
        Some(selected) => render_into(selected, args, locale, Some(count), out),
        None => write_number(out, count),
    }
}

/// `one {…} other {…}` parsed lazily into `(selector, body)` pairs.
struct Selectors<'a> {
    body: &'a str,
}

impl<'a> Iterator for Selectors<'a> {
    type Item = (&'a str, &'a str);

    fn next(&mut self) -> Option<Self::Item> {
        let body = self.body.trim_start();
        let open = body.find('{')?;
        let selector = body[..open].trim();
        let length = matching_brace(&body[open..])?;
        let selected = &body[open + 1..open + length - 1];
        self.body = &body[open + length..];
        Some((selector, selected))
    }
}

#[cfg(test)]
mod tests {
    use super::{
        Arguments, DecimalFormatting, Locale, MessageCatalog, PluralCategory, PluralRules,
        current_locale, format_number, install_decimal_formatting, install_plural_rules,
        set_locale,
    };
    use std::rc::Rc;

    /// A stub answering the categories the tests name by hand.
    struct Stub;

    impl PluralRules for Stub {
        fn category(&self, _locale: &Locale, count: f64) -> PluralCategory {
            if count.total_cmp(&1.0) == std::cmp::Ordering::Equal {
                PluralCategory::One
            } else {
                PluralCategory::Other
            }
        }
    }

    /// A stub decimal seam: brackets the number so the install is visible.
    struct Brackets;

    impl DecimalFormatting for Brackets {
        fn format(&self, locale: &Locale, value: f64) -> Option<String> {
            (locale.language() == "en").then(|| format!("[{value}]"))
        }
    }

    fn install() {
        install_plural_rules(Rc::new(Stub));
    }

    #[test]
    fn numbers_fall_back_to_plain_decimal_without_a_seam() {
        let locale = Locale::parse("fr").unwrap();
        assert_eq!(format_number(&locale, 1234.5), "1234.5");
        assert_eq!(format_number(&locale, 3.0), "3", "no trailing fraction");
        assert_eq!(format_number(&locale, -1000.0), "-1000");
    }

    #[test]
    fn an_installed_seam_formats_and_declines_per_locale() {
        install_decimal_formatting(Rc::new(Brackets));
        let english = Locale::parse("en-US").unwrap();
        let french = Locale::parse("fr").unwrap();
        assert_eq!(format_number(&english, 12.5), "[12.5]");
        assert_eq!(
            format_number(&french, 12.5),
            "12.5",
            "a declined locale answers the documented fallback"
        );
    }

    #[test]
    fn the_current_locale_defaults_to_english_and_moves() {
        assert_eq!(current_locale(), Locale::default());
        set_locale(Locale::parse("ar").unwrap());
        assert_eq!(current_locale().as_str(), "ar");
    }

    #[test]
    fn locale_normalizes_and_falls_back_through_the_chain() {
        let locale = Locale::parse("fr_CA").unwrap();
        assert_eq!(locale.as_str(), "fr-ca");
        assert_eq!(locale.language(), "fr");
        let chain: Vec<String> = locale
            .fallback_chain()
            .iter()
            .map(ToString::to_string)
            .collect();
        assert_eq!(chain, ["fr-ca", "fr", "en"]);
        assert_eq!(
            Locale::parse("en-GB").unwrap().fallback_chain().len(),
            2,
            "en-gb → en (no second en)"
        );
    }

    #[test]
    fn lookup_walks_the_chain_and_format_interpolates() {
        let catalog = MessageCatalog::new()
            .with("hello", Locale::parse("fr").unwrap(), "Bonjour, {name} !")
            .with("hello", Locale::parse("en").unwrap(), "Hello, {name}!");
        let args = Arguments::new().text("name", "Ada");
        let french = catalog.format(&Locale::parse("fr-CA").unwrap(), "hello", &args);
        assert_eq!(french.text(), "Bonjour, Ada !");
        let english = catalog.format(&Locale::parse("de").unwrap(), "hello", &args);
        assert_eq!(english.text(), "Hello, Ada!");
        assert!(!english.is_miss());
    }

    #[test]
    fn missing_message_is_named_and_never_empty() {
        let catalog = MessageCatalog::new();
        let message = catalog.format(&Locale::parse("fr").unwrap(), "nope", &Arguments::new());
        assert!(message.is_miss());
        assert_eq!(message.text(), "[missing: nope]");
        assert_eq!(message.miss().unwrap().id, "nope");
    }

    #[test]
    fn plural_selects_by_category_and_renders_the_count() {
        install();
        let catalog = MessageCatalog::new().with(
            "items",
            Locale::parse("en").unwrap(),
            "{count, plural, one {# item} other {# items}}",
        );
        let one = catalog.format(
            &Locale::parse("en").unwrap(),
            "items",
            &Arguments::new().number("count", 1.0),
        );
        assert_eq!(one.text(), "1 item");
        let many = catalog.format(
            &Locale::parse("en").unwrap(),
            "items",
            &Arguments::new().number("count", 3.0),
        );
        assert_eq!(many.text(), "3 items");
    }

    #[test]
    fn absent_arguments_stay_visible() {
        let catalog = MessageCatalog::new().with("hello", Locale::default(), "Hi {name}");
        let message = catalog.format(&Locale::default(), "hello", &Arguments::new());
        assert_eq!(message.text(), "Hi {name}");
    }

    #[test]
    fn escaped_braces_are_literal() {
        let catalog = MessageCatalog::new().with("braces", Locale::default(), "{{x}}");
        let message = catalog.format(&Locale::default(), "braces", &Arguments::new());
        assert_eq!(message.text(), "{x}");
    }
}
