#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]
//! M200 exit criteria (§5, ADR-0255): inspector security.
//!
//! The handshake is the only door onto the causal stream, and this suite
//! pins the two locks on it:
//!
//! 1. **The origin allowlist.** A browser origin is refused by default
//!    (the cross-site WebSocket shape any visited page could send to the
//!    loopback port); an explicitly allowlisted origin is accepted; a
//!    native client (no `Origin`, or a non-`http(s)` one) is allowed; the
//!    wildcard is an explicit opt-in, never a default.
//! 2. **The optional token.** With a token configured, a missing or wrong
//!    `/ws?token=…` closes the upgraded session with the named reason
//!    (code 1008), a correct one connects, and the token never appears in
//!    a wire event or in the options' `Debug`.
//!
//! The socket tests follow `crates/alacer-inspect/tests/protocol.rs`: a
//! real server on an OS-picked port and a raw TCP client doing the RFC
//! 6455 handshake. The pure allowlist decision is also tested in-process.

use alacer_inspect::server::{
    INVALID_TOKEN_REASON, MISSING_TOKEN_REASON, ORIGIN_REFUSED_REASON, POLICY_VIOLATION_CLOSE,
};
use alacer_inspect::{CausalRecorder, InspectorOptions, InspectorServer, OriginAllowlist};
use std::io::{BufRead as _, BufReader, Read as _, Write as _};
use std::net::TcpStream;

use alacer_core::inspect::InspectObserver as _;

const KEY: &str = "dGhlIHNhbXBsZSBub25jZQ==";

/// A fresh server on an OS-picked port, serving exactly one connection.
fn bound_server(app: &str) -> u16 {
    let recorder = CausalRecorder::new(app);
    let server = InspectorServer::bind("127.0.0.1:0", recorder, app).expect("bind 127.0.0.1:0");
    let port = server.port();
    std::thread::spawn(move || server.serve_once());
    port
}

/// A fresh server with `allowlist` and an optional token, serving one
/// connection.
fn secured_server(app: &str, allowlist: OriginAllowlist, token: Option<&str>) -> u16 {
    let recorder = CausalRecorder::new(app);
    let mut server = InspectorServer::bind("127.0.0.1:0", recorder, app)
        .expect("bind 127.0.0.1:0")
        .origin_allowlist(allowlist);
    if let Some(token) = token {
        server = server.token(token);
    }
    let port = server.port();
    std::thread::spawn(move || server.serve_once());
    port
}

/// Connects to `/ws` with the given headers and returns the buffered
/// socket (the handshake request already written).
fn connect_ws(port: u16, origin: Option<&str>, token: Option<&str>) -> BufReader<TcpStream> {
    let mut socket = TcpStream::connect(("127.0.0.1", port)).expect("connect");
    let query = token.map_or(String::new(), |token| format!("?token={token}"));
    let origin = origin.map_or(String::new(), |origin| format!("Origin: {origin}\r\n"));
    let request = format!(
        "GET /ws{query} HTTP/1.1\r\nHost: localhost\r\n{origin}\
         Sec-WebSocket-Key: {KEY}\r\n\r\n"
    );
    socket
        .write_all(request.as_bytes())
        .expect("handshake request");
    BufReader::new(socket.try_clone().expect("clone"))
}

/// Reads the status line and the remaining response head through the blank
/// line; returns the status line.
fn read_status(reader: &mut BufReader<TcpStream>) -> String {
    let mut status = String::new();
    reader.read_line(&mut status).expect("status line");
    loop {
        let mut header = String::new();
        reader.read_line(&mut header).expect("header line");
        if header.trim_end().is_empty() {
            break;
        }
    }
    status.trim_end().to_string()
}

/// Reads one server frame: its opcode and payload.
fn read_frame(reader: &mut BufReader<TcpStream>) -> (u8, Vec<u8>) {
    let mut header = [0_u8; 2];
    reader.read_exact(&mut header).expect("frame header");
    let opcode = header[0] & 0x0F;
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
    (opcode, payload)
}

/// Reads one text frame's payload as a string.
fn read_text(reader: &mut BufReader<TcpStream>) -> String {
    let (opcode, payload) = read_frame(reader);
    assert_eq!(opcode, 0x1, "text frame opcode");
    String::from_utf8(payload).expect("utf-8 payload")
}

/// The close frame's code and reason.
fn read_close(reader: &mut BufReader<TcpStream>) -> (u16, String) {
    let (opcode, payload) = read_frame(reader);
    assert_eq!(opcode, 0x8, "close frame opcode");
    assert!(payload.len() >= 2, "a close frame carries its code");
    let code = u16::from_be_bytes([payload[0], payload[1]]);
    let reason = String::from_utf8(payload[2..].to_vec()).expect("utf-8 close reason");
    (code, reason)
}

/// Sends one masked client text frame (the RFC's client-side masking
/// rule) carrying `text`.
fn send_client_text(socket: &TcpStream, text: &[u8]) {
    let mut frame = vec![0x81_u8, 0x80 | alacer_core::num::usize_to_u8(text.len())];
    frame.extend_from_slice(&[0_u8, 0, 0, 0]);
    frame.extend_from_slice(text);
    let mut socket = socket;
    socket.write_all(&frame).expect("client frame");
}

// ---------------------------------------------------------------------------
// The origin allowlist, in-process: the decision behind the handshake.
// ---------------------------------------------------------------------------

#[test]
fn a_browser_origin_is_refused_by_default() {
    let allowlist = OriginAllowlist::new();
    for browser in ["http://evil.example", "https://evil.example"] {
        assert!(
            !allowlist.permits(Some(browser)),
            "the default refuses every browser origin: {browser}"
        );
    }
    // The non-browser shapes are the native clients, allowed by default.
    assert!(allowlist.permits(None), "no Origin is a native client");
    assert!(
        allowlist.permits(Some("null")),
        "a sandboxed/native null origin"
    );
    assert!(
        allowlist.permits(Some("tauri://localhost")),
        "an app scheme is not the browser shape"
    );
    assert!(
        allowlist.permits(Some("file://")),
        "a file origin is not the browser shape"
    );
}

#[test]
fn an_allowlisted_origin_is_accepted() {
    let allowlist = OriginAllowlist::new().allow("http://127.0.0.1:9217");
    assert!(
        allowlist.permits(Some("http://127.0.0.1:9217")),
        "the explicit origin passes"
    );
    assert!(
        allowlist.permits(Some("HTTP://127.0.0.1:9217")),
        "the origin match is case-insensitive"
    );
    assert!(
        !allowlist.permits(Some("http://127.0.0.1:9218")),
        "a different origin still refuses"
    );
}

#[test]
fn the_wildcard_is_an_explicit_opt_in() {
    assert!(
        !OriginAllowlist::new().permits(Some("http://evil.example")),
        "no wildcard by default"
    );
    let opted_in = OriginAllowlist::new().allow_any();
    assert!(
        opted_in.permits(Some("http://evil.example")),
        "the explicit wildcard admits a browser origin"
    );
    assert!(opted_in.allows_any(), "the opt-in is visible");
}

// ---------------------------------------------------------------------------
// The handshake over a real socket.
// ---------------------------------------------------------------------------

#[test]
fn the_handshake_refuses_a_browser_origin_by_default() {
    let port = bound_server("m200-origin-refused");
    let mut reader = connect_ws(port, Some("http://evil.example"), None);
    let status = read_status(&mut reader);
    assert_eq!(
        status, "HTTP/1.1 403 Forbidden",
        "the browser origin never upgrades"
    );
    let mut body = String::new();
    reader.read_to_string(&mut body).expect("the refusal body");
    assert!(
        body.contains(ORIGIN_REFUSED_REASON),
        "the refusal names its reason: {body}"
    );
}

#[test]
fn the_handshake_accepts_an_allowlisted_origin() {
    let allowlist = OriginAllowlist::new().allow("http://panel.example");
    let port = secured_server("m200-origin-allowed", allowlist, None);
    let mut reader = connect_ws(port, Some("http://panel.example"), None);
    assert_eq!(
        read_status(&mut reader),
        "HTTP/1.1 101 Switching Protocols",
        "the allowlisted origin upgrades"
    );
    let hello = read_text(&mut reader);
    assert!(
        hello.contains(r#""kind":"hello""#),
        "the allowed session greets: {hello}"
    );
}

#[test]
fn a_client_without_an_origin_connects() {
    // The embedded/native client shape: no Origin header at all.
    let port = bound_server("m200-no-origin");
    let mut reader = connect_ws(port, None, None);
    assert_eq!(
        read_status(&mut reader),
        "HTTP/1.1 101 Switching Protocols",
        "a non-browser client upgrades"
    );
    let hello = read_text(&mut reader);
    assert!(hello.contains(r#""kind":"hello""#), "{hello}");
}

#[test]
fn a_missing_token_closes_with_the_named_reason() {
    let port = secured_server("m200-missing-token", OriginAllowlist::new(), Some("s3cret"));
    let mut reader = connect_ws(port, None, None);
    assert_eq!(
        read_status(&mut reader),
        "HTTP/1.1 101 Switching Protocols",
        "the upgrade happens before the token refusal"
    );
    let (code, reason) = read_close(&mut reader);
    assert_eq!(code, POLICY_VIOLATION_CLOSE, "the policy-violation code");
    assert_eq!(reason, MISSING_TOKEN_REASON, "the named reason");
}

#[test]
fn a_wrong_token_closes_with_the_named_reason() {
    let port = secured_server("m200-wrong-token", OriginAllowlist::new(), Some("s3cret"));
    let mut reader = connect_ws(port, None, Some("guess"));
    assert_eq!(
        read_status(&mut reader),
        "HTTP/1.1 101 Switching Protocols",
        "the upgrade happens before the token refusal"
    );
    let (code, reason) = read_close(&mut reader);
    assert_eq!(code, POLICY_VIOLATION_CLOSE, "the policy-violation code");
    assert_eq!(reason, INVALID_TOKEN_REASON, "the named reason");
}

#[test]
fn a_correct_token_connects_and_never_appears_on_the_wire() {
    let token = "s3cret";
    let recorder = CausalRecorder::new("m200-token-ok");
    let server = InspectorServer::bind("127.0.0.1:0", recorder.clone(), "m200-token-ok")
        .expect("bind")
        .token(token);
    let port = server.port();
    std::thread::spawn(move || server.serve_once());

    let mut reader = connect_ws(port, None, Some(token));
    assert_eq!(
        read_status(&mut reader),
        "HTTP/1.1 101 Switching Protocols",
        "the correct token upgrades"
    );
    let hello = read_text(&mut reader);
    assert!(
        hello.contains(r#""kind":"hello""#),
        "the authenticated session greets: {hello}"
    );
    assert!(
        !hello.contains(token),
        "the token never rides the greeting: {hello}"
    );

    // A recorded fact streams, and the token is not in it either.
    recorder
        .clone_handle()
        .observe(alacer_core::inspect::InspectEvent::Input(
            alacer_core::inspect::InputRecord {
                kind: alacer_core::inspect::InputKind::Key,
                target: None,
            },
        ));
    let event = read_text(&mut reader);
    assert!(
        event.contains(r#""kind":"input""#),
        "the authenticated stream carries facts: {event}"
    );
    assert!(
        !event.contains(token),
        "the token never rides a wire event: {event}"
    );

    send_client_text(reader.get_ref(), br#"{"kind":"bye"}"#);
}

#[test]
fn the_options_debug_redacts_the_token() {
    let options = InspectorOptions::new().token("s3cret");
    let printed = format!("{options:?}");
    assert!(
        !printed.contains("s3cret"),
        "the token never prints through Debug: {printed}"
    );
    assert!(
        printed.contains("redacted"),
        "the redaction is named: {printed}"
    );
}

#[test]
fn the_servers_own_page_origin_is_allowed() {
    // The embedded client is a browser page served by this server: its own
    // origin is the one browser origin that is not a cross-site request,
    // so the deny-by-default rule must not lock the product out of itself
    // (M200, ADR-0255).
    let port = bound_server("m200-own");
    let origin = format!("http://127.0.0.1:{port}");
    let mut reader = connect_ws(port, Some(&origin), None);
    let status = read_status(&mut reader);
    assert!(status.contains("101"), "the own origin upgrades: {status}");
}

#[test]
fn a_cross_site_browser_origin_is_refused_at_the_socket() {
    let port = bound_server("m200-cross");
    let mut reader = connect_ws(port, Some("http://evil.example"), None);
    let status = read_status(&mut reader);
    assert!(
        status.contains("403"),
        "a cross-site origin is refused: {status}"
    );
}
