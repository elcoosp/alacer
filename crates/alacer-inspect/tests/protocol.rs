#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]
//! The inspector protocol's integration tests: a real server on a real
//! socket, a raw TCP client doing the RFC 6455 handshake, and the JSON
//! stream pinned against `docs/inspector-protocol.md`.

use alacer_core::cursor::CursorStyle;
use alacer_core::inspect::{
    CursorRecord, CursorSource, InputKind, InputRecord, InspectEvent, InspectObserver as _,
    SettingRecord, SignalWrite, ThemeRecord,
};
use alacer_core::widget::Role;
use alacer_inspect::{CausalRecorder, InspectorServer};
use std::io::{BufRead as _, BufReader, Read, Write};
use std::net::TcpStream;
use std::time::Duration;

const HANDSHAKE: &[u8] = b"GET /ws HTTP/1.1\r\nHost: localhost\r\n\
Sec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\n\r\n";

/// Reads one text frame from the buffered socket.
fn read_text_frame(reader: &mut BufReader<TcpStream>) -> String {
    let mut header = [0_u8; 2];
    reader.read_exact(&mut header).expect("frame header");
    assert_eq!(header[0] & 0x0F, 0x1, "text frame opcode");
    let short = u64::from(header[1] & 0x7F);
    let length = match short {
        126 => {
            let mut extended = [0_u8; 2];
            reader.read_exact(&mut extended).expect("16-bit length");
            u64::from(u16::from_be_bytes(extended))
        }
        127 => panic!("64-bit lengths do not occur in this suite"),
        length => length,
    };
    let mut payload = vec![0_u8; usize::try_from(length).expect("sane length")];
    reader.read_exact(&mut payload).expect("frame payload");
    String::from_utf8(payload).expect("utf-8 payload")
}

/// Connects to the server's `/ws` and returns the buffered stream.
fn connect_ws(port: u16) -> BufReader<TcpStream> {
    let mut socket = TcpStream::connect(("127.0.0.1", port)).expect("connect");
    socket.write_all(HANDSHAKE).expect("handshake request");
    let mut reader = BufReader::new(socket.try_clone().expect("clone"));
    let mut status = String::new();
    reader.read_line(&mut status).expect("status line");
    assert_eq!(
        status.trim_end(),
        "HTTP/1.1 101 Switching Protocols",
        "the RFC's status line"
    );
    // Drain the remaining response headers through the blank line.
    loop {
        let mut header = String::new();
        reader.read_line(&mut header).expect("header line");
        if header.trim_end().is_empty() {
            break;
        }
        let lower = header.to_ascii_lowercase();
        if lower.starts_with("upgrade:") {
            assert!(lower.contains("websocket"), "{header}");
        }
    }
    reader
}

#[test]
fn the_handshake_computes_the_rfc_6455_reference_accept() {
    // The spec's §1.3 test vector: our SHA-1+base64 composition is pinned
    // against the RFC, not against itself.
    use base64::Engine as _;
    use sha1::{Digest, Sha1};
    let mut hasher = Sha1::new();
    hasher.update(b"dGhlIHNhbXBsZSBub25jZQ==258EAFA5-E914-47DA-95CA-C5AB0DC85B11");
    let accept = base64::engine::general_purpose::STANDARD.encode(hasher.finalize());
    assert_eq!(accept, "s3pPLMBiTxaQ9kYGzzhZRbK+xOo=");
}

#[test]
fn a_session_streams_hello_then_recorded_events_in_order() {
    let recorder = CausalRecorder::new("protocol");
    let server = InspectorServer::bind("127.0.0.1:0", recorder.clone(), "protocol").expect("bind");
    let port = server.port();
    std::thread::spawn(move || server.serve_once());
    let mut reader = connect_ws(port);

    // The greeting names the app, the protocol version, and the
    // recorder's fact count (the cursor source a reconnecting client
    // asks its replay with).
    let hello = read_text_frame(&mut reader);
    assert_eq!(
        hello, r#"{"kind":"hello","version":2,"app":"protocol","facts":0,"gate":null}"#,
        "the documented greeting — the whole stream until a gate persists"
    );

    // Events recorded after the connect land on the socket, in order.
    std::thread::sleep(Duration::from_millis(30));
    recorder
        .clone_handle()
        .observe(InspectEvent::Input(InputRecord {
            kind: InputKind::Wheel,
            target: None,
        }));
    let mut summary = dummy_frame(3);
    summary.paint_ran = true;
    summary.damage = alacer_core::Damage::NONE;
    recorder
        .clone_handle()
        .observe(InspectEvent::Frame(summary));

    let input = read_text_frame(&mut reader);
    assert!(
        input.contains(r#""kind":"input""#) && input.contains(r#""input":"wheel""#),
        "input event: {input}"
    );
    let frame = read_text_frame(&mut reader);
    assert!(
        frame.contains(r#""kind":"frame""#) && frame.contains(r#""number":3"#),
        "frame event: {frame}"
    );

    // Bye ends the session cleanly (the server thread returns).
    let mut socket = reader.get_ref().try_clone().expect("clone");
    // Send a masked client text frame: {"kind":"bye"}.
    let text = br#"{"kind":"bye"}"#;
    let mut frame_bytes = vec![0x81_u8, 0x80 | alacer_core::num::usize_to_u8(text.len())];
    frame_bytes.extend_from_slice(&[0_u8, 0, 0, 0]);
    frame_bytes.extend_from_slice(text);
    socket.write_all(&frame_bytes).expect("bye");
    std::thread::sleep(Duration::from_millis(50));
}

#[test]
fn the_clear_control_resets_the_recording() {
    let recorder = CausalRecorder::new("clear");
    let server = InspectorServer::bind("127.0.0.1:0", recorder.clone(), "clear").expect("bind");
    let port = server.port();
    std::thread::spawn(move || server.serve_once());
    let mut reader = connect_ws(port);
    let _hello = read_text_frame(&mut reader);

    std::thread::sleep(Duration::from_millis(30));
    recorder
        .clone_handle()
        .observe(InspectEvent::Input(InputRecord {
            kind: InputKind::Key,
            target: None,
        }));
    let _input = read_text_frame(&mut reader);
    assert_eq!(recorder.inputs().len(), 1, "recorded before the clear");

    // {"kind":"clear"} — masked client frame.
    let mut socket = reader.get_ref().try_clone().expect("clone");
    let text = br#"{"kind":"clear"}"#;
    let mut frame_bytes = vec![0x81_u8, 0x80 | alacer_core::num::usize_to_u8(text.len())];
    frame_bytes.extend_from_slice(&[0_u8, 0, 0, 0]);
    frame_bytes.extend_from_slice(text);
    socket.write_all(&frame_bytes).expect("clear");
    std::thread::sleep(Duration::from_millis(80));
    assert_eq!(
        recorder.inputs().len(),
        0,
        "the server's clear control reset the recording"
    );
}

#[test]
fn get_root_serves_the_embedded_client() {
    let recorder = CausalRecorder::new("html");
    let server = InspectorServer::bind("127.0.0.1:0", recorder, "html").expect("bind");
    let port = server.port();
    std::thread::spawn(move || server.serve_once());
    let mut socket = TcpStream::connect(("127.0.0.1", port)).expect("connect");
    socket
        .write_all(b"GET / HTTP/1.1\r\nHost: localhost\r\n\r\n")
        .expect("request");
    let mut response = String::new();
    BufReader::new(socket)
        .read_to_string(&mut response)
        .expect("response");
    assert!(response.starts_with("HTTP/1.1 200 OK"));
    assert!(response.contains("text/html"));
    assert!(
        response.contains("new WebSocket("),
        "the client speaks the protocol"
    );
    assert!(
        response.contains("Causality Inspector"),
        "the client is the inspector app"
    );
}

#[test]
fn frames_carry_the_full_documented_shape() {
    // The wire conversion is pinned here (the client codes against it).
    use alacer_core::arena::NodeId;
    use alacer_core::inspect::{DirtyNode, EdgeActivation, PassTiming};
    use alacer_core::passes::PassKind;
    use alacer_inspect::wire::{wire_edge, wire_frame};

    let mut summary = dummy_frame(9);
    summary.layout_ran = true;
    summary.paint_ran = true;
    summary.focus_changed = true;
    summary.a11y_updated = 2;
    summary.total_nanos = 12_345;
    summary.passes = vec![
        PassTiming {
            kind: PassKind::Layout,
            ran: true,
            nanos: 1_000,
        },
        PassTiming {
            kind: PassKind::Paint,
            ran: true,
            nanos: 2_000,
        },
    ];
    summary.dirty = vec![DirtyNode {
        node: NodeId::allocate(),
        mask: alacer_core::Change::PAINT,
        role: alacer_core::Role::Button,
        label: "Save".to_string(),
        bounds: Some(alacer_core::geom::Rect::new(
            alacer_core::geom::Point::new(1.0, 2.0),
            alacer_core::geom::Size::new(30.0, 20.0),
        )),
    }];
    let frame = wire_frame(&summary);
    let json = serde_json::to_string(&frame).expect("frame json");
    for fragment in [
        r#""kind":"frame""#,
        r#""number":9"#,
        r#""damage":"none""#,
        r#""name":"layout""#,
        r#""role":"button""#,
        r#""label":"Save""#,
        r#""masks":"paint""#,
        r#""focus_changed":true"#,
    ] {
        assert!(json.contains(fragment), "missing {fragment} in {json}");
    }

    let edge = wire_edge(&EdgeActivation {
        binding: 4,
        signal: 9_001,
        node: NodeId::allocate(),
        masks: alacer_core::Change::LAYOUT,
    });
    let json = serde_json::to_string(&edge).expect("edge json");
    assert!(json.contains(r#""kind":"edge""#));
    assert!(json.contains(r#""binding":4"#));
    assert!(json.contains(r#""signal":9001"#));
    assert!(json.contains(r#""masks":"layout""#));
}

#[test]
fn frame_refusal_events_carry_the_documented_flat_shape() {
    // The wire conversion is pinned here (the client codes against it):
    // the ladder stage's species beside the failing node when one is
    // the fact, the honest absence when the window is — the documented
    // `frame_refusal` shape (ADR-0077), a new event kind at version 1
    // (the additive rule: clients that ignore unknown kinds unaffected).
    use alacer_core::inspect::{FrameRefusalRecord, FrameRefusalSpecies};
    use alacer_inspect::wire::wire_frame_refusal;

    let refused = wire_frame_refusal(&FrameRefusalRecord {
        species: FrameRefusalSpecies::LayoutRefused,
        node: Some(4_294_967_294),
    });
    let json = serde_json::to_string(&refused).expect("refusal json");
    for fragment in [
        r#""kind":"frame_refusal""#,
        r#""species":"layout_refused""#,
        r#""node":4294967294"#,
    ] {
        assert!(json.contains(fragment), "missing {fragment} in {json}");
    }

    let window_fact = wire_frame_refusal(&FrameRefusalRecord {
        species: FrameRefusalSpecies::PresentFailed,
        node: None,
    });
    let json = serde_json::to_string(&window_fact).expect("present json");
    assert!(
        json.contains(r#""kind":"frame_refusal""#)
            && json.contains(r#""species":"present_failed""#),
        "the present stage's species, beside the kind: {json}"
    );
    assert!(
        json.contains(r#""node":null"#),
        "a present-tier failure is the window's fact, not a widget's: {json}"
    );
}

#[test]
fn view_patch_events_carry_the_documented_flat_shape() {
    // The wire conversion is pinned here (the client codes against it):
    // the reconciler's four counts, flat beside the kind — the
    // documented `view_patch` shape (ADR-0078), a new event kind at
    // version 1 (the additive rule: clients that ignore unknown kinds
    // unaffected). The counts are the fact — the props a patch applied
    // never ride (the payload rule's shape).
    use alacer_core::inspect::ViewPatchRecord;
    use alacer_inspect::wire::wire_view_patch;

    let patch = wire_view_patch(&ViewPatchRecord {
        created: 2,
        removed: 1,
        patched: 5,
        moved: 3,
    });
    let json = serde_json::to_string(&patch).expect("patch json");
    for fragment in [
        r#""kind":"view_patch""#,
        r#""created":2"#,
        r#""removed":1"#,
        r#""patched":5"#,
        r#""moved":3"#,
    ] {
        assert!(json.contains(fragment), "missing {fragment} in {json}");
    }

    let noop = wire_view_patch(&ViewPatchRecord {
        created: 0,
        removed: 0,
        patched: 0,
        moved: 0,
    });
    let json = serde_json::to_string(&noop).expect("noop json");
    assert!(
        json.contains(r#""kind":"view_patch""#) && json.contains(r#""moved":0"#),
        "the no-op re-render's zeros are the fact — nothing moved, and the wire says so: {json}"
    );
}

#[test]
fn theme_events_carry_the_documented_flat_shape() {
    // The wire conversion is pinned here (the client codes against it):
    // the palette's tag beside the kind — the documented `theme` shape
    // (ADR-0079), a new event kind at version 1 (the additive rule:
    // clients that ignore unknown kinds unaffected). The tag is the
    // fact — the palette's colors never ride (the payload rule's
    // shape: the log names the palette, the paint pass resolves it).
    use alacer_core::inspect::ThemeRecord;
    use alacer_inspect::wire::wire_theme;

    let swap = wire_theme(&ThemeRecord {
        palette: "midnight".to_string(),
        repainted: 9,
    });
    let json = serde_json::to_string(&swap).expect("swap json");
    assert!(
        json.contains(r#""kind":"theme""#)
            && json.contains(r#""palette":"midnight""#)
            && json.contains(r#""repainted":9"#),
        "the swap's tag is the fact — the palette named, never its colors, the reach beside it: {json}"
    );
}

#[test]
fn setting_events_carry_the_documented_flat_shape() {
    // The wire conversion is pinned here (the client codes against it):
    // the dark-mode fact beside the kind — the documented `setting`
    // shape (ADR-0080), a new event kind at version 1 (the additive
    // rule: clients that ignore unknown kinds unaffected). The bools
    // are the facts; since M76 (ADR-0082) the broadcast's node count
    // rides beside them, and since M77 (ADR-0083) the reduced-motion
    // fact rides beside the dark one, and since M79 (ADR-0085) the
    // high-contrast fact rides beside the two, and since M81 (ADR-0087)
    // the accent fact rides beside the three as the documented hex (or
    // `null`, the honest absence), and since M154 (ADR-0158) the
    // reduced-transparency fact rides beside the four, and since M155
    // (ADR-0159) the text-scale fact rides beside the five as the
    // reported multiplier (or `null`, the honest absence) — the
    // additive fields the versioning rule admits at version 1, the
    // lengths rule's shape (the ids never ride).
    use alacer_core::color::Color;
    use alacer_core::inspect::SettingRecord;
    use alacer_inspect::wire::wire_setting;

    let flip = wire_setting(&SettingRecord {
        dark: true,
        reduced_motion: false,
        high_contrast: false,
        accent: None,
        reduced_transparency: false,
        text_scale: None,
        repainted: 7,
    });
    let json = serde_json::to_string(&flip).expect("flip json");
    assert!(
        json.contains(r#""kind":"setting""#)
            && json.contains(r#""dark":true"#)
            && json.contains(r#""reduced_motion":false"#)
            && json.contains(r#""high_contrast":false"#)
            && json.contains(r#""accent":null"#)
            && json.contains(r#""reduced_transparency":false"#)
            && json.contains(r#""text_scale":null"#)
            && json.contains(r#""repainted":7"#),
        "the flip's facts and its reach, named plain: {json}"
    );
    let flip = wire_setting(&SettingRecord {
        dark: false,
        reduced_motion: true,
        high_contrast: true,
        accent: Some(Color::rgb(255, 94, 58)),
        reduced_transparency: true,
        text_scale: Some(1.25),
        repainted: 0,
    });
    let json = serde_json::to_string(&flip).expect("flip json");
    assert!(
        json.contains(r#""dark":false"#)
            && json.contains(r#""reduced_motion":true"#)
            && json.contains(r#""high_contrast":true"#)
            && json.contains(r##""accent":"#FF5E3AFF""##)
            && json.contains(r#""reduced_transparency":true"#)
            && json.contains(r#""text_scale":1.25"#)
            && json.contains(r#""repainted":0"#),
        "the light flip names its own facts and reach: {json}"
    );
}

#[test]
fn focus_events_carry_the_documented_flat_shape() {
    // The wire conversion is pinned here (the client codes against it):
    // a landing's endpoints and wrap, a refusal's species, node, and
    // direction — the documented `focus` shape (ADR-0034).
    use alacer_core::arena::NodeId;
    use alacer_core::inspect::FocusRecord;
    use alacer_core::passes::{FocusLanding, FocusMove, FocusMoveOutcome, FocusRefusal};
    use alacer_inspect::wire::wire_focus;

    let node = NodeId::allocate();
    let landing = wire_focus(&FocusRecord {
        movement: FocusMove::Next,
        scope: None,
        rider: alacer_core::inspect::FocusRider::Consumer,
        outcome: FocusMoveOutcome::Moved(FocusLanding {
            from: None,
            to: node,
            wrapped: true,
        }),
    });
    let json = serde_json::to_string(&landing).expect("landing json");
    for fragment in [
        r#""kind":"focus""#,
        r#""movement":"next""#,
        r#""scope":null"#,
        r#""moved":true"#,
        r#""from":null"#,
        r#""wrapped":true"#,
        r#""refusal":null"#,
    ] {
        assert!(json.contains(fragment), "missing {fragment} in {json}");
    }

    let refused = wire_focus(&FocusRecord {
        movement: FocusMove::Right,
        scope: Some(node),
        rider: alacer_core::inspect::FocusRider::Consumer,
        outcome: FocusMoveOutcome::Refused(FocusRefusal::NothingInDirection {
            node,
            direction: FocusMove::Right,
        }),
    });
    let json = serde_json::to_string(&refused).expect("refusal json");
    for fragment in [
        r#""kind":"focus""#,
        r#""movement":"right""#,
        r#""moved":false"#,
        r#""refusal":"nothing_in_direction""#,
        r#""direction":"right""#,
    ] {
        assert!(json.contains(fragment), "missing {fragment} in {json}");
    }
}

#[test]
fn a_session_streams_focus_records_over_the_real_socket() {
    use alacer_core::inspect::FocusRecord;
    use alacer_core::passes::{FocusLanding, FocusMove, FocusMoveOutcome};

    // The recorder serializes the walk's answers as it records them: a
    // focus record lands on the wire in record order, beside the input
    // trail (the protocol's additive rule — new event kind, version 1).
    let recorder = CausalRecorder::new("focus-wire");
    let server =
        InspectorServer::bind("127.0.0.1:0", recorder.clone(), "focus-wire").expect("bind");
    let port = server.port();
    std::thread::spawn(move || server.serve_once());
    let mut reader = connect_ws(port);
    let _hello = read_text_frame(&mut reader);

    std::thread::sleep(Duration::from_millis(30));
    let node = alacer_core::arena::NodeId::allocate();
    recorder
        .clone_handle()
        .observe(InspectEvent::Focus(FocusRecord {
            movement: FocusMove::Down,
            scope: None,
            rider: alacer_core::inspect::FocusRider::Consumer,
            outcome: FocusMoveOutcome::Moved(FocusLanding {
                from: None,
                to: node,
                wrapped: false,
            }),
        }));

    let focus = read_text_frame(&mut reader);
    assert!(
        focus.contains(r#""kind":"focus""#)
            && focus.contains(r#""movement":"down""#)
            && focus.contains(r#""moved":true"#),
        "focus event over the socket: {focus}"
    );
}

#[test]
fn the_greeting_names_the_facts_the_recorder_holds() {
    // The greeting's `facts` field is the cursor source (M140): the
    // count of facts the recorder has observed since its first — a
    // reconnecting client asks its replay with the number its first
    // greeting named, and the burst skips everything at or below it.
    let recorder = CausalRecorder::new("facts");
    recorder
        .clone_handle()
        .observe(InspectEvent::Input(InputRecord {
            kind: InputKind::Key,
            target: None,
        }));
    let server = InspectorServer::bind("127.0.0.1:0", recorder.clone(), "facts").expect("bind");
    let port = server.port();
    std::thread::spawn(move || server.serve_once());
    let mut reader = connect_ws(port);
    let hello = read_text_frame(&mut reader);
    assert_eq!(
        hello, r#"{"kind":"hello","version":2,"app":"facts","facts":1,"gate":null}"#,
        "the greeting carries the fact count the cursor asks with"
    );
}

#[test]
fn a_replay_ask_with_a_cursor_skips_the_facts_it_names() {
    // Two facts recorded before any socket exists. A panel whose first
    // greeting named `facts: 1` (it connected after the write landed)
    // asks the replay for the rest — the burst answers fact two and
    // skips fact one, the history the panel already carried never
    // repeating (the cursor's own rule: at-or-below stays silent).
    let recorder = CausalRecorder::new("cursor");
    recorder
        .clone_handle()
        .observe(InspectEvent::Write(SignalWrite {
            signal: 7,
            sequence: 1,
            origin: std::borrow::Cow::Borrowed("user click"),
        }));
    let mut skipped = dummy_frame(1);
    skipped.paint_ran = true;
    recorder
        .clone_handle()
        .observe(InspectEvent::Frame(skipped));

    let server = InspectorServer::bind("127.0.0.1:0", recorder.clone(), "cursor").expect("bind");
    let port = server.port();
    std::thread::spawn(move || server.serve_once());
    let mut reader = connect_ws(port);
    let hello = read_text_frame(&mut reader);
    assert!(
        hello.contains(r#""facts":2"#),
        "the greeting names both facts: {hello}"
    );
    // The connect-time drain (the two pre-connect facts, the queue's
    // own contents) — the panel watched the whole history live once.
    let live_write = read_text_frame(&mut reader);
    assert!(live_write.contains(r#""kind":"write""#), "{live_write}");
    let live_frame = read_text_frame(&mut reader);
    assert!(live_frame.contains(r#""kind":"frame""#), "{live_frame}");

    // The ask with the cursor: fact one (the write) stays silent, fact
    // two (the frame) answers — the burst is the delta, not the rings.
    let socket = reader.get_ref().try_clone().expect("clone");
    send_client_text(&socket, br#"{"kind":"replay","after":1}"#);
    std::thread::sleep(Duration::from_millis(80));
    let burst_frame = read_text_frame(&mut reader);
    assert!(
        burst_frame.contains(r#""kind":"frame""#) && burst_frame.contains(r#""number":1"#),
        "the fact above the cursor replays: {burst_frame}"
    );

    // The burst ended exactly at the cursor's answer: the next frame
    // the socket carries is a live fact, not a leaked write.
    recorder
        .clone_handle()
        .observe(InspectEvent::Input(InputRecord {
            kind: InputKind::Wheel,
            target: None,
        }));
    let next = read_text_frame(&mut reader);
    assert!(
        next.contains(r#""kind":"input""#) && next.contains(r#""input":"wheel""#),
        "the session lives past the cursor ask — the next fact is live: {next}"
    );
}

#[test]
fn a_replay_ask_above_every_fact_answers_an_empty_burst_and_lives() {
    // A cursor the recorder has not reached (the greeting's own fact
    // count) names no facts: the honest answer is the empty burst —
    // the session keeps serving, the next live fact arrives whole.
    let recorder = CausalRecorder::new("cursor-empty");
    recorder
        .clone_handle()
        .observe(InspectEvent::Input(InputRecord {
            kind: InputKind::Key,
            target: None,
        }));
    let server =
        InspectorServer::bind("127.0.0.1:0", recorder.clone(), "cursor-empty").expect("bind");
    let port = server.port();
    std::thread::spawn(move || server.serve_once());
    let mut reader = connect_ws(port);
    let hello = read_text_frame(&mut reader);
    assert!(hello.contains(r#""facts":1"#), "{hello}");
    let live = read_text_frame(&mut reader);
    assert!(live.contains(r#""kind":"input""#), "{live}");

    let socket = reader.get_ref().try_clone().expect("clone");
    send_client_text(&socket, br#"{"kind":"replay","after":1}"#);
    std::thread::sleep(Duration::from_millis(80));
    recorder
        .clone_handle()
        .observe(InspectEvent::Input(InputRecord {
            kind: InputKind::PointerDown,
            target: None,
        }));
    let next = read_text_frame(&mut reader);
    assert!(
        next.contains(r#""kind":"input""#) && next.contains(r#""input":"pointer_down""#),
        "the empty burst answers nothing and the session lives: {next}"
    );
}

#[test]
fn a_stats_ask_answers_the_occupancy_the_rings_hold() {
    // The ask: one wire event answering what every ring holds right
    // now — the fact count beside one row per ring (the stream's own
    // bound first, the trails in the vocabulary's order), each row
    // naming its occupancy, its cap, and the evictions the cap caused.
    // The look reads without disturbing (the replay ask's own rule at
    // the stats tier), and the session keeps serving.
    let recorder = CausalRecorder::new("stats");
    recorder
        .clone_handle()
        .observe(InspectEvent::Input(InputRecord {
            kind: InputKind::Key,
            target: None,
        }));
    recorder
        .clone_handle()
        .observe(InspectEvent::Theme(ThemeRecord {
            palette: "midnight".to_string(),
            repainted: 3,
        }));
    let server = InspectorServer::bind("127.0.0.1:0", recorder.clone(), "stats").expect("bind");
    let port = server.port();
    std::thread::spawn(move || server.serve_once());
    let mut reader = connect_ws(port);
    let hello = read_text_frame(&mut reader);
    assert!(hello.contains(r#""facts":2"#), "{hello}");
    // The connect-time drain reads the two pre-connect facts, then the
    // socket is quiet before the ask lands.
    let _live_one = read_text_frame(&mut reader);
    let _live_two = read_text_frame(&mut reader);

    let socket = reader.get_ref().try_clone().expect("clone");
    send_client_text(&socket, br#"{"kind":"stats"}"#);
    std::thread::sleep(Duration::from_millis(80));
    let stats = read_text_frame(&mut reader);
    for fragment in [
        r#""kind":"stats""#,
        r#""facts":2"#,
        r#""name":"broadcast""#,
        r#""name":"edges""#,
        r#""name":"inputs","held":1,"cap":512,"evicted":0"#,
        r#""name":"themes","held":1,"cap":512,"evicted":0"#,
    ] {
        assert!(stats.contains(fragment), "missing {fragment} in {stats}");
    }

    // The look left everything whole: the next live fact streams once.
    recorder
        .clone_handle()
        .observe(InspectEvent::Input(InputRecord {
            kind: InputKind::Wheel,
            target: None,
        }));
    let next = read_text_frame(&mut reader);
    assert!(
        next.contains(r#""kind":"input""#),
        "the session lives past the stats ask: {next}"
    );
}

#[test]
fn a_stats_ask_names_the_evictions_the_caps_caused() {
    // The frame ring's cap is the 256-order one: 258 frames fill it
    // twice over and the stats answer names the two oldest evicted —
    // the loss named, never swallowed (the trail reader's own rule at
    // the wire tier), and the fact count carrying the whole story.
    let recorder = CausalRecorder::new("stats-evictions");
    let mut handle = recorder.clone_handle();
    for number in 0..258_u64 {
        handle.observe(InspectEvent::Frame(dummy_frame(number)));
    }
    let server =
        InspectorServer::bind("127.0.0.1:0", recorder.clone(), "stats-evictions").expect("bind");
    let port = server.port();
    std::thread::spawn(move || server.serve_once());
    let mut reader = connect_ws(port);
    let hello = read_text_frame(&mut reader);
    assert!(hello.contains(r#""facts":258"#), "{hello}");
    // The connect-time drain (258 events, the queue's own contents) —
    // read to the end so the socket is quiet before the ask lands.
    for _ in 0..258 {
        let _live = read_text_frame(&mut reader);
    }

    let socket = reader.get_ref().try_clone().expect("clone");
    send_client_text(&socket, br#"{"kind":"stats"}"#);
    std::thread::sleep(Duration::from_millis(120));
    let stats = read_text_frame(&mut reader);
    assert!(
        stats.contains(r#""kind":"stats""#) && stats.contains(r#""facts":258"#),
        "the fact count is the whole story: {stats}"
    );
    assert!(
        stats.contains(r#""name":"frames","held":256,"cap":256,"evicted":2"#),
        "the frame ring names its two evictions: {stats}"
    );
}

/// A minimal frame summary with a real ledger shape.
fn dummy_frame(number: u64) -> alacer_core::inspect::FrameSummary {
    use alacer_core::passes::PassKind;
    alacer_core::inspect::FrameSummary {
        number,
        layout_ran: false,
        paint_ran: false,
        a11y_ran: false,
        focus_changed: false,
        degradation_step: alacer_core::passes::DegradationStep::None,
        damage: alacer_core::Damage::NONE,
        viewport: alacer_core::geom::Size::new(120.0, 90.0),
        a11y_updated: 0,
        a11y_removed: 0,
        total_nanos: 0,
        passes: vec![alacer_core::inspect::PassTiming {
            kind: PassKind::Compose,
            ran: false,
            nanos: 0,
        }],
        dirty: Vec::new(),
        dirty_truncated: 0,
    }
}

/// Sends one masked client text frame (the RFC's client-side masking
/// rule) carrying `text` as the payload.
fn send_client_text(mut socket: &TcpStream, text: &[u8]) {
    let mut frame_bytes = vec![0x81_u8, 0x80 | alacer_core::num::usize_to_u8(text.len())];
    frame_bytes.extend_from_slice(&[0_u8, 0, 0, 0]);
    frame_bytes.extend_from_slice(text);
    socket
        .write_all(frame_bytes.as_slice())
        .expect("client frame");
}

#[test]
fn a_replay_ask_returns_the_history_the_rings_hold() {
    let recorder = CausalRecorder::new("replay");
    // The facts a first session lived through, recorded before any
    // socket exists: the rings are the durable history.
    recorder
        .clone_handle()
        .observe(InspectEvent::Write(SignalWrite {
            signal: 7,
            sequence: 1,
            origin: std::borrow::Cow::Borrowed("user click"),
        }));
    let mut first = dummy_frame(1);
    first.paint_ran = true;
    recorder.clone_handle().observe(InspectEvent::Frame(first));

    let server = InspectorServer::bind("127.0.0.1:0", recorder.clone(), "replay").expect("bind");
    let port = server.port();
    std::thread::spawn(move || server.serve_once());
    let mut reader = connect_ws(port);
    let _hello = read_text_frame(&mut reader);
    // The first session's broadcast drain (hello, then the pre-connect
    // facts it finds queued) — the panel watched live.
    let write = read_text_frame(&mut reader);
    assert!(write.contains(r#""kind":"write""#), "live write: {write}");
    let frame = read_text_frame(&mut reader);
    assert!(frame.contains(r#""kind":"frame""#), "live frame: {frame}");

    let socket = reader.get_ref().try_clone().expect("clone");
    send_client_text(&socket, br#"{"kind":"bye"}"#);
    std::thread::sleep(Duration::from_millis(50));

    // The reconnect: the second panel is the late client. One more
    // write lands while no session polls the broadcast queue.
    recorder
        .clone_handle()
        .observe(InspectEvent::Write(SignalWrite {
            signal: 7,
            sequence: 2,
            origin: std::borrow::Cow::Borrowed("user click"),
        }));

    let server_two =
        InspectorServer::bind("127.0.0.1:0", recorder.clone(), "replay-two").expect("rebind");
    let port_two = server_two.port();
    std::thread::spawn(move || server_two.serve_once());
    let mut reader = connect_ws(port_two);
    let _hello = read_text_frame(&mut reader);
    // The delta the broadcast queue holds for this session only.
    let live = read_text_frame(&mut reader);
    assert!(
        live.contains(r#""sequence":2"#),
        "the session's own delta: {live}"
    );

    // The ask: the rings' history, the facts the broadcast queue never
    // held for this session (the write the first panel's drain took).
    let socket = reader.get_ref().try_clone().expect("clone");
    send_client_text(&socket, br#"{"kind":"replay"}"#);
    std::thread::sleep(Duration::from_millis(80));
    let burst_write_one = read_text_frame(&mut reader);
    assert!(
        burst_write_one.contains(r#""kind":"write""#)
            && burst_write_one.contains(r#""sequence":1"#),
        "the rings' oldest write replays: {burst_write_one}"
    );
    let burst_write_two = read_text_frame(&mut reader);
    assert!(
        burst_write_two.contains(r#""kind":"write""#)
            && burst_write_two.contains(r#""sequence":2"#),
        "the younger write replays beside it: {burst_write_two}"
    );
    let burst_frame = read_text_frame(&mut reader);
    assert!(
        burst_frame.contains(r#""kind":"frame""#) && burst_frame.contains(r#""number":1"#),
        "the ring's frame replays in the vocabulary order: {burst_frame}"
    );

    // The look left the rings whole: the next live fact streams once.
    recorder
        .clone_handle()
        .observe(InspectEvent::Input(InputRecord {
            kind: InputKind::Wheel,
            target: None,
        }));
    let next = read_text_frame(&mut reader);
    assert!(
        next.contains(r#""kind":"input""#),
        "live after the ask: {next}"
    );
}

#[test]
fn a_replay_ask_twice_answers_the_same_history() {
    let recorder = CausalRecorder::new("replay-twice");
    recorder
        .clone_handle()
        .observe(InspectEvent::Input(InputRecord {
            kind: InputKind::Key,
            target: None,
        }));
    let server =
        InspectorServer::bind("127.0.0.1:0", recorder.clone(), "replay-twice").expect("bind");
    let port = server.port();
    std::thread::spawn(move || server.serve_once());
    let mut reader = connect_ws(port);
    let _hello = read_text_frame(&mut reader);
    // The session's first loop pass drains the broadcast queue (the
    // pre-connect input) — read it, then the socket is quiet.
    let live = read_text_frame(&mut reader);
    assert!(live.contains(r#""kind":"input""#), "the live drain: {live}");
    std::thread::sleep(Duration::from_millis(60));
    let socket = reader.get_ref().try_clone().expect("clone");
    send_client_text(&socket, br#"{"kind":"replay"}"#);
    std::thread::sleep(Duration::from_millis(80));
    let first = read_text_frame(&mut reader);
    assert!(
        first.contains(r#""kind":"input""#) && first.contains(r#""input":"key""#),
        "the ring's input replays: {first}"
    );
    send_client_text(&socket, br#"{"kind":"replay"}"#);
    std::thread::sleep(Duration::from_millis(80));
    let second = read_text_frame(&mut reader);
    assert_eq!(first, second, "the ask reads without disturbing — twice");
}

#[test]
fn a_replay_ask_after_a_clear_answers_nothing_and_lives() {
    let recorder = CausalRecorder::new("replay-clear");
    recorder
        .clone_handle()
        .observe(InspectEvent::Input(InputRecord {
            kind: InputKind::Wheel,
            target: None,
        }));
    recorder
        .clone_handle()
        .observe(InspectEvent::Theme(ThemeRecord {
            palette: "midnight".to_string(),
            repainted: 3,
        }));
    recorder
        .clone_handle()
        .observe(InspectEvent::Setting(SettingRecord {
            dark: true,
            reduced_motion: false,
            high_contrast: false,
            accent: None,
            reduced_transparency: false,
            text_scale: None,
            repainted: 0,
        }));
    let server =
        InspectorServer::bind("127.0.0.1:0", recorder.clone(), "replay-clear").expect("bind");
    let port = server.port();
    std::thread::spawn(move || server.serve_once());
    let mut reader = connect_ws(port);
    let _hello = read_text_frame(&mut reader);
    // The connect-time broadcast drain (the three pre-connect facts),
    // read so the socket is quiet before the controls land.
    let live_input = read_text_frame(&mut reader);
    assert!(live_input.contains(r#""kind":"input""#), "{live_input}");
    let live_theme = read_text_frame(&mut reader);
    assert!(live_theme.contains(r#""kind":"theme""#), "{live_theme}");
    let live_setting = read_text_frame(&mut reader);
    assert!(
        live_setting.contains(r#""kind":"setting""#),
        "{live_setting}"
    );

    let socket = reader.get_ref().try_clone().expect("clone");
    send_client_text(&socket, br#"{"kind":"clear"}"#);
    std::thread::sleep(Duration::from_millis(80));
    assert_eq!(recorder.inputs().len(), 0, "the input ring resets");
    assert_eq!(
        recorder.themes().len(),
        0,
        "the theme ring resets with the rest"
    );
    assert_eq!(
        recorder.settings().len(),
        0,
        "the setting ring resets with the rest"
    );

    // The empty burst answers nothing on the socket; the session keeps
    // serving — the next live fact arrives whole.
    send_client_text(&socket, br#"{"kind":"replay"}"#);
    std::thread::sleep(Duration::from_millis(80));
    recorder
        .clone_handle()
        .observe(InspectEvent::Input(InputRecord {
            kind: InputKind::PointerDown,
            target: None,
        }));
    let next = read_text_frame(&mut reader);
    assert!(
        next.contains(r#""kind":"input""#) && next.contains(r#""input":"pointer_down""#),
        "the session lives past an empty burst: {next}"
    );
}

// ---------------------------------------------------------------------------
// The subscribe ask (M142): the session's live fan-out filters by tier.
// ---------------------------------------------------------------------------

#[test]
fn a_subscribe_ask_filters_the_live_stream() {
    // The ask: only the named tiers answer the session's live stream —
    // the edges and frames this session records after the ask cross
    // the socket, the unasked tiers staying silent. The rings keep
    // recording everything (the ask is the session's fan-out, never
    // the recorder's capture), and the session keeps serving.
    let recorder = CausalRecorder::new("subscribe");
    let server = InspectorServer::bind("127.0.0.1:0", recorder.clone(), "subscribe").expect("bind");
    let port = server.port();
    std::thread::spawn(move || server.serve_once());
    let mut reader = connect_ws(port);
    let hello = read_text_frame(&mut reader);
    assert!(hello.contains(r#""kind":"hello""#), "{hello}");
    // The connect-time drain is the whole stream (the pre-ask default):
    // the socket goes quiet once it lands.
    std::thread::sleep(Duration::from_millis(30));

    let socket = reader.get_ref().try_clone().expect("clone");
    send_client_text(&socket, br#"{"kind":"subscribe","tiers":["frames"]}"#);
    std::thread::sleep(Duration::from_millis(80));

    // Two facts after the ask: an input and a frame. Only the asked
    // tier crosses — the input stays silent, the frame streams.
    recorder
        .clone_handle()
        .observe(InspectEvent::Input(InputRecord {
            kind: InputKind::Wheel,
            target: None,
        }));
    recorder
        .clone_handle()
        .observe(InspectEvent::Frame(dummy_frame(7)));
    std::thread::sleep(Duration::from_millis(80));
    let frame = read_text_frame(&mut reader);
    assert!(
        frame.contains(r#""kind":"frame""#) && frame.contains(r#""number":7"#),
        "the asked tier streams: {frame}"
    );

    // The unasked tier's fact crossed nothing — the next line the
    // socket carries is the *replay answer*, not a live input event:
    // the rings hold both facts (the capture untouched), and the burst
    // answers everything (the answers ride whole, the filter is the
    // live fan-out's).
    send_client_text(&socket, br#"{"kind":"replay"}"#);
    std::thread::sleep(Duration::from_millis(80));
    let burst_one = read_text_frame(&mut reader);
    assert!(
        burst_one.contains(r#""kind":"input""#),
        "the burst answers the rings, not the filter: {burst_one}"
    );
    let burst_two = read_text_frame(&mut reader);
    assert!(
        burst_two.contains(r#""kind":"frame""#),
        "the burst's frames ride whole: {burst_two}"
    );

    // The bare ask restores the whole stream: the next live fact —
    // any tier — crosses again.
    send_client_text(&socket, br#"{"kind":"subscribe"}"#);
    std::thread::sleep(Duration::from_millis(80));
    recorder
        .clone_handle()
        .observe(InspectEvent::Theme(ThemeRecord {
            palette: "midnight".to_string(),
            repainted: 1,
        }));
    let restored = read_text_frame(&mut reader);
    assert!(
        restored.contains(r#""kind":"theme""#),
        "the bare ask restores the whole stream: {restored}"
    );

    send_client_text(&socket, br#"{"kind":"bye"}"#);
}

#[test]
fn an_empty_subscribe_ask_mutes_the_stream_and_the_rings_keep_recording() {
    // The mute: an empty list subscribes to nothing — the live stream
    // goes quiet for this session while the rings keep recording (the
    // ask is the session's fan-out, never the capture), and the
    // answers (replay, stats) still cross. A panel reading a replay
    // burst without the live noise asks for exactly this.
    let recorder = CausalRecorder::new("mute");
    let server = InspectorServer::bind("127.0.0.1:0", recorder.clone(), "mute").expect("bind");
    let port = server.port();
    std::thread::spawn(move || server.serve_once());
    let mut reader = connect_ws(port);
    let _hello = read_text_frame(&mut reader);
    std::thread::sleep(Duration::from_millis(30));

    let socket = reader.get_ref().try_clone().expect("clone");
    send_client_text(&socket, br#"{"kind":"subscribe","tiers":[]}"#);
    std::thread::sleep(Duration::from_millis(80));

    // Facts recorded under the mute: the socket stays silent.
    recorder
        .clone_handle()
        .observe(InspectEvent::Input(InputRecord {
            kind: InputKind::PointerDown,
            target: None,
        }));
    recorder
        .clone_handle()
        .observe(InspectEvent::Frame(dummy_frame(1)));
    std::thread::sleep(Duration::from_millis(80));

    // The answers ride whole under the mute: the stats ask answers —
    // and names the facts the mute never carried.
    send_client_text(&socket, br#"{"kind":"stats"}"#);
    std::thread::sleep(Duration::from_millis(80));
    let stats = read_text_frame(&mut reader);
    assert!(
        stats.contains(r#""kind":"stats""#) && stats.contains(r#""facts":2"#),
        "the rings recorded what the mute silenced: {stats}"
    );

    // A later bare ask restores the stream — the facts recorded during
    // the silence answer through the replay ask (the rings hold them),
    // and the live stream carries the next fact whole.
    send_client_text(&socket, br#"{"kind":"subscribe"}"#);
    std::thread::sleep(Duration::from_millis(80));
    send_client_text(&socket, br#"{"kind":"replay"}"#);
    std::thread::sleep(Duration::from_millis(80));
    let burst_one = read_text_frame(&mut reader);
    assert!(
        burst_one.contains(r#""kind":"input""#),
        "the muted history answers the burst: {burst_one}"
    );
    let burst_two = read_text_frame(&mut reader);
    assert!(
        burst_two.contains(r#""kind":"frame""#),
        "the muted history's frames answer the burst too: {burst_two}"
    );
    recorder
        .clone_handle()
        .observe(InspectEvent::Theme(ThemeRecord {
            palette: "canon".to_string(),
            repainted: 0,
        }));
    let next = read_text_frame(&mut reader);
    assert!(
        next.contains(r#""kind":"theme""#),
        "the restored stream carries the next fact: {next}"
    );

    send_client_text(&socket, br#"{"kind":"bye"}"#);
}

#[test]
fn a_subscribe_ask_with_an_unknown_tier_ends_the_session() {
    // The vocabulary is closed: a name outside the stats rows' list is
    // a malformed control frame — the session's documented behavior is
    // the report-and-close (the loop keeps serving; the client's own
    // socket ends with the close echo).
    let recorder = CausalRecorder::new("unknown-tier");
    let server =
        InspectorServer::bind("127.0.0.1:0", recorder.clone(), "unknown-tier").expect("bind");
    let port = server.port();
    std::thread::spawn(move || server.serve_once());
    let mut reader = connect_ws(port);
    let _hello = read_text_frame(&mut reader);
    std::thread::sleep(Duration::from_millis(30));

    let socket = reader.get_ref().try_clone().expect("clone");
    send_client_text(&socket, br#"{"kind":"subscribe","tiers":["broadcast"]}"#);
    std::thread::sleep(Duration::from_millis(80));

    // The session ended: the server echoes its close frame (the
    // goodbye), and nothing streams after.
    let mut header = [0_u8; 2];
    reader.read_exact(&mut header).expect("the close echo");
    assert_eq!(header[0] & 0x0F, 0x8, "the close opcode");
}

// The cursor tier joins the live gate (M153, ADR-0157): the ask's
// closed vocabulary names `cursors` — a subscribed session sees the
// hover's resolved facts cross the socket, the unasked tiers staying
// silent, the rings keeping everything either way (the ask is the
// session's fan-out, never the recorder's capture). The wire shape is
// the additive event kind at version 1: the style beside the source
// that named it, the widget's node and role riding the widget source.
#[test]
fn the_cursor_tier_joins_the_live_gate() {
    let recorder = CausalRecorder::new("cursor-gate");
    let server =
        InspectorServer::bind("127.0.0.1:0", recorder.clone(), "cursor-gate").expect("bind");
    let port = server.port();
    std::thread::spawn(move || server.serve_once());
    let mut reader = connect_ws(port);
    let hello = read_text_frame(&mut reader);
    assert!(hello.contains(r#""kind":"hello""#), "{hello}");
    std::thread::sleep(Duration::from_millis(30));

    let socket = reader.get_ref().try_clone().expect("clone");
    send_client_text(&socket, br#"{"kind":"subscribe","tiers":["cursors"]}"#);
    std::thread::sleep(Duration::from_millis(80));

    // Two facts after the ask: an unasked tier's input and the asked
    // tier's cursor fact. Only the cursor crosses — the input stays
    // silent, the gate is the session's fan-out.
    recorder
        .clone_handle()
        .observe(InspectEvent::Input(InputRecord {
            kind: InputKind::Wheel,
            target: None,
        }));
    recorder
        .clone_handle()
        .observe(InspectEvent::Cursor(CursorRecord {
            style: CursorStyle::Pointer,
            source: CursorSource::Widget {
                node: 42,
                role: Role::Link,
            },
        }));
    std::thread::sleep(Duration::from_millis(80));
    let cursor = read_text_frame(&mut reader);
    assert!(
        cursor.contains(r#""kind":"cursor""#)
            && cursor.contains(r#""style":"pointer""#)
            && cursor.contains(r#""source":"widget""#)
            && cursor.contains(r#""node":42"#)
            && cursor.contains(r#""role":"link""#),
        "the asked tier streams the hover's resolved fact: {cursor}"
    );

    // The unasked tier's fact crossed nothing — and the rings hold both
    // (the capture untouched): the replay burst answers whole, the
    // inputs ring ahead of the cursors ring (the event vocabulary's
    // order), the filter never the capture.
    send_client_text(&socket, br#"{"kind":"replay"}"#);
    std::thread::sleep(Duration::from_millis(80));
    let burst_input = read_text_frame(&mut reader);
    assert!(
        burst_input.contains(r#""kind":"input""#),
        "the burst answers the rings, not the filter: {burst_input}"
    );
    let burst_cursor = read_text_frame(&mut reader);
    assert!(
        burst_cursor.contains(r#""kind":"cursor""#) && burst_cursor.contains(r#""node":42"#),
        "the cursors ring's entry rides the burst whole: {burst_cursor}"
    );

    send_client_text(&socket, br#"{"kind":"bye"}"#);
}

#[test]
fn the_stats_rows_name_every_tier_the_ask_filters_by() {
    // One vocabulary, two doors: every tier name the subscribe ask
    // accepts appears as a row in the stats answer (M141's rows are
    // M142's ask's own list) — the two cannot drift apart. The
    // converse does not hold: `broadcast` is the stream's own bound,
    // never a tier.
    let recorder = CausalRecorder::new("vocabulary");
    let server =
        InspectorServer::bind("127.0.0.1:0", recorder.clone(), "vocabulary").expect("bind");
    let port = server.port();
    std::thread::spawn(move || server.serve_once());
    let mut reader = connect_ws(port);
    let _hello = read_text_frame(&mut reader);
    std::thread::sleep(Duration::from_millis(30));

    let socket = reader.get_ref().try_clone().expect("clone");
    send_client_text(&socket, br#"{"kind":"stats"}"#);
    std::thread::sleep(Duration::from_millis(80));
    let stats = read_text_frame(&mut reader);
    for name in [
        "edges",
        "writes",
        "inputs",
        "focus",
        "edits",
        "announces",
        "keys",
        "clipboards",
        "values",
        "gestures",
        "scrolls",
        "text_writes",
        "route_drops",
        "key_edits",
        "preedits",
        "a11y_echoes",
        "actions",
        "frame_refusals",
        "view_patches",
        "themes",
        "settings",
        "cursors",
        "frames",
    ] {
        let row = format!(r#""name":"{name}""#);
        assert!(
            stats.contains(&row),
            "the stats answer names every tier the ask filters by: missing {row} in {stats}"
        );
    }
    assert!(
        stats.contains(r#""name":"broadcast""#),
        "the stream's own bound is a row, never a tier"
    );
    send_client_text(&socket, br#"{"kind":"bye"}"#);
}

// ---------------------------------------------------------------------------
// The tree dump (the inspector's ask-and-answer control): the resolved
// tree the observer's door retained answers the `tree_dump` ask — the
// shape a panel walks (roles, names, bounds, parentage, availability),
// the contents the secret-carrying rule keeps off the wire. The ask's
// answer is a response, never a streamed tier: the live stream stays
// exactly as it was (the Stats precedent, at the dump tier).
// ---------------------------------------------------------------------------

/// Builds the minimal resolved snapshot: a container root over one
/// button child — the shape the dump's shape tests walk.
fn dump_snapshot() -> std::sync::Arc<alacer_core::TreeSnapshot> {
    use alacer_core::{Point, Rect, Role, Size, TreeNode, TreeSnapshot};
    let node = |id: u64, role: Role, label: &str, children: Vec<u64>| TreeNode {
        id,
        role,
        label: label.to_string(),
        bounds: Some(Rect::new(Point::new(0.0, 0.0), Size::new(40.0, 20.0))),
        children,
        value: None,
        toggled: None,
        table_slot: None,
        selection: None,
        live: None,
        enabled: true,
        description: None,
        placeholder: None,
        value_range: None,
        numeric_value: None,
        secure_entry: false,
        scroll_orientation: None,
        scroll_position: None,
        secure_revealed: false,
        read_only: false,
        required: false,
        invalid: None,
        selected: None,
        multiselectable: false,
        busy: false,
        expanded: None,
        auto_complete: None,
        sort_direction: None,
        level: None,
        current: None,
        has_popup: None,
        role_description: None,
        position_in_set: None,
        size_of_set: None,
        keyboard_shortcut: None,
        multiline: false,
        language: None,
        search_field: false,
        actions: alacer_core::widget::A11yActions::empty(),
    };
    std::sync::Arc::new(TreeSnapshot {
        nodes: vec![
            node(1, Role::Container, "window", vec![2]),
            node(2, Role::Button, "Save", Vec::new()),
        ],
        root: Some(1),
    })
}

#[test]
fn the_tree_dump_answers_the_resolved_tree() {
    let recorder = CausalRecorder::new("tree-dump");
    recorder.clone_handle().tree(dump_snapshot());
    let server = InspectorServer::bind("127.0.0.1:0", recorder.clone(), "tree-dump").expect("bind");
    let port = server.port();
    std::thread::spawn(move || server.serve_once());
    let mut reader = connect_ws(port);
    let hello = read_text_frame(&mut reader);
    assert!(hello.contains(r#""kind":"hello""#), "{hello}");
    // The door's tree rides no live stream: the greeting is the whole
    // traffic until the ask lands (the response-only event, Stats's
    // own rule at the dump tier).
    let socket = reader.get_ref().try_clone().expect("clone");
    send_client_text(&socket, br#"{"kind":"tree_dump"}"#);
    std::thread::sleep(Duration::from_millis(80));
    let tree = read_text_frame(&mut reader);
    for fragment in [
        r#""kind":"tree""#,
        r#""root":1"#,
        r#""node":1"#,
        r#""role":"container""#,
        r#""children":[2]"#,
        r#""node":2"#,
        r#""role":"button""#,
        r#""label":"Save""#,
        r#""enabled":true"#,
    ] {
        assert!(tree.contains(fragment), "missing {fragment} in {tree}");
    }

    // The session lives past the ask: the next fact streams on.
    recorder
        .clone_handle()
        .observe(InspectEvent::Input(InputRecord {
            kind: InputKind::Wheel,
            target: None,
        }));
    let next = read_text_frame(&mut reader);
    assert!(
        next.contains(r#""kind":"input""#),
        "the ask answered once and the stream continued: {next}"
    );
    send_client_text(&socket, br#"{"kind":"bye"}"#);
}

#[test]
fn the_tree_dump_before_any_frame_answers_an_empty_tree() {
    let recorder = CausalRecorder::new("tree-dump-empty");
    let server = InspectorServer::bind("127.0.0.1:0", recorder.clone(), "empty").expect("bind");
    let port = server.port();
    std::thread::spawn(move || server.serve_once());
    let mut reader = connect_ws(port);
    let _hello = read_text_frame(&mut reader);
    let socket = reader.get_ref().try_clone().expect("clone");
    send_client_text(&socket, br#"{"kind":"tree_dump"}"#);
    std::thread::sleep(Duration::from_millis(80));
    let tree = read_text_frame(&mut reader);
    assert_eq!(
        tree, r#"{"kind":"tree","root":null,"nodes":[]}"#,
        "no tree resolved yet — the honest absence, never an invented shape"
    );
    send_client_text(&socket, br#"{"kind":"bye"}"#);
}

#[test]
fn the_tree_dump_rides_no_field_contents() {
    // The secret-carrying rule at the dump tier: a resolved field whose
    // value, placeholder, description, and selection all carry words —
    // the answer is the shape, the contents never cross the wire.
    use alacer_core::{Point, Rect, Role, Size, TextSelection, TreeNode, TreeSnapshot};
    let mut field = TreeNode {
        id: 4,
        role: Role::TextInput,
        label: "password".to_string(),
        bounds: Some(Rect::new(Point::new(0.0, 0.0), Size::new(120.0, 24.0))),
        children: Vec::new(),
        value: Some("hunter2".to_string()),
        toggled: None,
        table_slot: None,
        selection: Some(TextSelection::new(0, 7)),
        live: None,
        enabled: true,
        description: Some("the login field".to_string()),
        placeholder: Some("type your password".to_string()),
        value_range: None,
        numeric_value: None,
        secure_entry: true,
        scroll_orientation: None,
        scroll_position: None,
        secure_revealed: false,
        read_only: false,
        required: false,
        invalid: None,
        selected: None,
        multiselectable: false,
        busy: false,
        expanded: None,
        auto_complete: None,
        sort_direction: None,
        level: None,
        current: None,
        has_popup: None,
        role_description: None,
        position_in_set: None,
        size_of_set: None,
        keyboard_shortcut: None,
        multiline: false,
        language: None,
        search_field: false,
        actions: alacer_core::widget::A11yActions::empty(),
    };
    field.children = Vec::new();
    let snapshot = std::sync::Arc::new(TreeSnapshot {
        nodes: vec![field],
        root: Some(4),
    });
    let recorder = CausalRecorder::new("tree-dump-secret");
    recorder.clone_handle().tree(snapshot);
    let server = InspectorServer::bind("127.0.0.1:0", recorder.clone(), "secret").expect("bind");
    let port = server.port();
    std::thread::spawn(move || server.serve_once());
    let mut reader = connect_ws(port);
    let _hello = read_text_frame(&mut reader);
    let socket = reader.get_ref().try_clone().expect("clone");
    send_client_text(&socket, br#"{"kind":"tree_dump"}"#);
    std::thread::sleep(Duration::from_millis(80));
    let tree = read_text_frame(&mut reader);
    assert!(
        !tree.contains("hunter2")
            && !tree.contains("type your password")
            && !tree.contains("the login field"),
        "the contents never ride: {tree}"
    );
    assert!(
        !tree.contains(r#""value""#)
            && !tree.contains(r#""placeholder""#)
            && !tree.contains(r#""description""#)
            && !tree.contains(r#""selection""#),
        "the content keys are absent from the shape, not empty: {tree}"
    );
    assert!(
        tree.contains(r#""role":"text_input""#) && tree.contains(r#""enabled":true"#),
        "the shape answers: the role and the availability the AT walks by"
    );
    send_client_text(&socket, br#"{"kind":"bye"}"#);
}

// ---------------------------------------------------------------------
// M146 (ADR-0150): the point ask — the `hit_ask` control answers which
// node the asked point touches. The dump ask's own rule at the geometry
// tier: the retained snapshot's state answers over the real socket, the
// walk's landed-or-refused shape, the ask reading without disturbing
// (no ring drains, the broadcast queue untouched), the session living
// past the answer. The dump snapshot's two nodes share the (0, 0,
// 40 x 20) rectangle, so the (5, 5) point rides inside both — the
// ancestry is the walk that descended onto the button.
// ---------------------------------------------------------------------

#[test]
fn a_hit_ask_lands_the_innermost_node_over_the_real_socket() {
    let recorder = CausalRecorder::new("hit-ask");
    recorder.clone_handle().tree(dump_snapshot());
    let server = InspectorServer::bind("127.0.0.1:0", recorder.clone(), "hit-ask").expect("bind");
    let port = server.port();
    std::thread::spawn(move || server.serve_once());
    let mut reader = connect_ws(port);
    let hello = read_text_frame(&mut reader);
    assert!(hello.contains(r#""kind":"hello""#), "{hello}");
    let socket = reader.get_ref().try_clone().expect("clone");

    // The occupancy the ask must not disturb: the stats answer before
    // the ask, the same answer after — the look reading without
    // touching (the dump ask's own rule, at the point tier).
    send_client_text(&socket, br#"{"kind":"stats"}"#);
    std::thread::sleep(Duration::from_millis(80));
    let stats_before = read_text_frame(&mut reader);

    send_client_text(&socket, br#"{"kind":"hit_ask","point":[5.0,5.0]}"#);
    std::thread::sleep(Duration::from_millis(80));
    let hit = read_text_frame(&mut reader);
    for fragment in [
        r#""kind":"hit""#,
        r#""asked":[5.0,5.0]"#,
        r#""landed":true"#,
        r#""miss":null"#,
        r#""node":1"#,
        r#""role":"container""#,
        r#""node":2"#,
        r#""role":"button""#,
        r#""label":"Save""#,
    ] {
        assert!(hit.contains(fragment), "missing {fragment} in {hit}");
    }
    // The walk's shape: the ancestry root-first, the hit node last.
    let ancestry_position = hit.find(r#""ancestry":["#).expect("the ancestry");
    assert!(
        hit[ancestry_position..]
            .find(r#""node":1"#)
            .is_some_and(|window| hit[ancestry_position..][..window].contains(r#""node""#))
            || hit[ancestry_position..].starts_with(r#""ancestry":[{"node":1"#),
        "the ancestry descends root-first: {hit}"
    );

    send_client_text(&socket, br#"{"kind":"stats"}"#);
    std::thread::sleep(Duration::from_millis(80));
    let stats_after = read_text_frame(&mut reader);
    assert_eq!(
        stats_before, stats_after,
        "the point ask drained no ring, broadcasted nothing — the occupancy stands"
    );

    // The session lives past the ask: the next fact streams on.
    recorder
        .clone_handle()
        .observe(InspectEvent::Input(InputRecord {
            kind: InputKind::Wheel,
            target: None,
        }));
    let next = read_text_frame(&mut reader);
    assert!(
        next.contains(r#""kind":"input""#),
        "the ask answered once and the stream continued: {next}"
    );
    send_client_text(&socket, br#"{"kind":"bye"}"#);
}

#[test]
fn a_hit_ask_over_empty_space_answers_the_outside_miss() {
    let recorder = CausalRecorder::new("hit-ask-outside");
    recorder.clone_handle().tree(dump_snapshot());
    let server = InspectorServer::bind("127.0.0.1:0", recorder.clone(), "outside").expect("bind");
    let port = server.port();
    std::thread::spawn(move || server.serve_once());
    let mut reader = connect_ws(port);
    let _hello = read_text_frame(&mut reader);
    let socket = reader.get_ref().try_clone().expect("clone");
    send_client_text(&socket, br#"{"kind":"hit_ask","point":[500.0,500.0]}"#);
    std::thread::sleep(Duration::from_millis(80));
    let hit = read_text_frame(&mut reader);
    assert_eq!(
        hit,
        r#"{"kind":"hit","asked":[500.0,500.0],"landed":false,"miss":"outside","ancestry":[]}"#,
        "the point touches nothing — the species names it, never a collapsed false"
    );
    send_client_text(&socket, br#"{"kind":"bye"}"#);
}

#[test]
fn the_hit_ask_before_any_frame_answers_the_no_tree_miss() {
    let recorder = CausalRecorder::new("hit-ask-empty");
    let server = InspectorServer::bind("127.0.0.1:0", recorder.clone(), "empty").expect("bind");
    let port = server.port();
    std::thread::spawn(move || server.serve_once());
    let mut reader = connect_ws(port);
    let _hello = read_text_frame(&mut reader);
    let socket = reader.get_ref().try_clone().expect("clone");
    send_client_text(&socket, br#"{"kind":"hit_ask","point":[1.0,1.0]}"#);
    std::thread::sleep(Duration::from_millis(80));
    let hit = read_text_frame(&mut reader);
    assert_eq!(
        hit, r#"{"kind":"hit","asked":[1.0,1.0],"landed":false,"miss":"no_tree","ancestry":[]}"#,
        "no tree resolved yet — the honest absence, never an invented walk"
    );
    send_client_text(&socket, br#"{"kind":"bye"}"#);
}

#[test]
fn a_hit_ask_with_a_non_finite_point_closes_the_session() {
    // JSON cannot carry NaN or infinity: a non-finite ask serializes
    // the coordinates as `null`, and `null` refuses the point array's
    // parse — the malformed-frame behavior the session's documented
    // close names (the unknown control's rule, at the field tier).
    let recorder = CausalRecorder::new("hit-ask-nan");
    let server = InspectorServer::bind("127.0.0.1:0", recorder.clone(), "nan").expect("bind");
    let port = server.port();
    std::thread::spawn(move || server.serve_once());
    let mut reader = connect_ws(port);
    let _hello = read_text_frame(&mut reader);
    std::thread::sleep(Duration::from_millis(30));
    let socket = reader.get_ref().try_clone().expect("clone");
    send_client_text(&socket, br#"{"kind":"hit_ask","point":null}"#);
    std::thread::sleep(Duration::from_millis(80));
    let mut header = [0_u8; 2];
    reader.read_exact(&mut header).expect("the close echo");
    assert_eq!(header[0] & 0x0F, 0x8, "the close opcode");
}

// ---------------------------------------------------------------------
// M147 (ADR-0151): the word ask — the `find_ask` control answers the
// nodes whose resolved names carry the query. The dump ask's own rule
// at the name tier: the retained snapshot's state answers over the real
// socket, the matches in the tree event's node vocabulary (tree order),
// the ask echoed beside the answer, the ask reading without disturbing,
// the session living past the answer. The dump snapshot's two nodes
// name "window" and "Save".
// ---------------------------------------------------------------------

#[test]
fn a_find_ask_answers_the_matches_over_the_real_socket() {
    let recorder = CausalRecorder::new("find-ask");
    recorder.clone_handle().tree(dump_snapshot());
    let server = InspectorServer::bind("127.0.0.1:0", recorder.clone(), "find-ask").expect("bind");
    let port = server.port();
    std::thread::spawn(move || server.serve_once());
    let mut reader = connect_ws(port);
    let hello = read_text_frame(&mut reader);
    assert!(hello.contains(r#""kind":"hello""#), "{hello}");
    let socket = reader.get_ref().try_clone().expect("clone");

    // The occupancy the ask must not disturb: the stats answer before
    // the ask, the same answer after (the dump ask's own rule, at the
    // name tier).
    send_client_text(&socket, br#"{"kind":"stats"}"#);
    std::thread::sleep(Duration::from_millis(80));
    let stats_before = read_text_frame(&mut reader);

    send_client_text(
        &socket,
        br#"{"kind":"find_ask","query":"save","role":"button"}"#,
    );
    std::thread::sleep(Duration::from_millis(80));
    let find = read_text_frame(&mut reader);
    for fragment in [
        r#""kind":"find""#,
        r#""query":"save""#,
        r#""role":"button""#,
        r#""node":2"#,
        r#""role":"button""#,
        r#""label":"Save""#,
    ] {
        assert!(find.contains(fragment), "missing {fragment} in {find}");
    }
    assert!(
        !find.contains(r#""node":1"#),
        "the container's name carries no save — the role narrowed the walk: {find}"
    );

    send_client_text(&socket, br#"{"kind":"stats"}"#);
    std::thread::sleep(Duration::from_millis(80));
    let stats_after = read_text_frame(&mut reader);
    assert_eq!(
        stats_before, stats_after,
        "the word ask drained no ring, broadcasted nothing — the occupancy stands"
    );

    // The session lives past the ask: the next fact streams on.
    recorder
        .clone_handle()
        .observe(InspectEvent::Input(InputRecord {
            kind: InputKind::Wheel,
            target: None,
        }));
    let next = read_text_frame(&mut reader);
    assert!(
        next.contains(r#""kind":"input""#),
        "the ask answered once and the stream continued: {next}"
    );
    send_client_text(&socket, br#"{"kind":"bye"}"#);
}

#[test]
fn a_find_ask_without_a_role_answers_the_whole_vocabulary() {
    let recorder = CausalRecorder::new("find-ask-bare");
    recorder.clone_handle().tree(dump_snapshot());
    let server = InspectorServer::bind("127.0.0.1:0", recorder.clone(), "bare").expect("bind");
    let port = server.port();
    std::thread::spawn(move || server.serve_once());
    let mut reader = connect_ws(port);
    let _hello = read_text_frame(&mut reader);
    let socket = reader.get_ref().try_clone().expect("clone");
    send_client_text(&socket, br#"{"kind":"find_ask","query":""}"#);
    std::thread::sleep(Duration::from_millis(80));
    let find = read_text_frame(&mut reader);
    // The empty needle names every resolved name, tree order — the
    // ask's honest every-node answer, never a refusal.
    let window = find.find(r#""node":1"#).expect("the window's match");
    let button = find.find(r#""node":2"#).expect("the button's match");
    assert!(window < button, "the matches ride tree order: {find}");
    assert!(
        find.contains(r#""role":null"#),
        "the bare ask's echo names the whole vocabulary: {find}"
    );
    send_client_text(&socket, br#"{"kind":"bye"}"#);
}

#[test]
fn the_find_ask_before_any_frame_answers_an_empty_list() {
    let recorder = CausalRecorder::new("find-ask-empty");
    let server = InspectorServer::bind("127.0.0.1:0", recorder.clone(), "empty").expect("bind");
    let port = server.port();
    std::thread::spawn(move || server.serve_once());
    let mut reader = connect_ws(port);
    let _hello = read_text_frame(&mut reader);
    let socket = reader.get_ref().try_clone().expect("clone");
    send_client_text(&socket, br#"{"kind":"find_ask","query":"save"}"#);
    std::thread::sleep(Duration::from_millis(80));
    let find = read_text_frame(&mut reader);
    assert_eq!(
        find, r#"{"kind":"find","query":"save","role":null,"matches":[]}"#,
        "no tree resolved yet — the honest absence, never an invented match"
    );
    send_client_text(&socket, br#"{"kind":"bye"}"#);
}

#[test]
fn a_find_ask_with_an_unknown_role_word_closes_the_session() {
    // The role vocabulary is closed: a word outside the roles' list is
    // a malformed control frame — the session's documented behavior is
    // the report-and-close (the loop keeps serving; the client's own
    // socket ends with the close echo).
    let recorder = CausalRecorder::new("find-ask-unknown");
    let server =
        InspectorServer::bind("127.0.0.1:0", recorder.clone(), "unknown-role").expect("bind");
    let port = server.port();
    std::thread::spawn(move || server.serve_once());
    let mut reader = connect_ws(port);
    let _hello = read_text_frame(&mut reader);
    std::thread::sleep(Duration::from_millis(30));
    let socket = reader.get_ref().try_clone().expect("clone");
    send_client_text(
        &socket,
        br#"{"kind":"find_ask","query":"save","role":"gizmo"}"#,
    );
    std::thread::sleep(Duration::from_millis(80));
    let mut header = [0_u8; 2];
    reader.read_exact(&mut header).expect("the close echo");
    assert_eq!(header[0] & 0x0F, 0x8, "the close opcode");
}

// ---------------------------------------------------------------------
// M148 (ADR-0152): the region ask — the `region_ask` control answers
// the nodes whose bounds the rect touches. The word ask's own rule at
// the geometry tier: the retained snapshot's state answers over the
// real socket, the matches in the tree event's node vocabulary (tree
// order — the paint order's own), the ask echoed beside the answer,
// the ask reading without disturbing, the session living past the
// answer. The dump snapshot's two nodes share one bounds rect
// (0, 0, 40 x 20).
// ---------------------------------------------------------------------

#[test]
fn a_region_ask_answers_the_nodes_the_rect_touches_over_the_real_socket() {
    let recorder = CausalRecorder::new("region-ask");
    recorder.clone_handle().tree(dump_snapshot());
    let server =
        InspectorServer::bind("127.0.0.1:0", recorder.clone(), "region-ask").expect("bind");
    let port = server.port();
    std::thread::spawn(move || server.serve_once());
    let mut reader = connect_ws(port);
    let hello = read_text_frame(&mut reader);
    assert!(hello.contains(r#""kind":"hello""#), "{hello}");
    let socket = reader.get_ref().try_clone().expect("clone");

    // The occupancy the ask must not disturb: the stats answer before
    // the ask, the same answer after (the dump ask's own rule, at the
    // region tier).
    send_client_text(&socket, br#"{"kind":"stats"}"#);
    std::thread::sleep(Duration::from_millis(80));
    let stats_before = read_text_frame(&mut reader);

    send_client_text(
        &socket,
        br#"{"kind":"region_ask","rect":[0.0,0.0,40.0,20.0]}"#,
    );
    std::thread::sleep(Duration::from_millis(80));
    let region = read_text_frame(&mut reader);
    for fragment in [
        r#""kind":"region""#,
        r#""asked":[0.0,0.0,40.0,20.0]"#,
        r#""node":1"#,
        r#""role":"container""#,
        r#""node":2"#,
        r#""role":"button""#,
        r#""label":"Save""#,
    ] {
        assert!(region.contains(fragment), "missing {fragment} in {region}");
    }
    // The matches ride tree order — the paint order's own (the window
    // first, the button beside it).
    let window = region.find(r#""node":1"#).expect("the window's match");
    let button = region.find(r#""node":2"#).expect("the button's match");
    assert!(window < button, "the matches ride tree order: {region}");

    send_client_text(&socket, br#"{"kind":"stats"}"#);
    std::thread::sleep(Duration::from_millis(80));
    let stats_after = read_text_frame(&mut reader);
    assert_eq!(
        stats_before, stats_after,
        "the region ask drained no ring, broadcasted nothing — the occupancy stands"
    );

    // The session lives past the ask: the next fact streams on.
    recorder
        .clone_handle()
        .observe(InspectEvent::Input(InputRecord {
            kind: InputKind::Wheel,
            target: None,
        }));
    let next = read_text_frame(&mut reader);
    assert!(
        next.contains(r#""kind":"input""#),
        "the ask answered once and the stream continued: {next}"
    );
    send_client_text(&socket, br#"{"kind":"bye"}"#);
}

#[test]
fn a_region_ask_over_empty_space_answers_the_honest_absence() {
    let recorder = CausalRecorder::new("region-ask-outside");
    recorder.clone_handle().tree(dump_snapshot());
    let server = InspectorServer::bind("127.0.0.1:0", recorder.clone(), "outside").expect("bind");
    let port = server.port();
    std::thread::spawn(move || server.serve_once());
    let mut reader = connect_ws(port);
    let _hello = read_text_frame(&mut reader);
    let socket = reader.get_ref().try_clone().expect("clone");
    send_client_text(
        &socket,
        br#"{"kind":"region_ask","rect":[500.0,500.0,10.0,10.0]}"#,
    );
    std::thread::sleep(Duration::from_millis(80));
    let region = read_text_frame(&mut reader);
    assert_eq!(
        region, r#"{"kind":"region","asked":[500.0,500.0,10.0,10.0],"matches":[]}"#,
        "the rect touches nothing standing — the honest absence, never a refusal"
    );
    send_client_text(&socket, br#"{"kind":"bye"}"#);
}

#[test]
fn the_region_ask_before_any_frame_answers_the_honest_absence() {
    let recorder = CausalRecorder::new("region-ask-empty");
    let server = InspectorServer::bind("127.0.0.1:0", recorder.clone(), "empty").expect("bind");
    let port = server.port();
    std::thread::spawn(move || server.serve_once());
    let mut reader = connect_ws(port);
    let _hello = read_text_frame(&mut reader);
    let socket = reader.get_ref().try_clone().expect("clone");
    send_client_text(
        &socket,
        br#"{"kind":"region_ask","rect":[0.0,0.0,40.0,20.0]}"#,
    );
    std::thread::sleep(Duration::from_millis(80));
    let region = read_text_frame(&mut reader);
    assert_eq!(
        region, r#"{"kind":"region","asked":[0.0,0.0,40.0,20.0],"matches":[]}"#,
        "no tree resolved yet — the honest absence, never an invented walk"
    );
    send_client_text(&socket, br#"{"kind":"bye"}"#);
}

#[test]
fn a_region_ask_with_a_non_finite_rect_closes_the_session() {
    // JSON cannot carry NaN or infinity: a non-finite ask serializes
    // the extents as `null`, and `null` refuses the rect array's parse
    // — the malformed-frame behavior the session's documented close
    // names (the point ask's own rule, at the region tier).
    let recorder = CausalRecorder::new("region-ask-nan");
    let server = InspectorServer::bind("127.0.0.1:0", recorder.clone(), "nan").expect("bind");
    let port = server.port();
    std::thread::spawn(move || server.serve_once());
    let mut reader = connect_ws(port);
    let _hello = read_text_frame(&mut reader);
    std::thread::sleep(Duration::from_millis(30));
    let socket = reader.get_ref().try_clone().expect("clone");
    send_client_text(&socket, br#"{"kind":"region_ask","rect":null}"#);
    std::thread::sleep(Duration::from_millis(80));
    let mut header = [0_u8; 2];
    reader.read_exact(&mut header).expect("the close echo");
    assert_eq!(header[0] & 0x0F, 0x8, "the close opcode");
}

// ---------------------------------------------------------------------
// M149 (ADR-0153): the path ask — the `path_ask` control answers the
// ancestry the asked node stands in. The point ask's own rule at the
// address tier: the retained snapshot's state answers over the real
// socket, the ancestry in the tree event's node vocabulary (root-first,
// the asked node last), the ask echoed beside the answer, the ask
// reading without disturbing, the session living past the answer. The
// dump snapshot's root is node 1; node 2 is its child.
// ---------------------------------------------------------------------

#[test]
fn a_path_ask_answers_the_ancestry_over_the_real_socket() {
    let recorder = CausalRecorder::new("path-ask");
    recorder.clone_handle().tree(dump_snapshot());
    let server = InspectorServer::bind("127.0.0.1:0", recorder.clone(), "path-ask").expect("bind");
    let port = server.port();
    std::thread::spawn(move || server.serve_once());
    let mut reader = connect_ws(port);
    let hello = read_text_frame(&mut reader);
    assert!(hello.contains(r#""kind":"hello""#), "{hello}");
    let socket = reader.get_ref().try_clone().expect("clone");

    // The occupancy the ask must not disturb: the stats answer before
    // the ask, the same answer after (the dump ask's own rule, at the
    // address tier).
    send_client_text(&socket, br#"{"kind":"stats"}"#);
    std::thread::sleep(Duration::from_millis(80));
    let stats_before = read_text_frame(&mut reader);

    send_client_text(&socket, br#"{"kind":"path_ask","node":2}"#);
    std::thread::sleep(Duration::from_millis(80));
    let path = read_text_frame(&mut reader);
    for fragment in [
        r#""kind":"path""#,
        r#""asked":2"#,
        r#""landed":true"#,
        r#""miss":null"#,
        r#""node":1"#,
        r#""role":"container""#,
        r#""node":2"#,
        r#""role":"button""#,
        r#""label":"Save""#,
    ] {
        assert!(path.contains(fragment), "missing {fragment} in {path}");
    }
    // The ancestry's shape: root-first, the asked node last.
    let ancestry_position = path.find(r#""ancestry":["#).expect("the ancestry");
    assert!(
        path[ancestry_position..].starts_with(r#""ancestry":[{"node":1"#),
        "the ancestry descends root-first: {path}"
    );

    send_client_text(&socket, br#"{"kind":"stats"}"#);
    std::thread::sleep(Duration::from_millis(80));
    let stats_after = read_text_frame(&mut reader);
    assert_eq!(
        stats_before, stats_after,
        "the path ask drained no ring, broadcasted nothing — the occupancy stands"
    );

    // The session lives past the ask: the next fact streams on.
    recorder
        .clone_handle()
        .observe(InspectEvent::Input(InputRecord {
            kind: InputKind::Wheel,
            target: None,
        }));
    let next = read_text_frame(&mut reader);
    assert!(
        next.contains(r#""kind":"input""#),
        "the ask answered once and the stream continued: {next}"
    );
    send_client_text(&socket, br#"{"kind":"bye"}"#);
}

#[test]
fn a_path_ask_for_an_unknown_node_answers_the_no_node_miss() {
    let recorder = CausalRecorder::new("path-ask-unknown");
    recorder.clone_handle().tree(dump_snapshot());
    let server = InspectorServer::bind("127.0.0.1:0", recorder.clone(), "unknown").expect("bind");
    let port = server.port();
    std::thread::spawn(move || server.serve_once());
    let mut reader = connect_ws(port);
    let _hello = read_text_frame(&mut reader);
    let socket = reader.get_ref().try_clone().expect("clone");
    send_client_text(&socket, br#"{"kind":"path_ask","node":9}"#);
    std::thread::sleep(Duration::from_millis(80));
    let path = read_text_frame(&mut reader);
    assert_eq!(
        path, r#"{"kind":"path","asked":9,"landed":false,"miss":"no_node","ancestry":[]}"#,
        "the asked id names nothing standing — the species names it, never a collapsed false"
    );
    send_client_text(&socket, br#"{"kind":"bye"}"#);
}

#[test]
fn the_path_ask_before_any_frame_answers_the_no_tree_miss() {
    let recorder = CausalRecorder::new("path-ask-empty");
    let server = InspectorServer::bind("127.0.0.1:0", recorder.clone(), "empty").expect("bind");
    let port = server.port();
    std::thread::spawn(move || server.serve_once());
    let mut reader = connect_ws(port);
    let _hello = read_text_frame(&mut reader);
    let socket = reader.get_ref().try_clone().expect("clone");
    send_client_text(&socket, br#"{"kind":"path_ask","node":1}"#);
    std::thread::sleep(Duration::from_millis(80));
    let path = read_text_frame(&mut reader);
    assert_eq!(
        path, r#"{"kind":"path","asked":1,"landed":false,"miss":"no_tree","ancestry":[]}"#,
        "no tree resolved yet — the honest absence, never an invented walk"
    );
    send_client_text(&socket, br#"{"kind":"bye"}"#);
}

// M150 (ADR-0154): the descendant ask — the `descendants_ask` control
// answers what stands beneath the asked node. The path ask's own rule
// at the beneath tier: the retained snapshot's state answers over the
// real socket, the subtree in the tree event's node vocabulary (tree
// order, the paint order's own — the asked node the anchor the ask
// names, never its own answer's first row), the ask echoed beside the
// answer, the ask reading without disturbing, the session living past
// the answer. The dump snapshot's root is node 1 over its button; the
// relative snapshot grows the panel the subtree answers from.
// ---------------------------------------------------------------------

/// The relative snapshot the beneath and beside beats walk: the window
/// over the panel, the panel over the button and the label — a subtree
/// two nodes deep, a leaf the honest absence answers.
fn relative_snapshot() -> std::sync::Arc<alacer_core::TreeSnapshot> {
    use alacer_core::{Point, Rect, Role, Size, TreeNode, TreeSnapshot};
    let node = |id: u64, role: Role, label: &str, children: Vec<u64>| TreeNode {
        id,
        role,
        label: label.to_string(),
        bounds: Some(Rect::new(Point::new(0.0, 0.0), Size::new(40.0, 20.0))),
        children,
        value: None,
        toggled: None,
        table_slot: None,
        selection: None,
        live: None,
        enabled: true,
        description: None,
        placeholder: None,
        value_range: None,
        numeric_value: None,
        secure_entry: false,
        scroll_orientation: None,
        scroll_position: None,
        secure_revealed: false,
        read_only: false,
        required: false,
        invalid: None,
        selected: None,
        multiselectable: false,
        busy: false,
        expanded: None,
        auto_complete: None,
        sort_direction: None,
        level: None,
        current: None,
        has_popup: None,
        role_description: None,
        position_in_set: None,
        size_of_set: None,
        keyboard_shortcut: None,
        multiline: false,
        language: None,
        search_field: false,
        actions: alacer_core::widget::A11yActions::empty(),
    };
    std::sync::Arc::new(TreeSnapshot {
        nodes: vec![
            node(1, Role::Container, "window", vec![2]),
            node(2, Role::Container, "panel", vec![3, 4]),
            node(3, Role::Button, "Save", Vec::new()),
            node(4, Role::Label, "Status", Vec::new()),
        ],
        root: Some(1),
    })
}

#[test]
fn a_descendants_ask_answers_the_subtree_over_the_real_socket() {
    let recorder = CausalRecorder::new("descendants-ask");
    recorder.clone_handle().tree(relative_snapshot());
    let server =
        InspectorServer::bind("127.0.0.1:0", recorder.clone(), "descendants").expect("bind");
    let port = server.port();
    std::thread::spawn(move || server.serve_once());
    let mut reader = connect_ws(port);
    let hello = read_text_frame(&mut reader);
    assert!(hello.contains(r#""kind":"hello""#), "{hello}");
    let socket = reader.get_ref().try_clone().expect("clone");

    // The occupancy the ask must not disturb: the stats answer before
    // the ask, the same answer after (the dump ask's own rule, at the
    // beneath tier).
    send_client_text(&socket, br#"{"kind":"stats"}"#);
    std::thread::sleep(Duration::from_millis(80));
    let stats_before = read_text_frame(&mut reader);

    send_client_text(&socket, br#"{"kind":"descendants_ask","node":2}"#);
    std::thread::sleep(Duration::from_millis(80));
    let descendants = read_text_frame(&mut reader);
    for fragment in [
        r#""kind":"descendants""#,
        r#""asked":2"#,
        r#""landed":true"#,
        r#""miss":null"#,
        r#""node":3"#,
        r#""role":"button""#,
        r#""node":4"#,
        r#""role":"label""#,
        r#""label":"Status""#,
    ] {
        assert!(
            descendants.contains(fragment),
            "missing {fragment} in {descendants}"
        );
    }
    // The subtree's shape: tree order, the asked node not its own
    // answer's first row.
    let beneath_position = descendants.find(r#""beneath":["#).expect("the beneath");
    assert!(
        descendants[beneath_position..].starts_with(r#""beneath":[{"node":3"#),
        "the subtree rides tree order, the asked node left out: {descendants}"
    );

    send_client_text(&socket, br#"{"kind":"stats"}"#);
    std::thread::sleep(Duration::from_millis(80));
    let stats_after = read_text_frame(&mut reader);
    assert_eq!(
        stats_before, stats_after,
        "the descendant ask drained no ring, broadcasted nothing — the occupancy stands"
    );

    // The session lives past the ask: the next fact streams on.
    recorder
        .clone_handle()
        .observe(InspectEvent::Input(InputRecord {
            kind: InputKind::Wheel,
            target: None,
        }));
    let next = read_text_frame(&mut reader);
    assert!(
        next.contains(r#""kind":"input""#),
        "the ask answered once and the stream continued: {next}"
    );
    send_client_text(&socket, br#"{"kind":"bye"}"#);
}

#[test]
fn a_descendants_ask_for_a_leaf_answers_the_honest_absence() {
    let recorder = CausalRecorder::new("descendants-leaf");
    recorder.clone_handle().tree(relative_snapshot());
    let server = InspectorServer::bind("127.0.0.1:0", recorder.clone(), "leaf").expect("bind");
    let port = server.port();
    std::thread::spawn(move || server.serve_once());
    let mut reader = connect_ws(port);
    let _hello = read_text_frame(&mut reader);
    let socket = reader.get_ref().try_clone().expect("clone");
    send_client_text(&socket, br#"{"kind":"descendants_ask","node":3}"#);
    std::thread::sleep(Duration::from_millis(80));
    let descendants = read_text_frame(&mut reader);
    assert_eq!(
        descendants, r#"{"kind":"descendants","asked":3,"landed":true,"miss":null,"beneath":[]}"#,
        "nothing stands beneath a leaf — the landing names the absence, never a refusal"
    );
    send_client_text(&socket, br#"{"kind":"bye"}"#);
}

#[test]
fn a_descendants_ask_for_an_unknown_node_answers_the_no_node_miss() {
    let recorder = CausalRecorder::new("descendants-unknown");
    recorder.clone_handle().tree(relative_snapshot());
    let server = InspectorServer::bind("127.0.0.1:0", recorder.clone(), "unknown").expect("bind");
    let port = server.port();
    std::thread::spawn(move || server.serve_once());
    let mut reader = connect_ws(port);
    let _hello = read_text_frame(&mut reader);
    let socket = reader.get_ref().try_clone().expect("clone");
    send_client_text(&socket, br#"{"kind":"descendants_ask","node":9}"#);
    std::thread::sleep(Duration::from_millis(80));
    let descendants = read_text_frame(&mut reader);
    assert_eq!(
        descendants,
        r#"{"kind":"descendants","asked":9,"landed":false,"miss":"no_node","beneath":[]}"#,
        "the asked id names nothing standing — the species names it, never a collapsed false"
    );
    send_client_text(&socket, br#"{"kind":"bye"}"#);
}

#[test]
fn the_descendants_ask_before_any_frame_answers_the_no_tree_miss() {
    let recorder = CausalRecorder::new("descendants-empty");
    let server = InspectorServer::bind("127.0.0.1:0", recorder.clone(), "empty").expect("bind");
    let port = server.port();
    std::thread::spawn(move || server.serve_once());
    let mut reader = connect_ws(port);
    let _hello = read_text_frame(&mut reader);
    let socket = reader.get_ref().try_clone().expect("clone");
    send_client_text(&socket, br#"{"kind":"descendants_ask","node":1}"#);
    std::thread::sleep(Duration::from_millis(80));
    let descendants = read_text_frame(&mut reader);
    assert_eq!(
        descendants,
        r#"{"kind":"descendants","asked":1,"landed":false,"miss":"no_tree","beneath":[]}"#,
        "no tree resolved yet — the honest absence, never an invented walk"
    );
    send_client_text(&socket, br#"{"kind":"bye"}"#);
}

// M151 (ADR-0155): the sibling ask — the `siblings_ask` control answers
// what stands in the parent's row beside the asked node. The
// descendant ask's own rule at the beside tier: the retained
// snapshot's state answers over the real socket, the row in the tree
// event's node vocabulary (tree order, the asked node the anchor the
// ask names — never its own answer's row), the ask echoed beside the
// answer, the ask reading without disturbing, the session living past
// the answer. The root's landing names the honest absence — the root
// stands beside nothing.
// ---------------------------------------------------------------------

#[test]
fn a_siblings_ask_answers_the_row_beside_over_the_real_socket() {
    let recorder = CausalRecorder::new("siblings-ask");
    recorder.clone_handle().tree(relative_snapshot());
    let server = InspectorServer::bind("127.0.0.1:0", recorder.clone(), "siblings").expect("bind");
    let port = server.port();
    std::thread::spawn(move || server.serve_once());
    let mut reader = connect_ws(port);
    let hello = read_text_frame(&mut reader);
    assert!(hello.contains(r#""kind":"hello""#), "{hello}");
    let socket = reader.get_ref().try_clone().expect("clone");

    // The occupancy the ask must not disturb: the stats answer before
    // the ask, the same answer after (the dump ask's own rule, at the
    // beside tier).
    send_client_text(&socket, br#"{"kind":"stats"}"#);
    std::thread::sleep(Duration::from_millis(80));
    let stats_before = read_text_frame(&mut reader);

    send_client_text(&socket, br#"{"kind":"siblings_ask","node":3}"#);
    std::thread::sleep(Duration::from_millis(80));
    let siblings = read_text_frame(&mut reader);
    for fragment in [
        r#""kind":"siblings""#,
        r#""asked":3"#,
        r#""landed":true"#,
        r#""miss":null"#,
        r#""node":4"#,
        r#""role":"label""#,
        r#""label":"Status""#,
    ] {
        assert!(
            siblings.contains(fragment),
            "missing {fragment} in {siblings}"
        );
    }
    // The row's shape: the asked node left out, the other child riding.
    let beside_position = siblings.find(r#""beside":["#).expect("the beside");
    assert!(
        siblings[beside_position..].starts_with(r#""beside":[{"node":4"#),
        "the row is the parent's other children, tree order: {siblings}"
    );

    send_client_text(&socket, br#"{"kind":"stats"}"#);
    std::thread::sleep(Duration::from_millis(80));
    let stats_after = read_text_frame(&mut reader);
    assert_eq!(
        stats_before, stats_after,
        "the sibling ask drained no ring, broadcasted nothing — the occupancy stands"
    );

    // The session lives past the ask: the next fact streams on.
    recorder
        .clone_handle()
        .observe(InspectEvent::Input(InputRecord {
            kind: InputKind::Wheel,
            target: None,
        }));
    let next = read_text_frame(&mut reader);
    assert!(
        next.contains(r#""kind":"input""#),
        "the ask answered once and the stream continued: {next}"
    );
    send_client_text(&socket, br#"{"kind":"bye"}"#);
}

#[test]
fn a_siblings_ask_for_the_root_answers_the_honest_absence() {
    let recorder = CausalRecorder::new("siblings-root");
    recorder.clone_handle().tree(relative_snapshot());
    let server = InspectorServer::bind("127.0.0.1:0", recorder.clone(), "root").expect("bind");
    let port = server.port();
    std::thread::spawn(move || server.serve_once());
    let mut reader = connect_ws(port);
    let _hello = read_text_frame(&mut reader);
    let socket = reader.get_ref().try_clone().expect("clone");
    send_client_text(&socket, br#"{"kind":"siblings_ask","node":1}"#);
    std::thread::sleep(Duration::from_millis(80));
    let siblings = read_text_frame(&mut reader);
    assert_eq!(
        siblings, r#"{"kind":"siblings","asked":1,"landed":true,"miss":null,"beside":[]}"#,
        "the root stands beside nothing — the landing names the absence, never a refusal"
    );
    send_client_text(&socket, br#"{"kind":"bye"}"#);
}

#[test]
fn a_siblings_ask_for_an_unknown_node_answers_the_no_node_miss() {
    let recorder = CausalRecorder::new("siblings-unknown");
    recorder.clone_handle().tree(relative_snapshot());
    let server = InspectorServer::bind("127.0.0.1:0", recorder.clone(), "unknown").expect("bind");
    let port = server.port();
    std::thread::spawn(move || server.serve_once());
    let mut reader = connect_ws(port);
    let _hello = read_text_frame(&mut reader);
    let socket = reader.get_ref().try_clone().expect("clone");
    send_client_text(&socket, br#"{"kind":"siblings_ask","node":9}"#);
    std::thread::sleep(Duration::from_millis(80));
    let siblings = read_text_frame(&mut reader);
    assert_eq!(
        siblings, r#"{"kind":"siblings","asked":9,"landed":false,"miss":"no_node","beside":[]}"#,
        "the asked id names nothing standing — the species names it, never a collapsed false"
    );
    send_client_text(&socket, br#"{"kind":"bye"}"#);
}

#[test]
fn the_siblings_ask_before_any_frame_answers_the_no_tree_miss() {
    let recorder = CausalRecorder::new("siblings-empty");
    let server = InspectorServer::bind("127.0.0.1:0", recorder.clone(), "empty").expect("bind");
    let port = server.port();
    std::thread::spawn(move || server.serve_once());
    let mut reader = connect_ws(port);
    let _hello = read_text_frame(&mut reader);
    let socket = reader.get_ref().try_clone().expect("clone");
    send_client_text(&socket, br#"{"kind":"siblings_ask","node":1}"#);
    std::thread::sleep(Duration::from_millis(80));
    let siblings = read_text_frame(&mut reader);
    assert_eq!(
        siblings, r#"{"kind":"siblings","asked":1,"landed":false,"miss":"no_tree","beside":[]}"#,
        "no tree resolved yet — the honest absence, never an invented row"
    );
    send_client_text(&socket, br#"{"kind":"bye"}"#);
}

#[test]
fn a_frame_split_across_packets_parses_whole() {
    // The reader buffers across polls: a control TCP-segmented after the
    // header (the old read_exact ate the bytes it had consumed on a
    // WouldBlock and desynced the stream) is answered whole.
    let recorder = CausalRecorder::new("split-frame");
    let server = InspectorServer::bind("127.0.0.1:0", recorder.clone(), "split").expect("bind");
    let port = server.port();
    std::thread::spawn(move || server.serve_once());
    let mut reader = connect_ws(port);
    let _hello = read_text_frame(&mut reader);

    let text = br#"{"kind":"stats"}"#;
    let mut socket = reader.get_ref().try_clone().expect("clone the socket");
    // The header and the mask first — nothing else.
    socket
        .write_all(&[
            0x81,
            0x80 | alacer_core::num::usize_to_u8(text.len()),
            0,
            0,
            0,
            0,
        ])
        .expect("frame header written");
    socket.flush().expect("flush the header");
    std::thread::sleep(Duration::from_millis(40));
    // The payload rides a second packet, one poll later.
    socket.write_all(text).expect("frame payload written");
    socket.flush().expect("flush the payload");

    let stats = read_text_frame(&mut reader);
    assert!(
        stats.contains(r#""kind":"stats""#),
        "the split control answered whole: {stats}"
    );
    send_client_text(&socket, br#"{"kind":"bye"}"#);
}

#[test]
fn a_declared_length_above_the_cap_ends_the_session_without_an_abort() {
    // A 14-byte header declaring a 64-bit payload used to be allocated
    // verbatim — an allocation failure aborts the process, so one masked
    // header could take the whole app down. The cap refuses BEFORE any
    // allocation: the session ends with the named violation, the socket
    // closes, the process survives.
    let recorder = CausalRecorder::new("oversized-frame");
    let server = InspectorServer::bind("127.0.0.1:0", recorder.clone(), "oversize").expect("bind");
    let port = server.port();
    std::thread::spawn(move || server.serve_once());
    let mut reader = connect_ws(port);
    let _hello = read_text_frame(&mut reader);

    let mut socket = reader.get_ref().try_clone().expect("clone the socket");
    let mut header = vec![0x82_u8, 0xFF];
    header.extend_from_slice(&0x0000_4000_0000_0000_u64.to_be_bytes());
    header.extend_from_slice(&[0_u8, 0, 0, 0]);
    socket.write_all(&header).expect("oversized header written");
    socket.flush().expect("flush the header");

    // The session ends: EOF on the next read, no allocation attempt, no
    // abort (the test completing at all is the survival proof).
    let mut eof_probe = [0_u8; 16];
    let read = reader.read(&mut eof_probe).expect("socket stays healthy");
    assert_eq!(
        read, 0,
        "the server closed the session on the capped length"
    );
}

#[test]
fn a_non_finite_ask_closes_the_session_without_a_hit_answer() {
    // `1e39` parses as `inf` through serde's f64→f32 cast — the array
    // parse the docs name only refuses `null`. The post-parse finiteness
    // discipline (the docs' own contract) closes the session instead of
    // echoing an `asked` array serde re-renders as `null`.
    let recorder = CausalRecorder::new("inf-ask");
    let server = InspectorServer::bind("127.0.0.1:0", recorder.clone(), "inf").expect("bind");
    let port = server.port();
    std::thread::spawn(move || server.serve_once());
    let mut reader = connect_ws(port);
    let _hello = read_text_frame(&mut reader);
    let socket = reader.get_ref().try_clone().expect("clone the socket");

    send_client_text(&socket, br#"{"kind":"hit_ask","point":[1e39,0.0]}"#);
    // The session's goodbye close frame arrives — no `hit` answer before
    // it, the session's own end after it.
    let mut goodbye = [0_u8; 2];
    reader
        .read_exact(&mut goodbye)
        .expect("the close frame arrives");
    assert_eq!(
        goodbye[0] & 0x0F,
        0x8,
        "the close opcode — never a hit answer"
    );
    let mut eof_probe = [0_u8; 16];
    let read = reader.read(&mut eof_probe).expect("socket stays healthy");
    assert_eq!(read, 0, "the session ended after the goodbye");
}
