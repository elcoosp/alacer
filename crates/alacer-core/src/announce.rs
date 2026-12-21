//! The announcement seam (§11.6, ADR-0024): the app's voice in the a11y
//! tree.
//!
//! Screen readers speak the widget tree — but state changes that own no
//! widget ("Saved", "3 items left", "Connection lost") had no route. An
//! announcement is a **reserved live-region node** in pass 9's snapshot:
//! the same snapshot, the same delta, the same `Change::A11Y` currency as
//! every other a11y fact (axiom A1 — no second channel). The AT watches
//! the live region and speaks its content; the politeness is the node's
//! `aria-live` priority.
//!
//! The contract's rules:
//!
//! - **The region is always present.** The reserved node joins the
//!   snapshot from the first frame with an empty name, so announcing
//!   changes one node's delta and never the tree's shape — no
//!   `STRUCTURE` churn, no removals, no ghost ids.
//! - **Last write wins.** Rapid successive announcements replace the
//!   region's content — one batch, one spoken fact, never an unbounded
//!   queue inside a frame. An app that needs sequencing announces once
//!   per state change.
//! - **The same fact speaks once (M287).** Announcing the exact
//!   `(text, politeness)` pair the region already carries re-emits
//!   nothing: the region keeps its content, no a11y delta runs, and the
//!   AT is not made to repeat itself. The pair is remembered for the
//!   lifetime of the region's content — until a different act replaces
//!   it or the app clears it ([`PassPipeline::clear_announcement`]);
//!   after a clear the same text speaks again. A changed text replaces
//!   (last write wins) and a clear empties the region's name.
//! - **The live-region policy (M287).** The politeness decides the ARIA
//!   word: polite is `aria-live="polite"` with `role="status"`,
//!   non-atomic, relevant for additions and text; assertive is
//!   `aria-live="assertive"` with `role="alert"`, atomic, the same
//!   relevance. The sink maps the `Live` and `LiveAtomic` properties;
//!   AccessKit carries no `aria-relevant` property, so that word stays in
//!   the core snapshot and the policy alone (the M287 ADR records it).
//! - **Refuse, don't munge** (the M10 discipline): an empty or
//!   whitespace announcement is refused (`announce` returns `false`),
//!   and an announcement before a root exists is refused too — there is
//!   no tree to attach the region to, so there is nothing honest to
//!   ship. A refusal queues no masks: an idle frame.
//!
//! Two doors, one destination. Assembly sites and tests hold the pipeline
//! and call [`PassPipeline::announce`] directly; event handlers cannot
//! (widgets never touch the pipeline, axiom A1), so the ambient
//! [`announce`] fn queues the speech act on the calling thread and the
//! dispatching pipeline drains it at the next tick's start — the input
//! queue's shape (ADR-0014): push now, the tick routes, one frame.
//!
//! Since M33 the acts ride the causal log too (ADR-0039): every act the
//! pipeline answers streams one [`crate::inspect::AnnounceRecord`] — the
//! direct door's answers at the door, the push-side empty refusal on the
//! thread's trail below, the drain's batch answers at the tick's start —
//! the edit trail's shape (ADR-0037), dev-mode and bounded, silent while
//! nobody listens.
//!
//! [`PassPipeline::announce`]: crate::passes::PassPipeline::announce
//! [`PassPipeline::clear_announcement`]: crate::passes::PassPipeline::clear_announcement
//! [`announce`]: announce

use std::cell::Cell;
use std::cell::RefCell;
use std::collections::VecDeque;

use crate::inspect::{AnnounceOutcome, AnnounceRecord, AnnounceRefusal};

/// The reserved live-region node's identity: a tagged constant, not an
/// id-path fold — arena paths fold through [`crate::identity`]'s `FxHasher`
/// over short segment chains, and this ASCII marker ("ANNOUNCE") sits
/// outside every fold a real element path can produce. One node, one id,
/// stable for the process lifetime.
pub const ANNOUNCEMENT_NODE_HASH: u64 = 0x414E_4E4F_554E_4345; // "ANNOUNCE"

/// How urgently an assistive technology should speak the announcement
/// (ARIA `aria-live`, mirrored in core so the DAG stays adapter-free —
/// the same shape [`crate::widget::ScrollUnit`] rides).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Politeness {
    /// Speak at the next break — "Saved", counters, status lines.
    Polite,
    /// Interrupt now — "Connection lost", destructive-action confirmations.
    Assertive,
}

impl Politeness {
    /// Human-readable politeness, used by tracing fields and diagnostics.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Polite => "polite",
            Self::Assertive => "assertive",
        }
    }

    /// The M287 `aria-atomic` policy: whether the AT presents the whole
    /// region as one unit.
    ///
    /// An assertive announcement interrupts, so it is spoken whole
    /// (`true`): a partial alert ("... lost") would be worse than none.
    /// A polite announcement is a status line the AT may read piecemeal
    /// (`false`) — the ARIA default, and the honest shape for a counter
    /// that changes one digit at a time.
    #[must_use]
    pub const fn atomic(self) -> bool {
        matches!(self, Self::Assertive)
    }

    /// The M287 `aria-relevant` policy: which region mutations the AT
    /// treats as relevant.
    ///
    /// Every announcement is relevant for additions and text changes
    /// ([`Relevance::ADDITIONS_TEXT`], the ARIA default): the region's
    /// content is replaced, never removed by an announcement, so the
    /// removal token would describe a change the seam never makes.
    #[must_use]
    pub const fn relevance(self) -> Relevance {
        Relevance::ADDITIONS_TEXT
    }
}

/// Which mutations of a live region an assistive technology treats as
/// relevant (ARIA `aria-relevant`, the M287 policy): the tokens the region's
/// changes are announced for.
///
/// AccessKit 0.25.2 carries no `aria-relevant` property (the M287 ADR records
/// the gap), so this word rides the core snapshot and the announcement
/// policy alone; the platform AT hears the same content through the `Live`
/// property and the region's name changes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct Relevance {
    /// New content was added to the region.
    pub additions: bool,
    /// Existing text in the region changed.
    pub text: bool,
}

impl Relevance {
    /// The ARIA default (`additions text`) and the M287 policy: the two
    /// mutations an announcement makes.
    pub const ADDITIONS_TEXT: Self = Self {
        additions: true,
        text: true,
    };
}

/// An announcement awaiting its delta: the text the AT speaks and the
/// priority it carries. Stored on the pipeline, never on a widget — the
/// region is the app's, not a widget's.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct Announcement {
    /// The text the assistive technology speaks.
    pub text: String,
    /// The `aria-live` priority.
    pub politeness: Politeness,
}

impl Announcement {
    /// The M287 `aria-atomic` policy the announcement carries
    /// ([`Politeness::atomic`]): the whole region speaks as one unit for an
    /// assertive act, only the changed part for a polite one.
    #[must_use]
    pub const fn atomic(&self) -> bool {
        self.politeness.atomic()
    }

    /// The M287 `aria-relevant` policy the announcement carries
    /// ([`Politeness::relevance`]): additions and text changes.
    #[must_use]
    pub const fn relevance(&self) -> Relevance {
        self.politeness.relevance()
    }
}

thread_local! {
    /// The speech acts queued since the last tick drain — the handler side
    /// of the seam. Event handlers cannot hold the pipeline (widgets never
    /// touch it, axiom A1), so the ambient route queues like the input
    /// queue does (ADR-0014's shape) and the dispatching pipeline drains
    /// the last act at the next tick's start: a handler's speech act rides
    /// the same one-frame currency as its signal writes.
    static PENDING: RefCell<Vec<Announcement>> = const { RefCell::new(Vec::new()) };
}

/// Announces `text` to assistive technologies from an event handler (§11.6,
/// ADR-0024) — the clipboard-seam shape (ADR-0020): handlers cannot reach
/// the pipeline, so the speech act queues into this thread's pending slot
/// and the dispatching pipeline drains it at the next tick's start, into
/// the same reserved region [`PassPipeline::announce`] writes directly.
///
/// An empty or all-whitespace `text` speaks nothing and is refused here
/// (`false`, nothing queued) — and since M33 the refusal is a fact: it
/// notes one [`AnnounceRecord`] on this thread's announcement trail
/// (ADR-0039, bounded and silent while no observer listens), so a trail
/// reader sees the speech act that never reached the AT. The queue
/// accepts when a pipeline is absent — the drain, not the push, is where
/// a missing tree refuses (the same shape as an input queued for a node
/// that is gone by the tick).
///
/// [`PassPipeline::announce`]: crate::passes::PassPipeline::announce
/// [`AnnounceRecord`]: crate::inspect::AnnounceRecord
pub fn announce(text: impl Into<String>, politeness: Politeness) -> bool {
    let announcement = Announcement {
        text: text.into(),
        politeness,
    };
    if announcement.text.trim().is_empty() {
        tracing::trace!(
            target: "alacer::announce",
            "refused: an empty announcement speaks nothing"
        );
        note(AnnounceRecord {
            politeness,
            outcome: AnnounceOutcome::Refused(AnnounceRefusal::EmptyText),
        });
        return false;
    }
    PENDING.with(|slot| {
        tracing::trace!(
            target: "alacer::announce",
            politeness = announcement.politeness.name(),
            chars = announcement.text.len(),
            "announcement queued for the next tick"
        );
        slot.borrow_mut().push(announcement);
    });
    true
}

/// The dispatching pipeline's drain: every speech act queued on this
/// thread since the last tick, oldest first — the whole batch clears and
/// the last write wins (one region, one spoken fact), never an unbounded
/// queue inside a frame and never a stale act leaking into a later tick.
/// The replaced acts answer as [`AnnounceOutcome::Superseded`] records at
/// the drain (ADR-0039) — the batch's shape is the log's, not a silent
/// drop.
pub(crate) fn take_pending() -> Vec<Announcement> {
    PENDING.with(|slot| {
        let mut slot = slot.borrow_mut();
        std::mem::take(&mut *slot)
    })
}

/// The announcement trail's cap: facts carried per thread before the
/// oldest evicts — the §14.3 bounded rule applied to the echo (a devtools
/// log, not a frame-budget liability; the edit trail's order, ADR-0037).
pub(crate) const ANNOUNCE_TRAIL_CAP: usize = 256;

thread_local! {
    /// Whether the trail notes facts: enabled by the dispatching pipeline
    /// when a devtools observer installs ([`crate::passes`]
    /// `PassPipeline::set_observer`), off otherwise — the disabled trail
    /// costs one branch per act (the A7 idle contract).
    static TRAIL_ENABLED: Cell<bool> = const { Cell::new(false) };
    /// The facts queued since the last tick drain — the push side of the
    /// seam, bounded by [`ANNOUNCE_TRAIL_CAP`] with oldest-first eviction,
    /// so a refusal queued where no pipeline will ever drain still
    /// terminates.
    static TRAIL: RefCell<VecDeque<AnnounceRecord>> = const { RefCell::new(VecDeque::new()) };
}

/// Enables or disables the announcement trail (the pipeline's side of the
/// seam: `PassPipeline::set_observer` turns it on when a devtools observer
/// installs). Disabling never clears the queue — the drain owns that.
pub(crate) fn set_announce_trail_enabled(enabled: bool) {
    TRAIL_ENABLED.with(|slot| slot.set(enabled));
}

/// Notes one speech-act fact on this thread's trail (the push side of the
/// seam): a no-op while the trail is disabled, an oldest-evicting push
/// while it rides.
fn note(record: AnnounceRecord) {
    TRAIL_ENABLED.with(|enabled| {
        if !enabled.get() {
            return;
        }
        tracing::trace!(
            target: "alacer::announce",
            politeness = record.politeness.name(),
            outcome = record.outcome.name(),
            "announcement fact queued for the next tick"
        );
        TRAIL.with(|slot| {
            let mut queue = slot.borrow_mut();
            if queue.len() >= ANNOUNCE_TRAIL_CAP {
                queue.pop_front();
            }
            queue.push_back(record);
        });
    });
}

/// The dispatching pipeline's drain: every fact queued on this thread
/// since the last tick, oldest first — the whole queue clears (a fact
/// streams once), the records then riding the observer as
/// `InspectEvent::Announce`.
pub(crate) fn take_announce_trail() -> Vec<AnnounceRecord> {
    TRAIL.with(|slot| slot.borrow_mut().drain(..).collect())
}

#[cfg(test)]
mod tests {
    use super::{
        ANNOUNCEMENT_NODE_HASH, Announcement, Politeness, Relevance, announce, take_announce_trail,
        take_pending,
    };

    #[test]
    fn politeness_names_itself() {
        assert_eq!(Politeness::Polite.name(), "polite");
        assert_eq!(Politeness::Assertive.name(), "assertive");
    }

    #[test]
    fn the_m287_policy_table_is_polite_status_and_assertive_alert() {
        // The policy table (M287): politeness decides the ARIA word.
        assert!(
            !Politeness::Polite.atomic(),
            "a status line may be read piecemeal"
        );
        assert!(Politeness::Assertive.atomic(), "an alert is spoken whole");
        assert_eq!(
            Politeness::Polite.relevance(),
            Relevance::ADDITIONS_TEXT,
            "additions and text changes, the ARIA default"
        );
        assert_eq!(Politeness::Assertive.relevance(), Relevance::ADDITIONS_TEXT);
        let announcement = Announcement {
            text: "Connection lost".to_string(),
            politeness: Politeness::Assertive,
        };
        assert!(announcement.atomic());
        assert_eq!(announcement.relevance(), Relevance::ADDITIONS_TEXT);
    }

    #[test]
    fn the_reserved_hash_is_the_documented_marker() {
        assert_eq!(ANNOUNCEMENT_NODE_HASH, 0x414E_4E4F_554E_4345);
        let announcement = Announcement {
            text: "Saved".to_string(),
            politeness: Politeness::Polite,
        };
        assert_eq!(announcement.text, "Saved");
    }

    #[test]
    fn the_queued_route_refuses_the_empty_and_drains_last_write_wins() {
        // Empty text speaks nothing: refused here, nothing queued.
        assert!(!announce("", Politeness::Polite));
        assert!(!announce("  ", Politeness::Polite));
        assert!(take_pending().is_empty(), "a refusal queues nothing");

        // Two queued acts, one drain, last write wins (the replace rule):
        // the whole batch drains, the drain answers the replaced acts.
        assert!(announce("Saved", Politeness::Polite));
        assert!(announce("3 items left", Politeness::Assertive));
        let drained = take_pending();
        assert_eq!(drained.len(), 2, "the whole batch drains");
        assert_eq!(drained[0].text, "Saved");
        assert_eq!(drained[1].text, "3 items left");
        assert_eq!(drained[1].politeness, Politeness::Assertive);
        assert!(take_pending().is_empty(), "the batch clears");
    }

    #[test]
    fn the_disabled_trail_notes_nothing_and_the_drain_empties_it() {
        // The disabled trail (the default): the empty refusal answers
        // exactly as before — the fact notes nowhere (the A7 idle
        // contract, one branch per act).
        assert!(!announce("", Politeness::Polite));
        assert!(
            take_announce_trail().is_empty(),
            "the disabled trail carries nothing"
        );
    }
}
