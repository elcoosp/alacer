#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]
//! M287 exit-criteria integration tests (ADR-0221): announcement quality.
//!
//! The AT-loop format from M283 ([`alacer_testing::at_loop`]) is the
//! vehicle: an `Announce` step now reads the live region back the way an
//! AT consumes it (the `Live` property, the status/alert role pairing, the
//! `LiveAtomic` flag and the core policy words), a duplicate of the
//! region's current `(text, politeness)` pair collapses instead of
//! speaking twice, an assertive act interrupts as an alert, a rapid
//! sequence drains last-write-wins, and a clear forgets the dedup pair.
//!
//! No live screen-reader session runs here: this is the headless proxy the
//! roadmap's `[H]` leg lands (roadmap §7). The live matrix stays separate
//! recorded evidence, and the ADR labels it blocked rather than faked.

use alacer_core::announce::Politeness;
use alacer_testing::at_loop::{AtScript, Pattern, Step, run};

/// The politeness policy table and the dedup, in one session: a polite
/// status, its duplicate (collapsed), the same text as an assertive alert
/// (a different key, so it speaks), that alert's duplicate (collapsed),
/// then a changed text (last write wins).
static POLITENESS_AND_DEDUP: &[Step] = &[
    Step::Announce {
        text: "Saved",
        politeness: Politeness::Polite,
    },
    Step::AnnounceDuplicate {
        text: "Saved",
        politeness: Politeness::Polite,
    },
    Step::Announce {
        text: "Saved",
        politeness: Politeness::Assertive,
    },
    Step::AnnounceDuplicate {
        text: "Saved",
        politeness: Politeness::Assertive,
    },
    Step::Announce {
        text: "3 items left",
        politeness: Politeness::Polite,
    },
];

/// Several acts queued before one settle: the drain's batch keeps the last
/// act, so the region ends on the assertive text, never an earlier one.
static RAPID_SEQUENCE: &[Step] = &[Step::AnnounceSequence {
    acts: &[
        ("Saved", Politeness::Polite),
        ("3 items left", Politeness::Polite),
        ("Connection lost", Politeness::Assertive),
    ],
}];

/// A clear removes the content and forgets the dedup pair: the same text
/// speaks again after it.
static CLEAR_FORGETS_THE_PAIR: &[Step] = &[
    Step::Announce {
        text: "Saved",
        politeness: Politeness::Polite,
    },
    Step::AnnounceDuplicate {
        text: "Saved",
        politeness: Politeness::Polite,
    },
    Step::ClearAnnouncement,
    Step::Announce {
        text: "Saved",
        politeness: Politeness::Polite,
    },
];

/// Runs one script on the form fixture (the announcement region is the
/// pipeline's, so the fixture shape only has to mount a root).
fn run_script(name: &'static str, steps: &'static [Step]) {
    let _guard = alacer_core::flux::batch_test_lock();
    let script = AtScript {
        name,
        pattern: Pattern::Form,
        steps,
    };
    run(&script).unwrap_or_else(|failure| panic!("{failure}"));
}

/// Announcing reads back the live-region properties: `Live` follows the
/// politeness, the role follows the ARIA pairing, `LiveAtomic` follows the
/// M287 policy, and duplicate pairs collapse.
#[test]
fn m287_an_announce_reads_back_the_live_region_properties() {
    run_script("m287-politeness-and-dedup", POLITENESS_AND_DEDUP);
}

/// The same `(text, politeness)` pair twice in a row re-emits nothing: the
/// region keeps its content and the AT is not made to double-speak.
#[test]
fn m287_duplicate_announcements_collapse() {
    run_script("m287-duplicate", &POLITENESS_AND_DEDUP[..2]);
}

/// An assertive announcement interrupts as an alert (`role="alert"`,
/// `aria-live="assertive"`, atomic), where a polite one is a non-atomic
/// status.
#[test]
fn m287_assertive_interrupts_as_an_alert() {
    run_script(
        "m287-assertive",
        &[
            Step::Announce {
                text: "Connection lost",
                politeness: Politeness::Assertive,
            },
            Step::Announce {
                text: "Reconnected",
                politeness: Politeness::Polite,
            },
        ],
    );
}

/// A rapid sequence ends with the last text: one batch, one spoken fact.
#[test]
fn m287_a_rapid_sequence_ends_with_the_last_text() {
    run_script("m287-rapid", RAPID_SEQUENCE);
}

/// Clearing removes the content and resets the dedup lifetime: the same
/// pair is fresh afterwards.
#[test]
fn m287_a_clear_forgets_the_dedup_pair() {
    run_script("m287-clear", CLEAR_FORGETS_THE_PAIR);
}
