//! Chrome Trace Event Format export of the recorded frame journal (M262,
//! ADR-0190).
//!
//! The inspector's rings already hold everything a frame cost: each
//! [`RecordedFrame`] carries the frame summary with its per-pass ledger
//! (the same spans the pipeline emits on the `alacer::pass` target). This
//! module turns that journal into the JSON Chrome's `chrome://tracing` and
//! Perfetto read: one complete (`ph: "X"`) event per frame and per pass,
//! nested on one thread lane, with the metadata (`ph: "M"`) events that
//! name the process and thread.
//!
//! The journal carries durations, not absolute instants, so the export
//! lays the frames on a synthetic monotonic timeline: each frame starts
//! where the previous one ended, and its passes are laid out inside it in
//! ledger order. Timestamps are Chrome's microseconds; a pass that did no
//! work still exports with duration zero (the ledger's own honesty when
//! timings are off), never a negative duration.

use crate::recorder::RecordedFrame;
use serde_json::{Value, json};

/// The process id every exported event carries (Chrome's `pid`).
pub const TRACE_PROCESS_ID: u64 = 1;

/// The thread id every exported event carries (Chrome's `tid`): the
/// pipeline's frame thread, the lane the nested frame and pass events share.
pub const TRACE_THREAD_ID: u64 = 1;

/// The unit the exported timestamps are in (`displayTimeUnit`): Alacer's
/// ledger measures nanoseconds, Chrome reads microseconds.
pub const TRACE_DISPLAY_TIME_UNIT: &str = "ms";

/// Nanoseconds to Chrome's microsecond timestamp.
///
/// Chrome's timestamps are JSON numbers (f64), so the conversion is the
/// format's, not a measurement: sub-microsecond precision beyond f64's
/// mantissa is far below what a frame profile resolves.
#[expect(
    clippy::cast_precision_loss,
    reason = "the Chrome trace format carries timestamps as JSON numbers; the conversion is the format's"
)]
fn micros(nanos: u64) -> f64 {
    nanos as f64 / 1_000.0
}

/// One metadata (`ph: "M"`) event: the process or thread name Chrome shows
/// beside the lane.
fn metadata(name: &str, args: &Value) -> Value {
    json!({
        "name": name,
        "ph": "M",
        "pid": TRACE_PROCESS_ID,
        "tid": TRACE_THREAD_ID,
        "args": args,
    })
}

/// The Chrome Trace Event Format document for a recorded frame journal:
/// `{"traceEvents": [...], "displayTimeUnit": "ms"}`.
///
/// Every frame exports as a complete event named `frame`; every pass in
/// its ledger exports nested inside it under the pass's contract name
/// ([`alacer_core::passes::PassKind::name`]). Both carry `ts`/`dur` in
/// microseconds, `pid`/`tid`, and the `args` that name what the event was
/// (the frame number, the pass's `ran` verdict). The document opens in
/// `chrome://tracing` and Perfetto as-is.
#[must_use]
pub fn chrome_trace(frames: &[RecordedFrame]) -> Value {
    let mut events = Vec::new();
    events.push(metadata("process_name", &json!({ "name": "alacer" })));
    events.push(metadata("thread_name", &json!({ "name": "main" })));

    let mut cursor_nanos = 0_u64;
    for frame in frames {
        let summary = &frame.summary;
        let passes_nanos: u64 = summary
            .passes
            .iter()
            .map(|pass| pass.nanos)
            .fold(0, u64::saturating_add);
        let frame_nanos = summary.total_nanos.max(passes_nanos);
        let frame_start = cursor_nanos;

        events.push(json!({
            "name": "frame",
            "cat": "frame",
            "ph": "X",
            "ts": micros(frame_start),
            "dur": micros(frame_nanos),
            "pid": TRACE_PROCESS_ID,
            "tid": TRACE_THREAD_ID,
            "args": {
                "number": summary.number,
                "layout_ran": summary.layout_ran,
                "paint_ran": summary.paint_ran,
                "a11y_ran": summary.a11y_ran,
                "focus_changed": summary.focus_changed,
                "degradation_step": summary.degradation_step.name(),
                "dirty_nodes": summary.dirty.len(),
                "dirty_truncated": summary.dirty_truncated,
                "a11y_updated": summary.a11y_updated,
                "a11y_removed": summary.a11y_removed,
            },
        }));

        let mut pass_cursor = frame_start;
        for pass in &summary.passes {
            events.push(json!({
                "name": pass.kind.name(),
                "cat": "pass",
                "ph": "X",
                "ts": micros(pass_cursor),
                "dur": micros(pass.nanos),
                "pid": TRACE_PROCESS_ID,
                "tid": TRACE_THREAD_ID,
                "args": {
                    "pass": pass.kind.name(),
                    "ran": pass.ran,
                },
            }));
            pass_cursor = pass_cursor.saturating_add(pass.nanos);
        }

        cursor_nanos = frame_start.saturating_add(frame_nanos);
    }

    json!({
        "traceEvents": events,
        "displayTimeUnit": TRACE_DISPLAY_TIME_UNIT,
    })
}
