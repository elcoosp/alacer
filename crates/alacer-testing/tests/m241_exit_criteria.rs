#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]
//! M241 exit criteria (§5, ADR-0195): font fallback chains.
//!
//! The shaper asks fontique for a system fallback per script; this suite pins
//! that the chain resolves, that each script's run shapes with a covering
//! font, and that the explicit app fallback list takes precedence.
//!
//! Honest degradation: a script whose font this host does not ship is
//! **skipped with its name on stderr**, never silently passed. Set
//! `ALACER_FONT_FALLBACK_STRICT=1` to turn every skip into a failure on a host
//! whose font set is known. Latin coverage is never skipped: every host that
//! draws text at all has a Latin font.

use alacer_testing::TestHarness;
use alacer_text::fallback::{GenericFamily, Script};
use alacer_text::{TextContext, TextRun};
use alacer_widgets::{BoxedWidget as _, Column, Label};

/// A script the suite exercises: a label, an exemplar, and the fontique
/// script (or generic family, for emoji) whose fallback chain it rides.
struct ScriptCase {
    /// Human name, used in skip and failure messages.
    name: &'static str,
    /// One character that is unambiguously of this script.
    exemplar: char,
    /// The script whose system fallback the case reads.
    script: Script,
    /// Whether the difference assertion applies: `false` for Common
    /// (symbols), which the UI font legitimately covers itself.
    distinct: bool,
}

const CASES: &[ScriptCase] = &[
    ScriptCase {
        name: "Latin",
        exemplar: 'H',
        script: Script::from_bytes(*b"Latn"),
        distinct: false,
    },
    ScriptCase {
        name: "Han (CJK)",
        exemplar: '漢',
        script: Script::from_bytes(*b"Hani"),
        distinct: true,
    },
    ScriptCase {
        name: "Kana",
        exemplar: 'こ',
        script: Script::from_bytes(*b"Kana"),
        distinct: true,
    },
    ScriptCase {
        name: "Arabic",
        exemplar: 'م',
        script: Script::from_bytes(*b"Arab"),
        distinct: true,
    },
    ScriptCase {
        name: "Hebrew",
        exemplar: 'ש',
        script: Script::from_bytes(*b"Hebr"),
        distinct: true,
    },
    ScriptCase {
        name: "Devanagari",
        exemplar: 'न',
        script: Script::from_bytes(*b"Deva"),
        distinct: true,
    },
    ScriptCase {
        name: "Symbols",
        exemplar: '∑',
        script: Script::from_bytes(*b"Zyyy"),
        distinct: false,
    },
];

/// The emoji case rides the generic Emoji family, not a script chain.
const EMOJI: char = '😀';

/// The multi-script paragraph: Latin, Han, Kana, emoji, a symbol, Arabic,
/// Hebrew and Devanagari in one logical run.
const PARAGRAPH: &str = "Hello 漢字 こんにちは 😀 ∑ مرحبا שלום नमस्ते";

/// Records an honest skip: the script is named on stderr and the test does
/// not fail unless strict mode is on.
fn skip(script: &str, reason: &str) {
    let strict = std::env::var_os("ALACER_FONT_FALLBACK_STRICT").is_some_and(|value| value == "1");
    assert!(
        !strict,
        "{script} cannot be exercised on this host: {reason} \
         (ALACER_FONT_FALLBACK_STRICT=1 demands full coverage)"
    );
    eprintln!("m241: SKIP {script} — {reason}");
}

/// The byte offset of the first `ch` in `text`.
fn byte_of(text: &str, ch: char) -> usize {
    text.char_indices()
        .find(|(_, candidate)| *candidate == ch)
        .map_or_else(
            || panic!("the exemplar {ch:?} occurs in {text:?}"),
            |(offset, _)| offset,
        )
}

/// The run whose source range contains `offset`.
fn run_at(runs: &[TextRun], offset: usize) -> &TextRun {
    runs.iter()
        .find(|run| run.text_range.start <= offset && offset < run.text_range.end)
        .expect("every shaped byte belongs to a run")
}

/// The first family of a chain, when any.
fn head(chain: &[String]) -> Option<&str> {
    chain.first().map(String::as_str)
}

#[test]
fn m241_every_host_covered_script_shapes_without_tofu() {
    let mut ctx = TextContext::new();
    let mut checked = 0_usize;

    for case in CASES {
        let Some(covering) = ctx.covering_family(case.exemplar) else {
            skip(case.name, "no installed font covers the exemplar");
            continue;
        };
        let text = case.exemplar.to_string();
        let runs = ctx.layout_runs(&text, 24.0, None);
        assert!(!runs.is_empty(), "{} shaped at least one run", case.name);
        for run in &runs {
            assert!(
                !run.has_notdef(),
                "{} ({:?}) has a covering font ({covering}) but shaped a \
                 .notdef glyph in {:?}",
                case.name,
                case.exemplar,
                run.font_family,
            );
            assert!(
                run.font_family.is_some(),
                "{} resolved to a named family",
                case.name
            );
        }
        checked += 1;
    }

    // Emoji: the generic family, not a script chain.
    if let Some(covering) = ctx.covering_family(EMOJI) {
        let runs = ctx.layout_runs(&EMOJI.to_string(), 24.0, None);
        assert!(
            runs.iter().all(|run| !run.has_notdef()),
            "emoji has a covering font ({covering}) but shaped tofu"
        );
        assert!(
            !ctx.generic_families(GenericFamily::Emoji).is_empty(),
            "a covered emoji means the Emoji generic family resolves"
        );
    } else {
        skip("Emoji", "no installed font covers the exemplar");
    }

    assert!(
        checked >= 1,
        "the Latin case always runs: every text-drawing host has a Latin font"
    );
}

#[test]
fn m241_multiscript_paragraph_resolves_distinct_fonts_per_run() {
    let mut ctx = TextContext::new();
    let runs = ctx.layout_runs(PARAGRAPH, 24.0, None);
    assert!(!runs.is_empty(), "the paragraph shapes");

    // The runs tile the paragraph exactly: every byte is shaped once (runs
    // are in visual order, so the ranges are checked sorted, not in order).
    let mut ranges: Vec<_> = runs.iter().map(|run| run.text_range.clone()).collect();
    ranges.sort_by_key(|range| range.start);
    let mut cursor = 0_usize;
    for range in &ranges {
        assert_eq!(
            range.start, cursor,
            "runs tile the text: {range:?} in {ranges:?}"
        );
        cursor = range.end;
    }
    assert_eq!(cursor, PARAGRAPH.len(), "the last run reaches the end");

    let latin = run_at(&runs, byte_of(PARAGRAPH, 'H'));
    let latin_family = latin.font_family.clone().expect("Latin resolves");
    let ui_head = head(&ctx.generic_families(GenericFamily::SystemUi)).map(str::to_owned);
    assert!(ui_head.is_some(), "the system UI family resolves");

    let mut distinct: Vec<String> = Vec::new();
    for case in CASES {
        let Some(covering) = ctx.covering_family(case.exemplar) else {
            skip(case.name, "no installed font covers the exemplar");
            continue;
        };
        let run = run_at(&runs, byte_of(PARAGRAPH, case.exemplar));
        assert!(
            !run.has_notdef(),
            "{} ({:?}) is covered by {covering} but the run shaped a \
             .notdef glyph in {:?}",
            case.name,
            case.exemplar,
            run.font_family,
        );
        let family = run.font_family.clone().expect("a covered run resolves");
        if !distinct.contains(&family) {
            distinct.push(family.clone());
        }

        // When the system chain names a head other than the UI family, the
        // run must not collapse back onto the Latin font: the fallback did
        // its job. When the head *is* the UI family (or there is no chain),
        // sharing the Latin font is the honest outcome, not a failure.
        if case.distinct {
            let chain_head = head(&ctx.system_fallback(case.script)).map(str::to_owned);
            if let (Some(chain_head), Some(ui_head)) = (chain_head, ui_head.clone())
                && chain_head != ui_head
            {
                assert_ne!(
                    family, latin_family,
                    "{} ({:?}) has fallback {chain_head} but shaped with the \
                     Latin font {latin_family}",
                    case.name, case.exemplar,
                );
            }
        }
    }

    // Emoji resolves through the generic family.
    if ctx.covering_family(EMOJI).is_some() {
        let run = run_at(&runs, byte_of(PARAGRAPH, EMOJI));
        assert!(
            !run.has_notdef(),
            "emoji is covered and shapes without tofu"
        );
        if let (Some(emoji_head), Some(ui_head)) = (
            head(&ctx.generic_families(GenericFamily::Emoji)).map(str::to_owned),
            ui_head.clone(),
        ) && emoji_head != ui_head
        {
            assert_ne!(
                run.font_family.as_deref(),
                Some(latin_family.as_str()),
                "emoji has its own family {emoji_head} but shaped with the \
                 Latin font"
            );
        }
    } else {
        skip("Emoji", "no installed font covers the exemplar");
    }

    assert!(
        distinct.len() >= 2,
        "a multi-script paragraph resolves more than one font, got {distinct:?}"
    );
}

#[test]
fn m241_explicit_fallback_list_takes_precedence_over_the_system_chain() {
    let mut ctx = TextContext::new();
    let covering = ctx.covering_families('漢');
    let system_head = head(&ctx.system_fallback(Script::from_bytes(*b"Hani"))).map(str::to_owned);
    let Some(preferred) = covering
        .iter()
        .find(|family| Some(family.as_str()) != system_head.as_deref())
        .cloned()
    else {
        skip(
            "Han (CJK)",
            "the host resolves Han through one family only; precedence is unobservable",
        );
        return;
    };

    assert!(
        ctx.set_fallback_families([preferred.clone()]),
        "a new app list lands"
    );
    assert_eq!(
        ctx.fallback_families().first().map(String::as_str),
        Some(preferred.as_str()),
        "the list is reported in order"
    );
    assert_eq!(
        ctx.effective_fallback(Script::from_bytes(*b"Hani"))
            .first()
            .map(String::as_str),
        Some(preferred.as_str()),
        "the app list heads the effective chain"
    );

    let run = ctx
        .layout_runs("漢", 24.0, None)
        .into_iter()
        .find(|run| !run.text_range.is_empty())
        .expect("Han shapes");
    assert_eq!(
        run.font_family.as_deref(),
        Some(preferred.as_str()),
        "the explicit family wins over the system chain head {system_head:?}"
    );
    assert!(!run.has_notdef(), "the explicit family covers the run");

    assert!(ctx.clear_fallback_families(), "the list clears");
    assert_eq!(ctx.fallback_families().first(), None);
}

#[test]
fn m241_a_changed_app_list_invalidates_cached_shapes() {
    let mut ctx = TextContext::new();
    let _ = ctx.layout_text("cache me", 16.0, None);
    assert!(!ctx.cache().is_empty(), "the shape was cached");
    assert!(ctx.set_fallback_families(["Inter"]));
    assert!(
        ctx.cache().is_empty(),
        "the families are part of the shape: a list change drops the cache"
    );
    assert!(
        !ctx.set_fallback_families(["Inter"]),
        "an equal list lands nothing"
    );
}

#[test]
fn m241_multiscript_paragraph_snapshot_is_stable() {
    let mut harness = TestHarness::new(560.0, 160.0);
    let root = harness.mount(Column::new().boxed());
    let _ = harness.add_child(root, Label::new(PARAGRAPH).font_size(22.0).boxed());
    harness.settle();
    harness.snapshot("m241_multiscript_paragraph");
}
