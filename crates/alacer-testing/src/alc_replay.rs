//! M179's shared `.alc` replay-parser driver: the invariant the
//! `alc_replay` fuzz target and the exit-criteria suite both drive.
//!
//! The input is arbitrary bytes read as a candidate `.alc` payload. Every
//! decoded input must satisfy the milestone's three rules:
//!
//! - **never panic** — malformed bytes are an ordinary answer, not a crash;
//! - **unknown versions are refused** — a payload whose header declares a
//!   schema other than [`crate::RECORDING_SCHEMA`] must come back as the
//!   named [`crate::RecordingRefusal::UnsupportedSchema`] refusal (an
//!   `Unsupported` error), decided before the step vocabulary parses;
//! - **a valid recording round-trips** — a payload that parses re-encodes
//!   and parses back equal, and replays deterministically: two replays of
//!   one recording on identically-assembled harnesses end in the same
//!   accessible frame content (pre-order role/label/bounds/value; arena ids
//!   are allocation order, not content, and are excluded).
//!
//! Replay is allowed to panic by design (a semantic step that no longer
//! resolves is a failing regression test, [`crate::Recording::replay`]),
//! so the driver contains it: a recording that no longer describes the
//! todo canon is an expected unwind, not a fuzz finding. Only the parser
//! and the round-trip are asserted.

use crate::{RECORDING_SCHEMA, Recording, RecordingRefusal, Step, TestHarness};
use alacer_core::passes::TreeSnapshot;
use std::panic::{AssertUnwindSafe, catch_unwind};

/// The largest viewport a replayed recording may name, per axis. A fuzz
/// input is untrusted: a huge or non-finite viewport would ask the harness
/// to allocate its pixmap, so it is not replayed at all.
const MAX_REPLAY_VIEWPORT: f32 = 800.0;

/// One replayed frame's content, in pre-order: what the tree says, without
/// the arena ids (which are allocation-order, not content, and so differ
/// between two otherwise identical harnesses).
type Frame = Vec<(
    alacer_core::Role,
    String,
    Option<alacer_core::geom::Rect>,
    Option<String>,
)>;

/// Projects a snapshot onto its comparable content.
fn frame_of(snapshot: &TreeSnapshot) -> Frame {
    snapshot
        .nodes
        .iter()
        .map(|node| {
            (
                node.role,
                node.label.clone(),
                node.bounds,
                node.value.clone(),
            )
        })
        .collect()
}

/// Drives one fuzz input through the `.alc` parser and replay path.
///
/// Non-UTF-8 bytes are uninteresting (not a failure): the format is JSON
/// text. Everything that does decode asserts the module's three rules.
///
/// # Panics
///
/// Panics when a decoded input breaks an invariant: a parsed recording is
/// not the supported version, does not round-trip exactly, or replays to
/// two different frames. Those are findings. A replay that no longer
/// resolves is contained, because it is a failing regression test by
/// design, not a parser bug.
pub fn drive_seed(data: &[u8]) {
    let Ok(text) = std::str::from_utf8(data) else {
        return;
    };
    // The header's claim, read independently of the parser under test: a
    // payload that *says* it is another version must be refused by version.
    // A header that does not parse (a duplicate `schema`, a wrong type) has
    // no unambiguous claim, so it makes no promise to check.
    let declared = declared_schema(text);

    match Recording::parse(text) {
        Ok(recording) => {
            assert_eq!(
                recording.schema, RECORDING_SCHEMA,
                "a parsed recording is always the supported version"
            );
            let reencoded = recording.to_json().expect("a parsed recording re-encodes");
            let reparsed = Recording::parse(&reencoded).expect("a re-encoded recording parses");
            assert_eq!(recording, reparsed, "the .alc round-trip is not exact");
            let _ = replay_twice(&recording);
        }
        Err(error) => {
            if declared.is_some_and(|schema| schema != RECORDING_SCHEMA) {
                assert_eq!(
                    error.kind(),
                    std::io::ErrorKind::Unsupported,
                    "an unknown version is a named refusal, not a parse error: {error}"
                );
                let refusal = error
                    .get_ref()
                    .and_then(|cause| cause.downcast_ref::<RecordingRefusal>());
                assert!(
                    matches!(refusal, Some(RecordingRefusal::UnsupportedSchema { .. })),
                    "the refusal is the named variant: {error:?}"
                );
            }
        }
    }
}

/// The header's declared schema, if the header is unambiguous.
///
/// The same shape the parser reads (`schema` required, unknown fields
/// ignored, a duplicate field an error), so the driver's expectation and the
/// parser's verdict are about the same claim.
fn declared_schema(text: &str) -> Option<u32> {
    #[derive(serde::Deserialize)]
    struct Declared {
        schema: u32,
    }
    serde_json::from_str::<Declared>(text)
        .ok()
        .map(|declared| declared.schema)
}

/// Replays `recording` twice and requires the two end frames to agree.
///
/// Returns the frame when the replay completed; `None` when the viewport is
/// outside the replayable bounds or the recording no longer describes the
/// todo canon (an expected unwind, not a finding).
fn replay_twice(recording: &Recording) -> Option<Frame> {
    let [width, height] = recording.viewport;
    let replayable = width.is_finite()
        && height.is_finite()
        && (1.0..=MAX_REPLAY_VIEWPORT).contains(&width)
        && (1.0..=MAX_REPLAY_VIEWPORT).contains(&height);
    if !replayable {
        return None;
    }
    let first = replay_once(recording);
    let second = replay_once(recording);
    if let (Some(first), Some(second)) = (&first, &second) {
        assert_eq!(first, second, "two replays of one recording diverged");
    }
    first
}

/// One replay of `recording` against a fresh todo canon, contained.
fn replay_once(recording: &Recording) -> Option<Frame> {
    // libFuzzer installs a panic hook that aborts the process, which would
    // defeat `catch_unwind`: a replay that no longer resolves is an
    // expected unwind (a failing regression test), not a fuzz finding. A
    // quiet hook for the duration contains it. The driver is a
    // single-threaded fuzz entry point; the hook is global.
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(|_| {}));
    let outcome = catch_unwind(AssertUnwindSafe(|| {
        let [width, height] = recording.viewport;
        let mut harness = TestHarness::new(width, height);
        let mut handles = alacer_widgets::todo_app(harness.pipeline_mut(), None);
        let _ = handles.rerender(harness.pipeline_mut());
        harness.settle();
        let mut hook = |harness: &mut TestHarness, _step: &Step| {
            let _ = handles.rerender(harness.pipeline_mut());
            harness.settle();
        };
        recording.replay_with(&mut harness, &mut hook);
        let snapshot = harness
            .pipeline()
            .a11y_snapshot()
            .cloned()
            .unwrap_or_default();
        frame_of(&snapshot)
    }));
    std::panic::set_hook(previous);
    outcome.ok()
}
