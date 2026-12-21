#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]
//! M276 exit criteria (§5, ADR-0205): the inspector panel v2 is real.
//!
//! Four facts are pinned:
//!
//! 1. the embedded client carries the three panel ids (the mask heatmap
//!    overlay, the provenance graph, the frame timeline) and the Change
//!    kind vocabulary the heatmap colors by;
//! 2. every panel's data command is documented in the protocol document;
//! 3. the new wire messages round-trip (the `provenance` control through
//!    the typed parse, the `provenance` answer through JSON);
//! 4. the version bump is consistent: the server's `PROTOCOL_VERSION`,
//!    the client's own constant, and the protocol document agree.

use alacer_core::Change;
use alacer_core::geom::{Point, Rect, Size};
use alacer_core::inspect::FrameSummary;
use alacer_core::passes::DegradationStep;
use alacer_core::widget::Role;
use alacer_inspect::wire::{
    ClientMessage, PROTOCOL_VERSION, WireEdge, WireEvent, WirePass, WireWrite, wire_frame,
    wire_provenance,
};
use serde_json::Value;

/// The embedded client, as the server serves it.
const CLIENT: &str = include_str!("../../alacer-inspect/src/inspector.html");
/// The protocol document, normative for every message.
const PROTOCOL: &str = include_str!("../../../docs/inspector-protocol.md");

/// The client's own protocol constant, read from the script.
fn client_version() -> u32 {
    let marker = "const PROTOCOL_VERSION = ";
    let line = CLIENT
        .lines()
        .find(|line| line.trim_start().starts_with(marker))
        .expect("the client carries a PROTOCOL_VERSION constant");
    let digits: String = line
        .trim_start()
        .trim_start_matches(marker)
        .chars()
        .take_while(char::is_ascii_digit)
        .collect();
    digits.parse().expect("the client's version is an integer")
}

#[test]
fn the_client_asset_names_the_three_panels() {
    for id in ["mask-heatmap", "provenance-graph", "frame-timeline"] {
        assert!(
            CLIENT.contains(&format!(r#"id="{id}""#)),
            "the client carries the {id} panel"
        );
    }
    // The heatmap colors by Change kind: every kind has a class, and the
    // script's vocabulary is the mask vocabulary.
    for kind in ["structure", "layout", "paint", "a11y", "focus"] {
        assert!(
            CLIENT.contains(&format!(".kind-{kind}")),
            "the overlay styles the {kind} kind"
        );
        assert!(
            CLIENT.contains(&format!(r#""{kind}""#)),
            "the script's mask vocabulary names {kind}"
        );
    }
}

#[test]
fn every_panel_data_command_is_documented() {
    // panel id -> the command (client → server) that feeds it.
    let panels = [
        ("mask-heatmap", "frame"),
        ("provenance-graph", "provenance"),
        ("frame-timeline", "trace"),
    ];
    for (panel, command) in panels {
        assert!(
            CLIENT.contains(&format!(r#"id="{panel}""#)),
            "the panel {panel} exists"
        );
        assert!(
            PROTOCOL.contains(&format!("### `{command}`")),
            "the {panel} panel's data command ({command}) has a documented answer"
        );
    }
    // The two asks the panels send are documented in the client → server
    // half too, not only as answers.
    for ask in [r#"{"kind":"provenance"}"#, r#"{"kind":"trace"}"#] {
        assert!(PROTOCOL.contains(ask), "the ask {ask} is documented");
    }
}

#[test]
fn the_new_wire_messages_round_trip() {
    // The control: typed parse, then the serialize → parse oracle.
    let parsed: ClientMessage = serde_json::from_str(r#"{"kind":"provenance"}"#).expect("parse");
    assert_eq!(parsed, ClientMessage::Provenance);
    let encoded = serde_json::to_string(&parsed).expect("serialize");
    let reparsed: ClientMessage = serde_json::from_str(&encoded).expect("reparse");
    assert_eq!(
        reparsed, parsed,
        "a control that parsed re-encodes to itself"
    );

    // The answer: the documented shape, then a JSON round trip.
    let answer = WireEvent::Provenance {
        writes: vec![WireWrite {
            signal: 7,
            sequence: 3,
            origin: "user click".to_string(),
        }],
        edges: vec![WireEdge {
            binding: 1,
            signal: 7,
            node: 12,
            masks: "layout+paint".to_string(),
        }],
        passes: vec![WirePass {
            name: "layout",
            ran: true,
            nanos: 40,
        }],
        frame: Some(12),
    };
    let json = serde_json::to_string(&answer).expect("the answer serializes");
    let value: Value = serde_json::from_str(&json).expect("the answer is JSON");
    assert_eq!(value["kind"], "provenance");
    assert_eq!(value["writes"][0]["origin"], "user click");
    assert_eq!(value["edges"][0]["masks"], "layout+paint");
    assert_eq!(value["passes"][0]["name"], "layout");
    assert_eq!(value["frame"], 12);
    let again: Value = serde_json::from_str(&serde_json::to_string(&value).expect("re-serialize"))
        .expect("the value parses again");
    assert_eq!(again, value, "serialize → parse → serialize is stable");

    // The honest absence: no frame yet is `null`, never a guessed zero.
    let empty = serde_json::to_value(wire_provenance(&[], &[], None)).expect("empty");
    assert_eq!(empty["frame"], Value::Null);
    assert_eq!(empty["passes"], Value::Array(Vec::new()));
}

#[test]
fn the_frame_event_carries_the_viewport() {
    let summary = FrameSummary {
        number: 1,
        layout_ran: true,
        paint_ran: true,
        a11y_ran: false,
        focus_changed: false,
        degradation_step: DegradationStep::None,
        damage: alacer_core::Damage::FULL,
        viewport: Size::new(320.0, 200.0),
        a11y_updated: 0,
        a11y_removed: 0,
        total_nanos: 10,
        passes: Vec::new(),
        dirty: vec![alacer_core::inspect::DirtyNode {
            node: alacer_core::NodeId::allocate(),
            mask: Change::LAYOUT.union(Change::PAINT),
            role: Role::Button,
            label: "Save".to_string(),
            bounds: Some(Rect::new(Point::new(0.0, 0.0), Size::new(10.0, 10.0))),
        }],
        dirty_truncated: 0,
    };
    let value = serde_json::to_value(wire_frame(&summary)).expect("frame json");
    assert_eq!(value["viewport"], serde_json::json!([320.0, 200.0]));
    assert_eq!(value["dirty"][0]["masks"], "layout+paint");
}

#[test]
fn the_version_bump_is_consistent() {
    assert_eq!(PROTOCOL_VERSION, 2, "the server speaks protocol version 2");
    assert_eq!(
        client_version(),
        PROTOCOL_VERSION,
        "the embedded client's constant agrees with the server's"
    );
    assert!(
        PROTOCOL.contains(&format!("- **Version:** {PROTOCOL_VERSION}")),
        "the protocol document names the same version"
    );
    assert!(
        PROTOCOL.contains(r#"{"kind":"hello","version":2"#),
        "the documented greeting carries the bumped version"
    );
}
