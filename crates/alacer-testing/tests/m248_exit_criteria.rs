#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]
//! M248 exit criteria (§5, ADR-0246): i18n text performance.
//!
//! The shaping cache must key every input that changes a shape, and the W2
//! multi-script corpus must be published and gated. This suite pins:
//!
//! 1. the key names script, font (family/weight/style/variations), size,
//!    text and width — distinct inputs never share an entry;
//! 2. a repeat shape is an observable cache hit (the layout cache's stats);
//! 3. the W2 i18n cases are in `baselines.json` and under a regression gate
//!    in `contracts.json`, with the budget that prices the cache hit.

use alacer_text::TextContext;
use alacer_text::cache::{CacheKey, FontKey};
use serde_json::Value;

/// The mixed paragraph the W2 i18n corpus shapes (kept in step with
/// `crates/alacer-text/benches/layout.rs`).
const MIXED: &str = "Alacer shapes a mixed paragraph: 日本語のテキスト, العربية, \
                    emoji 🎉🌍 and back to Latin. Every run resolves its own font.";

/// The three sizes the corpus measures.
const SIZES: [u32; 3] = [12, 16, 24];

fn corpus() -> Value {
    serde_json::from_str(include_str!("../../../benchmarks/baselines/baselines.json"))
        .expect("baselines.json is valid JSON")
}

fn contracts() -> Value {
    serde_json::from_str(include_str!("../../../benchmarks/contracts.json"))
        .expect("contracts.json is valid JSON")
}

#[test]
fn the_key_names_script_font_size_text_and_width() {
    let font = FontKey::new(0x1111, 400, 0, 0);
    let other_font = FontKey::new(0x2222, 400, 0, 0);
    let key = |text: &str, size: f32, width: Option<f32>, font: FontKey| {
        CacheKey::with_font(text, size, width, font)
    };

    // Text is an input.
    assert_ne!(
        key("hello", 16.0, None, font),
        key("world", 16.0, None, font)
    );

    // Script is an input: two scripts in the same font never collide, and
    // the fingerprint itself differs (not just the text hash).
    let latin = key("abc", 16.0, None, font);
    let arabic = key("عربي", 16.0, None, font);
    assert_ne!(latin, arabic);
    assert_ne!(latin.script(), arabic.script());

    // Font is an input: two fonts for the same script never collide.
    assert_ne!(
        key("abc", 16.0, None, font),
        key("abc", 16.0, None, other_font)
    );

    // Every font field alone moves the key.
    assert_ne!(font, FontKey::new(0x2222, 400, 0, 0), "family");
    assert_ne!(font, FontKey::new(0x1111, 700, 0, 0), "weight");
    assert_ne!(font, FontKey::new(0x1111, 400, 1, 0), "style");
    assert_ne!(font, FontKey::new(0x1111, 400, 0, 7), "variations");

    // Size is an input: two sizes never collide.
    assert_ne!(key("abc", 16.0, None, font), key("abc", 17.0, None, font));

    // Layout width is an input: unbounded is not a bounded width.
    assert_ne!(
        key("abc", 16.0, None, font),
        key("abc", 16.0, Some(100.0), font)
    );
}

#[test]
fn a_repeat_shape_is_an_observable_cache_hit() {
    let mut ctx = TextContext::new();
    assert_eq!(ctx.cache().hits(), 0);
    assert_eq!(ctx.cache().misses(), 0);

    let first = ctx.layout_text(MIXED, 16.0, None);
    assert_eq!(ctx.cache().misses(), 1, "the first shape is a miss");
    assert_eq!(ctx.cache().hits(), 0);

    let second = ctx.layout_text(MIXED, 16.0, None);
    assert_eq!(first, second, "the hit serves the same layout");
    assert_eq!(ctx.cache().hits(), 1, "the repeat is a hit");
    assert_eq!(ctx.cache().misses(), 1, "and never a second miss");
    assert_eq!(ctx.cache().len(), 1, "one paragraph, one entry");
}

#[test]
fn the_w2_i18n_corpus_is_published_and_gated() {
    let corpus = corpus();
    let benches = corpus["benches"]
        .as_object()
        .expect("baselines carry a benches map");
    let contracts = contracts();
    let gates: Vec<&str> = contracts["regressions"]
        .as_array()
        .expect("contracts carry regressions")
        .iter()
        .filter_map(|gate| gate["baseline"].as_str())
        .collect();

    for size in SIZES {
        for case in ["shape_mixed", "cached_mixed"] {
            let id = format!("w2_i18n/{case}/{size}");
            assert!(benches.contains_key(&id), "{id} has a published baseline");
            assert!(gates.contains(&id.as_str()), "{id} has a regression gate");
        }
    }

    // The budget prices the cache hit against the cold shape on the same
    // corpus, so it is host-independent.
    let budget = contracts["budgets"]
        .as_array()
        .expect("contracts carry budgets")
        .iter()
        .find(|budget| budget["id"] == "w2_i18n_cache_hit_speedup")
        .expect("the W2 i18n cache-hit budget is published");
    assert_eq!(budget["numerator"], "w2_i18n/shape_mixed/16");
    assert_eq!(budget["denominator"], "w2_i18n/cached_mixed/16");
    assert_eq!(budget["op"], ">=");
}
