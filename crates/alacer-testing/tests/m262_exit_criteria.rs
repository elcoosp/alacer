#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]
//! M262 exit criteria (§5, ADR-0190): the tracing/profiler polish is real.
//!
//! Three facts are pinned:
//!
//! 1. the pipeline emits a named span for every phase — the frame, the
//!    input drain, the a11y sink's emit, and all ten pass kinds — with the
//!    fields a profiler reads (node count, masks consumed, ran, elapsed);
//! 2. the frame journal exports as a valid Chrome Trace Event Format
//!    document: `X`/`M` events, `pid`/`tid`, microsecond timestamps, and
//!    every duration non-negative;
//! 3. the exported pass phases cover all ten pass kinds, so the trace is
//!    the whole pass contract, not a subset.

use alacer_core::events::PointerEvent;
use alacer_core::geom::Point;
use alacer_core::passes::PassKind;
use alacer_core::widget::Role;
use alacer_inspect::wire::{ClientMessage, WireEvent};
use alacer_inspect::{CausalRecorder, chrome_trace};
use alacer_testing::TestHarness;
use alacer_widgets::{BoxedWidget as _, Button, Column};
use std::collections::BTreeSet;
use std::sync::{Arc, Mutex};
use tracing::field::{Field, Visit};
use tracing::span::{Attributes, Id, Record};
use tracing::{Event, Metadata, Subscriber};

/// One span the collector saw: its name, target, and recorded fields.
#[derive(Debug, Clone, Default)]
struct SpanRecord {
    name: String,
    target: String,
    fields: Vec<(String, String)>,
}

impl SpanRecord {
    /// The last recorded value of `name` (later records override earlier).
    fn field(&self, name: &str) -> Option<&str> {
        self.fields
            .iter()
            .rev()
            .find(|(key, _)| key == name)
            .map(|(_, value)| value.as_str())
    }
}

/// The field visitor: flattens every recorded value into name/value pairs.
struct FieldVisitor<'a>(&'a mut Vec<(String, String)>);

impl Visit for FieldVisitor<'_> {
    fn record_debug(&mut self, field: &Field, value: &dyn std::fmt::Debug) {
        self.0
            .push((field.name().to_string(), format!("{value:?}")));
    }

    fn record_str(&mut self, field: &Field, value: &str) {
        self.0.push((field.name().to_string(), value.to_string()));
    }

    fn record_u64(&mut self, field: &Field, value: u64) {
        self.0.push((field.name().to_string(), value.to_string()));
    }

    fn record_i64(&mut self, field: &Field, value: i64) {
        self.0.push((field.name().to_string(), value.to_string()));
    }

    fn record_bool(&mut self, field: &Field, value: bool) {
        self.0.push((field.name().to_string(), value.to_string()));
    }

    fn record_f64(&mut self, field: &Field, value: f64) {
        self.0.push((field.name().to_string(), value.to_string()));
    }
}

/// A subscriber that records every span the pipeline opens.
#[derive(Clone, Default)]
struct Collector {
    spans: Arc<Mutex<Vec<SpanRecord>>>,
}

impl Collector {
    fn records(&self) -> Vec<SpanRecord> {
        self.spans.lock().unwrap().clone()
    }
}

impl Subscriber for Collector {
    fn enabled(&self, _metadata: &Metadata<'_>) -> bool {
        true
    }

    fn new_span(&self, attrs: &Attributes<'_>) -> Id {
        let mut fields = Vec::new();
        attrs.record(&mut FieldVisitor(&mut fields));
        let mut spans = self.spans.lock().unwrap();
        spans.push(SpanRecord {
            name: attrs.metadata().name().to_string(),
            target: attrs.metadata().target().to_string(),
            fields,
        });
        Id::from_u64(u64::try_from(spans.len()).unwrap_or(u64::MAX))
    }

    fn record(&self, span: &Id, values: &Record<'_>) {
        let mut fields = Vec::new();
        values.record(&mut FieldVisitor(&mut fields));
        let mut spans = self.spans.lock().unwrap();
        let index = usize::try_from(span.into_u64())
            .ok()
            .and_then(|id| id.checked_sub(1));
        if let Some(record) = index.and_then(|index| spans.get_mut(index)) {
            record.fields.extend(fields);
        }
    }

    fn record_follows_from(&self, _span: &Id, _follows: &Id) {}

    fn event(&self, _event: &Event<'_>) {}

    fn enter(&self, _span: &Id) {}

    fn exit(&self, _span: &Id) {}
}

/// The ten pass kinds of the contract: the tick's eight plus the two
/// dispatch-driven entry points.
fn every_pass() -> Vec<PassKind> {
    let mut kinds = PassKind::tick_order().to_vec();
    kinds.push(PassKind::Event);
    kinds.push(PassKind::Action);
    kinds
}

/// Runs a short app under the span collector: mount, settle, one queued
/// pointer event (the input drain), one AT press (the action pass), and a
/// final frame. Returns the recorded frames and spans.
fn run_app() -> (
    Vec<alacer_inspect::recorder::RecordedFrame>,
    Vec<SpanRecord>,
) {
    let collector = Collector::default();
    let frames = tracing::subscriber::with_default(collector.clone(), || {
        let mut harness = TestHarness::new(320.0, 200.0);
        let root = harness.mount(Column::new().padding(8.0).boxed());
        let _button = harness.add_child(root, Button::new("Press").boxed());
        harness.pipeline_mut().set_timings(true);
        let recorder = CausalRecorder::new("m262");
        harness
            .pipeline_mut()
            .set_observer(Box::new(recorder.clone_handle()));
        harness.settle();
        harness.queue_pointer(PointerEvent::Move {
            position: Point::new(10.0, 10.0),
        });
        harness.tick();
        harness.press(Role::Button, "Press");
        harness.tick();
        recorder.frames()
    });
    (frames, collector.records())
}

#[test]
fn the_pipeline_emits_a_span_for_every_phase() {
    let (_frames, spans) = run_app();
    let names: BTreeSet<&str> = spans.iter().map(|span| span.name.as_str()).collect();
    for expected in ["frame", "input_drain", "a11y_emit"] {
        assert!(
            names.contains(expected),
            "the {expected} span is emitted; saw {names:?}"
        );
    }

    let phases: BTreeSet<&str> = spans.iter().filter_map(|span| span.field("pass")).collect();
    for kind in every_pass() {
        assert!(
            phases.contains(kind.name()),
            "the {} pass span is emitted; saw {phases:?}",
            kind.name()
        );
    }

    for span in spans.iter().filter(|span| span.field("pass").is_some()) {
        for field in ["nodes", "ran", "elapsed_nanos"] {
            assert!(
                span.field(field).is_some(),
                "the {} span carries {field}: {span:?}",
                span.field("pass").unwrap()
            );
        }
        // The tick's passes are handed the frame's masks; the dispatch-driven
        // entry points name their target instead (a routed event, an ask).
        if span.field("target").is_none() {
            assert!(
                span.field("masks").is_some(),
                "the {} pass span names the masks it consumed: {span:?}",
                span.field("pass").unwrap()
            );
        }
        assert_eq!(
            span.target, "alacer::pass",
            "the pass spans keep the documented target"
        );
    }
}

#[test]
fn the_frame_journal_exports_a_valid_chrome_trace() {
    let (frames, _spans) = run_app();
    assert!(!frames.is_empty(), "the app recorded frames");
    let trace = chrome_trace(&frames);
    let events = trace
        .get("traceEvents")
        .and_then(serde_json::Value::as_array)
        .expect("the document carries a traceEvents array");
    assert!(!events.is_empty(), "the export is not empty");
    assert_eq!(
        trace
            .get("displayTimeUnit")
            .and_then(serde_json::Value::as_str),
        Some("ms"),
        "Chrome's display unit is declared"
    );

    for event in events {
        let ph = event
            .get("ph")
            .and_then(serde_json::Value::as_str)
            .expect("every event has a phase");
        assert!(ph == "X" || ph == "M", "ph {ph} is X or M");
        assert!(event.get("name").is_some_and(serde_json::Value::is_string));
        assert!(event.get("pid").is_some(), "every event carries pid");
        assert!(event.get("tid").is_some(), "every event carries tid");
        if ph == "X" {
            let ts = event
                .get("ts")
                .and_then(serde_json::Value::as_f64)
                .expect("a complete event has a timestamp");
            let dur = event
                .get("dur")
                .and_then(serde_json::Value::as_f64)
                .expect("a complete event has a duration");
            assert!(ts >= 0.0, "the timestamp {ts} is non-negative");
            assert!(dur >= 0.0, "the duration {dur} is non-negative");
        }
    }

    assert!(
        events.iter().any(
            |event| event.get("ph").and_then(serde_json::Value::as_str) == Some("X")
                && event.get("name").and_then(serde_json::Value::as_str) == Some("frame")
        ),
        "one complete event per frame"
    );
    assert!(
        events
            .iter()
            .any(|event| event.get("cat").and_then(serde_json::Value::as_str) == Some("pass")),
        "the pass ledger exports"
    );
}

#[test]
fn the_exported_phases_cover_all_ten_pass_kinds() {
    let (frames, _spans) = run_app();
    let trace = chrome_trace(&frames);
    let events = trace["traceEvents"].as_array().expect("traceEvents");
    let phases: BTreeSet<&str> = events
        .iter()
        .filter(|event| event.get("cat").and_then(serde_json::Value::as_str) == Some("pass"))
        .filter_map(|event| {
            event
                .pointer("/args/pass")
                .and_then(serde_json::Value::as_str)
        })
        .collect();
    for kind in every_pass() {
        assert!(
            phases.contains(kind.name()),
            "the exported phases cover {}; saw {phases:?}",
            kind.name()
        );
    }
}

#[test]
fn the_protocol_carries_the_trace_ask_and_answer() {
    let ask: ClientMessage =
        serde_json::from_str(r#"{"kind":"trace"}"#).expect("the trace ask parses");
    assert!(matches!(ask, ClientMessage::Trace));

    let trace = chrome_trace(&[]);
    let answer = WireEvent::Trace {
        trace: trace.clone(),
    };
    assert_eq!(answer.tier(), None, "the answer prices no ring");
    let value = serde_json::to_value(&answer).expect("the answer serializes");
    assert_eq!(value["kind"], "trace");
    assert_eq!(value["trace"], trace, "the document rides verbatim");
}
