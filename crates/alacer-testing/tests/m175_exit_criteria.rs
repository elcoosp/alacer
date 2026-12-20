#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]
//! M175 exit-criteria integration tests (§5, ADR-0185): soak and leak.
//!
//! Two halves, one gate:
//!
//! 1. **The soak** drives the real headless pipeline for the milestone's
//!    time-compressed run (ten million frames; the debug default is the
//!    documented reduced count, `ALACER_SOAK_FRAMES` overrides). Every
//!    bounded cache is churned by the same run: mount/unmount churn (the
//!    arena), in-place patches (the shaping cache and the glyph coverage
//!    cache), scrolling, focus walks, and text edits (the edit history and
//!    the inspector rings). The report asserts the steady state.
//! 2. **The eviction proofs** fill each cache past its bound and prove the
//!    oldest entry left: the shaping cache, the glyph coverage cache the
//!    atlas is packed from (plus the atlas's own LRU book), the inspector
//!    rings, and the editing history.
//!
//! Every test runs the real pipeline (A4): real layout, real paint through
//! the harness, real recorder rings.

use alacer_core::arena::NodeId;
use alacer_core::history::EditHistory;
use alacer_core::inspect::{EdgeActivation, InspectEvent, InspectObserver};
use alacer_core::mask::Change;
use alacer_core::scene::GlyphKey;
use alacer_inspect::recorder::EDGE_RING_CAP;
use alacer_inspect::{CausalRecorder, WireEvent};
use alacer_testing::soak::{run_soak, soak_frames};
use alacer_text::TextLayout;
use alacer_text::cache::{CacheKey, LayoutCache, Lru};
use alacer_text::raster::GlyphRasterizer;

/// The soak: the milestone's frame count, every cache bounded after it.
#[test]
fn m175_ten_million_frame_soak_stays_bounded() {
    let frames = soak_frames();
    let report = run_soak(frames);
    println!(
        "M175 soak: {} frames in {:?}, peak RSS {:?}, arena {}/{} live, reserved {}, text {}/{}, coverage {}/{}",
        report.frames,
        report.elapsed,
        report.peak_rss_bytes,
        report.arena_nodes,
        report.arena_baseline,
        report.arena_capacity,
        report.text_cache.0,
        report.text_cache.1,
        report.raster_cache.0,
        report.raster_cache.1
    );
    assert_eq!(report.frames, frames);
    report.assert_bounded();
}

/// The shaping cache: past its hard capacity the oldest key is evicted,
/// never silently grown.
#[test]
fn m175_shaping_cache_evicts_the_oldest() {
    let mut cache = LayoutCache::new(2, 100);
    let a = CacheKey::new("a", 16.0, None);
    let b = CacheKey::new("b", 16.0, None);
    let c = CacheKey::new("c", 16.0, None);
    cache.put(a, TextLayout::default());
    cache.put(b, TextLayout::default());
    cache.put(c, TextLayout::default());
    assert_eq!(cache.len(), cache.capacity(), "hard capacity enforced");
    assert!(cache.get(&c).is_some(), "the newest survives");
    assert!(cache.get(&a).is_none(), "the oldest was evicted");
}

/// The glyph coverage cache that feeds the atlas: past its bound the
/// oldest placement is evicted (the newest stays a hit), and the atlas's
/// own LRU book takes the least-recently-used key first.
#[test]
fn m175_glyph_atlas_cache_evicts_the_oldest() {
    // The cache the atlas is packed from.
    let mut raster = GlyphRasterizer::new();
    let resolve = |_tag: u64| -> Option<(std::sync::Arc<[u8]>, u32)> { None };
    let cap = u32::try_from(raster.cache_capacity()).expect("the cap fits u32");
    for glyph in 0..cap {
        let _ = raster.rasterize(1, glyph, 16.0, &resolve);
    }
    assert_eq!(raster.cache_len(), raster.cache_capacity(), "at its cap");
    let _ = raster.rasterize(1, cap, 16.0, &resolve);
    assert_eq!(raster.cache_len(), raster.cache_capacity(), "still bounded");
    assert!(raster.cache_evictions() > 0, "the bound took a victim");
    let misses = raster.misses();
    let _ = raster.rasterize(1, 0, 16.0, &resolve);
    assert_eq!(raster.misses(), misses + 1, "the oldest was evicted");
    let hits = raster.hits();
    let _ = raster.rasterize(1, cap - 1, 16.0, &resolve);
    assert_eq!(raster.hits(), hits + 1, "the newest stayed resident");

    // The atlas's book: a key budget, the coldest key evicted first.
    let key = |glyph_id: u32| GlyphKey {
        font_id: 1,
        glyph_id,
        size_bits: 16.0_f32.to_bits(),
    };
    let mut book = Lru::new();
    for glyph in 0..4 {
        book.admit(key(glyph));
    }
    assert!(book.touch(&key(1)), "a hit refreshes the stamp");
    assert_eq!(book.evict_lru(), Some(key(0)), "the coldest goes first");
    assert_eq!(book.evict_lru(), Some(key(2)));
    assert_eq!(book.evict_lru(), Some(key(3)));
    assert_eq!(
        book.evict_lru(),
        Some(key(1)),
        "the touched key outlived them"
    );
    assert_eq!(book.evict_lru(), None, "an empty book refuses");
    assert_eq!(book.evictions(), 4, "every policy eviction counted");
}

/// The inspector rings: past their cap the oldest fact is evicted and the
/// loss is counted on the stats answer.
#[test]
fn m175_inspector_rings_evict_the_oldest() {
    let recorder = CausalRecorder::new("m175-rings");
    let mut handle = recorder.clone_handle();
    let overflow = 50;
    for binding in 0..u64::try_from(EDGE_RING_CAP + overflow).expect("fits u64") {
        handle.observe(InspectEvent::Edge(EdgeActivation {
            binding,
            signal: 1,
            node: NodeId::allocate(),
            masks: Change::PAINT,
        }));
    }
    let edges = recorder.edges();
    assert_eq!(edges.len(), EDGE_RING_CAP, "the ring is bounded");
    assert_eq!(
        edges[0].binding,
        u64::try_from(overflow).expect("first survivor"),
        "the oldest entries were evicted"
    );
    let WireEvent::Stats { rings, .. } = recorder.stats() else {
        panic!("the stats answer");
    };
    let row = rings
        .iter()
        .find(|row| row.name == "edges")
        .expect("the edge ring's row");
    assert_eq!(row.held, EDGE_RING_CAP);
    assert_eq!(row.cap, EDGE_RING_CAP);
    assert_eq!(
        row.evicted,
        u64::try_from(overflow).expect("eviction count"),
        "the loss is named, not silent"
    );
}

/// The editing history: past its capacity the oldest step is evicted, so
/// undo can only walk back the bound's worth.
#[test]
fn m175_edit_history_evicts_the_oldest() {
    let mut history = EditHistory::with_capacity(3);
    let mut text = String::new();
    // Six non-coalescing steps: an insert then a delete at the tail, so
    // every record opens a fresh entry (the pure-append rule folds only
    // consecutive insertions).
    for _ in 0..3 {
        let at = text.len();
        history.record(at, String::new(), "x".into(), (at, at), (at + 1, at + 1));
        text.push('x');
        let at = text.len() - 1;
        history.record(at, "x".into(), String::new(), (at, at + 1), (at, at));
        text.pop();
    }
    assert_eq!(history.undo_depth(), 3, "the journal is held to capacity");
    let mut undos = 0;
    while history.undo(&mut text).is_some() {
        undos += 1;
    }
    assert_eq!(undos, 3, "only the retained steps are reachable");
    assert!(!history.can_undo(), "the evicted steps are gone");
}
