#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]
//! M176 exit-criteria integration tests (§5, ADR-0187): the seeded event
//! monkey.
//!
//! The monkey drives random storms of pointer moves/presses/wheel, key
//! presses/releases, IME preedit/commit, a11y action asks and OS-setting
//! flips through the real pipeline on a mounted app, and audits four
//! invariants after every event: mask conservation (a frame drains exactly
//! the masks queued before it, and a settled tree holds none), focus
//! validity (the focused node and every candidate are live and focusable),
//! a11y consistency (a well-formed tree; an ask consumed exactly when its
//! kind is advertised) and arena liveness (no dangling links, no orphans,
//! finite bounds).
//!
//! The corpus is seeded: `SEED_BASE + index`. The default is 32 seeds of
//! 500 events; `ALACER_MONKEY_SEEDS` / `ALACER_MONKEY_EVENTS` deepen it. A
//! failure names the seed that replays it.

use alacer_testing::monkey::{MonkeyConfig, SEED_BASE, run, run_seed};

/// The milestone's gate: the documented seed corpus runs clean, and every
/// event kind is actually exercised by it (a corpus that decayed into
/// pointer-only storms would pass vacuously).
#[test]
fn m176_the_seeded_monkey_corpus_is_green() {
    let config = MonkeyConfig::default();
    let started = std::time::Instant::now();
    let reports = run(config);
    let elapsed = started.elapsed();
    println!(
        "M176 monkey: {} seeds x {} events, {} frames, in {elapsed:?}",
        config.seeds,
        config.events,
        reports.iter().map(|report| report.ticks).sum::<u64>(),
    );
    assert_eq!(reports.len(), usize::try_from(config.seeds).unwrap());
    for (index, report) in reports.iter().enumerate() {
        assert_eq!(report.seed, SEED_BASE + u64::try_from(index).unwrap());
        assert_eq!(report.events, config.events);
        assert!(report.ticks > 0, "seed {:#x} ticked nothing", report.seed);
    }
    for (name, count) in [
        (
            "pointer",
            reports.iter().map(|r| r.pointer_events).sum::<u64>(),
        ),
        ("key", reports.iter().map(|r| r.key_events).sum::<u64>()),
        ("ime", reports.iter().map(|r| r.ime_events).sum::<u64>()),
        ("a11y", reports.iter().map(|r| r.a11y_asks).sum::<u64>()),
        (
            "settings",
            reports.iter().map(|r| r.setting_flips).sum::<u64>(),
        ),
    ] {
        assert!(count > 0, "the corpus never drew a {name} event");
    }
    assert!(
        reports.iter().map(|r| r.landed_setting_flips).sum::<u64>() > 0,
        "the corpus never landed a setting flip"
    );
}

/// Determinism: a seed replays its exact storm, the fingerprint included.
#[test]
fn m176_one_seed_replays_exactly() {
    let first = run_seed(SEED_BASE, 120);
    let second = run_seed(SEED_BASE, 120);
    assert_eq!(first, second, "the same seed is the same storm");
    let other = run_seed(SEED_BASE + 1, 120);
    assert_ne!(
        first.fingerprint, other.fingerprint,
        "different seeds leave different states"
    );
}
