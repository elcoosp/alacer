#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]
//! M258 exit-criteria integration tests (§13.5/§14.3, G23, ADR-0247): the
//! idle RSS ceiling and cache eviction under pressure.
//!
//! M175 proved every bounded cache has a bound; M258 proves they stay
//! bounded when they are driven past it. This suite is the milestone's
//! data contract:
//!
//! 1. **the measured idle RSS** is recorded in `benchmarks/budgets.json`
//!    with its host fingerprint, command and host-scoped detail;
//! 2. **every cache evicts under pressure** — the shaping cache, the glyph
//!    coverage cache the atlas is packed from, the atlas's LRU book, the
//!    inspector rings, the editing history, and the arena's tombstoned
//!    slots — and the oldest entry is gone while the newest survives;
//! 3. **the total memory of the caches is bounded**: the retained entries
//!    never exceed the sum of the caches' own bounds, and a real soak keeps
//!    every cache at (never over) its cap.

use alacer_core::arena::Arena;
use alacer_core::history::EditHistory;
use alacer_core::inspect::{EdgeActivation, InspectEvent, InspectObserver};
use alacer_core::mask::Change;
use alacer_core::scene::GlyphKey;
use alacer_inspect::recorder::EDGE_RING_CAP;
use alacer_inspect::{CausalRecorder, WireEvent};
use alacer_testing::soak::{REDUCED_SOAK_FRAMES, run_soak};
use alacer_text::TextLayout;
use alacer_text::cache::{CacheKey, LayoutCache, Lru};
use alacer_text::raster::GlyphRasterizer;
use alacer_widgets::{BoxedWidget as _, Label};
use serde_json::Value;
use std::path::PathBuf;

fn workspace_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../")
        .canonicalize()
        .expect("workspace root resolves")
}

fn read(relative: &str) -> String {
    std::fs::read_to_string(workspace_root().join(relative))
        .unwrap_or_else(|error| panic!("{relative} is readable: {error}"))
}

/// The committed budget ledger, parsed from the workspace root.
fn ledger() -> Value {
    serde_json::from_str(&read("benchmarks/budgets.json")).expect("the budget ledger is valid JSON")
}

/// The idle-RSS row (exactly one, the checker enforces the same).
fn idle_rss(ledger: &Value) -> &Value {
    let rows = ledger["budgets"]
        .as_array()
        .expect("the ledger carries a budgets array");
    let matches: Vec<&Value> = rows
        .iter()
        .filter(|row| row["id"].as_str() == Some("idle_rss"))
        .collect();
    assert_eq!(matches.len(), 1, "one idle_rss row");
    matches[0]
}

/// A simulated memory budget: every cache charges its retained entries
/// against its own bound, and the aggregate may never exceed the sum of the
/// bounds. Filling a cache past its bound is the pressure; the cache's own
/// eviction is what keeps the charge under the bound.
struct Pressure {
    budget: usize,
    held: usize,
}

impl Pressure {
    fn new() -> Self {
        Self { budget: 0, held: 0 }
    }

    fn charge(&mut self, name: &str, held: usize, cap: usize) {
        assert!(
            held <= cap,
            "{name} retained {held} entries over its {cap} bound: the cache grew under pressure"
        );
        self.held += held;
        self.budget += cap;
        assert!(
            self.held <= self.budget,
            "the aggregate footprint exceeded the budget after charging {name}"
        );
    }
}

#[test]
fn m258_the_soak_keeps_every_cache_at_its_bound() {
    let report = run_soak(REDUCED_SOAK_FRAMES);
    assert_eq!(report.frames, REDUCED_SOAK_FRAMES);
    // The M175 contract, re-run here: arena steady state, both text caches at
    // (never over) their caps, every ring inside its cap, peak RSS bounded.
    report.assert_bounded();
    assert_eq!(
        report.text_cache.0, report.text_cache.1,
        "the shaping cache churned to its bound, not past it"
    );
    assert_eq!(
        report.raster_cache.0, report.raster_cache.1,
        "the coverage cache churned to its bound, not past it"
    );
}

#[test]
fn m258_idle_rss_is_recorded_with_its_host() {
    let ledger = ledger();
    let host = ledger["host"]["fingerprint"]
        .as_str()
        .expect("the ledger host fingerprint");
    let row = idle_rss(&ledger);
    assert_eq!(row["status"].as_str(), Some("measured"));
    assert_eq!(row["host"].as_str(), Some(host), "the row names its host");
    assert_eq!(row["unit"].as_str(), Some("MB"));
    assert_eq!(row["enforcement"].as_str(), Some("hard"));
    assert_eq!(row["target"].as_f64(), Some(40.0), "the §13.5 ceiling");
    assert!(
        row["value"].as_f64().is_some_and(|value| value > 0.0),
        "the row records a measured value"
    );
    assert!(
        row["command"]
            .as_str()
            .is_some_and(|command| command.contains("budget_probe")),
        "the row carries the probe command that produced it"
    );
    let detail = row["detail"].as_str().expect("the measured detail");
    assert!(detail.contains(host), "the detail labels the host");
    assert!(
        detail.contains("Apple M4"),
        "the detail names the machine, not just the fingerprint"
    );
}

#[test]
fn m258_idle_rss_is_under_the_40mb_ceiling_on_this_host() {
    let ledger = ledger();
    let row = idle_rss(&ledger);
    let target = row["target"].as_f64().expect("the target");
    let value = row["value"].as_f64().expect("the measured value");
    assert!(
        value < target,
        "idle RSS {value} MB is over the {target} MB ceiling on this host"
    );
}

#[test]
#[expect(
    clippy::too_many_lines,
    reason = "one eviction proof per cache, charged against one shared simulated budget (M258)"
)]
fn m258_every_cache_evicts_under_pressure_and_the_total_stays_bounded() {
    let mut pressure = Pressure::new();

    // The shaping cache: 200 distinct shapes into a bound of 8.
    let mut shaping = LayoutCache::new(8, 100);
    for index in 0..200 {
        shaping.put(
            CacheKey::new(&format!("pressure {index}"), 16.0, None),
            TextLayout::default(),
        );
    }
    assert_eq!(shaping.len(), shaping.capacity(), "held to the bound");
    assert!(
        shaping
            .get(&CacheKey::new("pressure 0", 16.0, None))
            .is_none(),
        "the oldest shape was evicted"
    );
    assert!(
        shaping
            .get(&CacheKey::new("pressure 199", 16.0, None))
            .is_some(),
        "the newest shape survived"
    );
    pressure.charge("shaping cache", shaping.len(), shaping.capacity());

    // The glyph coverage cache the atlas is packed from: 64 placements past
    // its cap. A miss on the oldest, a hit on the newest.
    let mut raster = GlyphRasterizer::new();
    let resolve = |_tag: u64| -> Option<(std::sync::Arc<[u8]>, u32)> { None };
    let cap = u32::try_from(raster.cache_capacity()).expect("the cap fits u32");
    for glyph in 0..cap + 64 {
        let _ = raster.rasterize(1, glyph, 16.0, &resolve);
    }
    assert_eq!(
        raster.cache_len(),
        raster.cache_capacity(),
        "held to the bound"
    );
    assert!(raster.cache_evictions() >= 64, "the bound took victims");
    let misses = raster.misses();
    let _ = raster.rasterize(1, 0, 16.0, &resolve);
    assert_eq!(raster.misses(), misses + 1, "the oldest placement is gone");
    let hits = raster.hits();
    let _ = raster.rasterize(1, cap - 1, 16.0, &resolve);
    assert_eq!(raster.hits(), hits + 1, "the newest placement survived");
    pressure.charge(
        "coverage cache",
        raster.cache_len(),
        raster.cache_capacity(),
    );

    // The atlas's LRU book under a key budget of 4: admit 10, evict to the
    // budget each time.
    let key = |glyph_id: u32| GlyphKey {
        font_id: 1,
        glyph_id,
        size_bits: 16.0_f32.to_bits(),
    };
    let key_budget = 4;
    let mut book = Lru::new();
    for glyph in 0..10 {
        book.admit(key(glyph));
        while book.len() > key_budget {
            let _ = book.evict_lru();
        }
    }
    assert_eq!(book.len(), key_budget, "the book is held to the key budget");
    assert_eq!(book.evict_lru(), Some(key(6)), "the coldest key went first");
    pressure.charge("atlas book", book.len(), key_budget);

    // The inspector rings: 50 edge facts past the ring's cap.
    let recorder = CausalRecorder::new("m258-rings");
    let mut handle = recorder.clone_handle();
    let overflow = 50;
    for binding in 0..u64::try_from(EDGE_RING_CAP + overflow).expect("fits u64") {
        handle.observe(InspectEvent::Edge(EdgeActivation {
            binding,
            signal: 1,
            node: alacer_core::arena::NodeId::allocate(),
            masks: Change::PAINT,
        }));
    }
    let edges = recorder.edges();
    assert_eq!(edges.len(), EDGE_RING_CAP, "the ring is bounded");
    assert_eq!(
        edges[0].binding,
        u64::try_from(overflow).expect("first survivor"),
        "the oldest facts were evicted"
    );
    let WireEvent::Stats { rings, .. } = recorder.stats() else {
        panic!("the stats answer");
    };
    let edge_row = rings
        .iter()
        .find(|row| row.name == "edges")
        .expect("the edge ring's row");
    assert_eq!(edge_row.evicted, u64::try_from(overflow).expect("count"));
    pressure.charge("edge ring", edge_row.held, edge_row.cap);

    // The editing history: capacity 3, six non-coalescing steps.
    let mut history = EditHistory::with_capacity(3);
    let mut text = String::new();
    for _ in 0..3 {
        let at = text.len();
        history.record(at, String::new(), "x".into(), (at, at), (at + 1, at + 1));
        text.push('x');
        let at = text.len() - 1;
        history.record(at, "x".into(), String::new(), (at, at + 1), (at, at));
        text.pop();
    }
    assert_eq!(history.undo_depth(), 3, "the journal is held to capacity");
    pressure.charge("editing history", history.undo_depth(), 3);
    let mut undos = 0;
    while history.undo(&mut text).is_some() {
        undos += 1;
    }
    assert_eq!(undos, 3, "only the retained steps are reachable");

    // The arena's tombstoned slots: 256 mounted children removed again.
    let mut arena = Arena::new();
    let root = arena.set_root(Label::new("pressure root").boxed());
    let baseline = arena.len();
    let mut children = Vec::new();
    for index in 0..256 {
        children.push(arena.add_child(root, Label::new(format!("child {index}")).boxed()));
    }
    assert_eq!(arena.len(), baseline + 256, "the children are live");
    let oldest = children[0];
    for child in children {
        arena.remove_subtree(child);
    }
    assert!(!arena.is_live(oldest), "the removed slot is not live");
    let slack = arena.len().max(64);
    assert!(
        arena.capacity() <= arena.len() + slack,
        "arena reserved {} slots for {} live nodes: tombstones were not reclaimed",
        arena.capacity(),
        arena.len()
    );
    pressure.charge("arena slots", arena.capacity(), arena.len() + slack);

    assert!(
        pressure.budget > 0,
        "every cache charged the simulated budget"
    );
    assert!(
        pressure.held <= pressure.budget,
        "the aggregate footprint stayed inside the sum of the bounds"
    );
}
