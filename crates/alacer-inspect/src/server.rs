//! The inspector's WebSocket server: RFC 6455 over `std::net`, no async
//! runtime, no heavy deps — a devtools server must never weigh on the app it
//! observes.
//!
//! Two resources:
//!
//! - `GET /` — the embedded single-file HTML client (this file's sibling,
//!   `inspector.html`), served with `Connection: close`.
//! - `GET /ws` — the WebSocket: a `hello` greeting, then the event stream
//!   (`docs/inspector-protocol.md` is normative).
//!
//! The stream is push, not poll: the recorder's handle serializes each
//! observation into the broadcast queue as it happens, and the session
//! thread drains it over the socket.

use crate::recorder::{BROADCAST_RING_CAP, CausalRecorder};
use crate::wire::{self, ClientMessage, Hello, PROTOCOL_VERSION, TierFilter, WireEvent};
use base64::Engine as _;
use sha1::{Digest, Sha1};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};

/// The RFC 6455 magic GUID (fixed by the spec).
const WS_GUID: &str = "258EAFA5-E914-47DA-95CA-C5AB0DC85B11";

/// The query parameter a client presents its inspector token in: the
/// WebSocket URL's `/ws?token=…` (M200). The environment variable
/// `ALACER_INSPECT_TOKEN` (or [`InspectorServer::token`]) sets the expected
/// value; the token never rides a wire event and is never logged.
pub const TOKEN_QUERY_PARAM: &str = "token";

/// The WebSocket close code a refused session carries (RFC 6455 §7.4.1:
/// `1008`, a policy violation).
pub const POLICY_VIOLATION_CLOSE: u16 = 1008;

/// The named close reason a session without a token carries when one is
/// required.
pub const MISSING_TOKEN_REASON: &str = "missing token";

/// The named close reason a session with a wrong token carries.
pub const INVALID_TOKEN_REASON: &str = "invalid token";

/// The named reason the handshake's origin refusal carries (the HTTP
/// response's body).
pub const ORIGIN_REFUSED_REASON: &str = "origin not allowed";

/// The WS handshake's origin allowlist (M200).
///
/// Browsers attach an `Origin` header to every WebSocket handshake, and any
/// page a user visits can therefore reach a loopback inspector; a
/// non-browser client sends no `Origin` (or a native one), and is the
/// shape the embedded/native clients ride. The rule:
///
/// - no `Origin`, or an origin that is not an `http(s)://` browser origin:
///   allowed;
/// - an `http(s)://` origin: allowed only when it is explicitly listed
///   here ([`OriginAllowlist::allow`]), or when the wildcard is an explicit
///   opt-in ([`OriginAllowlist::allow_any`]).
///
/// The default (empty, no wildcard) refuses every browser origin.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct OriginAllowlist {
    origins: Vec<String>,
    any: bool,
}

impl OriginAllowlist {
    /// The default policy: no browser origin is allowed.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Allows one browser origin (an exact, case-insensitive match against
    /// the request's `Origin` header).
    #[must_use]
    pub fn allow(mut self, origin: impl Into<String>) -> Self {
        let origin = origin.into();
        let origin = origin.trim();
        if !origin.is_empty()
            && !self
                .origins
                .iter()
                .any(|known| known.eq_ignore_ascii_case(origin))
        {
            self.origins.push(origin.to_string());
        }
        self
    }

    /// Allows every browser origin: the explicit wildcard opt-in, never a
    /// default (a wildcard origin check is no origin check).
    #[must_use]
    pub fn allow_any(mut self) -> Self {
        self.any = true;
        self
    }

    /// The explicitly allowed origins, in the order they were added.
    #[must_use]
    pub fn origins(&self) -> &[String] {
        &self.origins
    }

    /// Whether the wildcard was opted into.
    #[must_use]
    pub fn allows_any(&self) -> bool {
        self.any
    }

    /// Whether a handshake carrying `origin` may connect.
    #[must_use]
    pub fn permits(&self, origin: Option<&str>) -> bool {
        let Some(origin) = origin else {
            // No Origin: a native client, never a browser page.
            return true;
        };
        let origin = origin.trim();
        if !is_browser_origin(origin) {
            // A native origin (`null`, `file://`, an app scheme): not the
            // cross-site browser shape the allowlist guards.
            return true;
        }
        self.any
            || self
                .origins
                .iter()
                .any(|allowed| allowed.eq_ignore_ascii_case(origin))
    }
}

/// Whether `origin` is the browser shape (`http://` or `https://`), the
/// origins the allowlist guards.
fn is_browser_origin(origin: &str) -> bool {
    let origin = origin.trim();
    ["http://", "https://"].iter().any(|scheme| {
        origin
            .get(..scheme.len())
            .is_some_and(|prefix| prefix.eq_ignore_ascii_case(scheme))
    })
}

/// The inspector server: bound listener + the recorder it streams from.
pub struct InspectorServer {
    listener: TcpListener,
    recorder: CausalRecorder,
    app: String,
    /// The live-stream gate the server remembers (M145, ADR-0149): the
    /// filter the last session's `subscribe` ask left behind, every new
    /// session starting under it — the gate a panel set persisting
    /// across reconnects (the greeting names it; the pre-M145 sessions
    /// each started on the whole stream). The memory is the server
    /// instance's, one panel's worth: a fresh server greets the whole
    /// stream, the shape every pre-M142 session rode.
    gate: std::sync::Arc<std::sync::Mutex<TierFilter>>,
    /// The browser origins the handshake may answer (M200); empty by
    /// default, which refuses every browser origin.
    origins: OriginAllowlist,
    /// The token a client must present when one is set (M200): the
    /// options' value or `ALACER_INSPECT_TOKEN`. Never logged, never on the
    /// wire.
    token: Option<String>,
}

impl InspectorServer {
    /// Binds `addr` (`"127.0.0.1:0"` picks a free port — the demo default).
    ///
    /// # Errors
    ///
    /// Propagates [`std::io::Error`] from the bind.
    pub fn bind(
        addr: &str,
        recorder: CausalRecorder,
        app: impl Into<String>,
    ) -> std::io::Result<Self> {
        let listener = TcpListener::bind(addr)?;
        // The environment's token is the default; the options field
        // overrides it through [`InspectorServer::token`]. An empty value
        // is no token (the shell's `ALACER_INSPECT_TOKEN=` never locks a
        // developer out).
        let token = std::env::var("ALACER_INSPECT_TOKEN")
            .ok()
            .filter(|token| !token.is_empty());
        Ok(Self {
            listener,
            recorder,
            app: app.into(),
            gate: std::sync::Arc::new(std::sync::Mutex::new(TierFilter::all())),
            origins: OriginAllowlist::default(),
            token,
        })
    }

    /// Sets the handshake's origin allowlist (M200). The default refuses
    /// every browser origin; see [`OriginAllowlist`].
    #[must_use]
    pub fn origin_allowlist(mut self, allowlist: OriginAllowlist) -> Self {
        self.origins = allowlist;
        self
    }

    /// Sets the token a client must present as `/ws?token=…` (M200),
    /// overriding `ALACER_INSPECT_TOKEN`. The token is never logged and
    /// never rides a wire event.
    #[must_use]
    pub fn token(mut self, token: impl Into<String>) -> Self {
        self.token = Some(token.into());
        self
    }

    /// The bound port (for tests and demos that print the URL).
    #[must_use]
    pub fn port(&self) -> u16 {
        self.listener.local_addr().map_or(0, |addr| addr.port())
    }

    /// The client URL (`http://127.0.0.1:{port}/`).
    #[must_use]
    pub fn url(&self) -> String {
        format!("http://127.0.0.1:{}/", self.port())
    }

    /// Accepts and serves connections forever.
    ///
    /// Transient accept errors — the aborts, interrupts, would-blocks and
    /// timeouts a busy listener survives — are named facts on the log and
    /// the loop keeps serving; anything unrecoverable (a closed descriptor)
    /// still panics, the documented contract.
    ///
    /// # Panics
    ///
    /// Panics when the accept loop fails unrecoverably (a bound listener
    /// losing its descriptor is unrecoverable for a devtools server).
    #[expect(
        clippy::panic,
        reason = "a bound listener losing its descriptor is unrecoverable for a devtools server; the transient kinds are filtered above and logged, and this arm is the documented fail-fast (ADR-0172)"
    )]
    pub fn serve_forever(self) {
        loop {
            let (stream, _peer) = match self.listener.accept() {
                Ok(accepted) => accepted,
                // A transient failure is not the listener's death: the OS
                // refused one handshake (the client aborted, the fd pool ran
                // dry, the call was interrupted) and the accept loop that
                // died for it took every later session with it. The species
                // is named on the log (ADR-0029's observability rule at the
                // inspector seam) and the loop keeps serving; the
                // unrecoverable kinds keep the documented panic.
                Err(error)
                    if matches!(
                        error.kind(),
                        std::io::ErrorKind::ConnectionAborted
                            | std::io::ErrorKind::Interrupted
                            | std::io::ErrorKind::WouldBlock
                            | std::io::ErrorKind::TimedOut
                    ) =>
                {
                    tracing::warn!(
                        target: "alacer::inspect",
                        error = %error,
                        "inspector accept refused one handshake; the loop keeps serving"
                    );
                    continue;
                }
                Err(error) => panic!("inspector accept failed: {error}"),
            };
            let recorder = self.recorder.clone();
            let app = self.app.clone();
            let gate = std::sync::Arc::clone(&self.gate);
            let origins = self.origins.clone();
            let token = self.token.clone();
            let own_origin = format!("http://127.0.0.1:{}", self.port());
            std::thread::spawn(move || {
                if let Err(error) = serve_connection(
                    stream,
                    &recorder,
                    &app,
                    &gate,
                    &origins,
                    token.as_deref(),
                    &own_origin,
                ) {
                    // A session that dies reports why it died: the accept
                    // loop's old `let _ = …` swallowed every handshake and
                    // socket error silently, and the operator debugging a
                    // dead client panel had nothing to read (ADR-0029's
                    // observability rule at the inspector seam). The loop
                    // itself keeps serving — a client's failure is not the
                    // server's.
                    tracing::warn!(
                        target: "alacer::inspect",
                        error = %error,
                        "inspector session ended with an error"
                    );
                }
            });
        }
    }

    /// Accepts and serves exactly one connection — the test seam.
    ///
    /// # Errors
    ///
    /// Propagates [`std::io::Error`] from the accept or the connection.
    pub fn serve_once(&self) -> std::io::Result<()> {
        let (stream, _peer) = self.listener.accept()?;
        serve_connection(
            stream,
            &self.recorder,
            &self.app,
            &self.gate,
            &self.origins,
            self.token.as_deref(),
            &self.own_origin(),
        )
    }

    /// The origin of the page this server serves (`http://127.0.0.1:{port}`):
    /// the embedded client is a browser page, and its own origin is the one
    /// browser origin that is not a cross-site request (M200).
    #[must_use]
    pub fn own_origin(&self) -> String {
        format!("http://127.0.0.1:{}", self.port())
    }
}

/// Serves one HTTP-or-WS connection to completion.
fn serve_connection(
    stream: TcpStream,
    recorder: &CausalRecorder,
    app: &str,
    gate: &std::sync::Arc<std::sync::Mutex<TierFilter>>,
    origins: &OriginAllowlist,
    token: Option<&str>,
    own_origin: &str,
) -> std::io::Result<()> {
    let mut reader = BufReader::new(stream.try_clone()?);
    let request = read_request_head(&mut reader)?;
    let websocket = request.upgrade_key.as_deref();

    if let Some(key) = websocket {
        let is_own_origin = request
            .origin
            .as_deref()
            .is_some_and(|origin| origin.trim().eq_ignore_ascii_case(own_origin));
        if !is_own_origin && !origins.permits(request.origin.as_deref()) {
            // The browser origin is the cross-site shape the allowlist
            // guards: the handshake is refused before the upgrade, and the
            // refusal names its reason (never a silent close).
            tracing::warn!(
                target: "alacer::inspect",
                origin = request.origin.as_deref().unwrap_or(""),
                "inspector handshake refused a browser origin"
            );
            return refuse_handshake(&stream, ORIGIN_REFUSED_REASON);
        }
        let mut stream = stream;
        accept_websocket(&mut stream, key)?;
        if let Some(expected) = token {
            // The token is checked after the upgrade so the refusal is the
            // protocol's own named close (the client reads the reason),
            // never a bare HTTP error. The expected value never reaches the
            // socket, a log line, or an event.
            match request.token.as_deref() {
                None => return close_with_reason(&mut stream, MISSING_TOKEN_REASON),
                Some(presented) if !token_matches(expected, presented) => {
                    return close_with_reason(&mut stream, INVALID_TOKEN_REASON);
                }
                Some(_) => {}
            }
        }
        run_session(&mut stream, &mut reader, recorder, app, gate)
    } else {
        serve_html(&stream, &request.path)
    }
}

/// Writes the handshake's HTTP refusal (no upgrade) naming `reason`.
fn refuse_handshake(mut stream: &TcpStream, reason: &str) -> std::io::Result<()> {
    let body = format!("inspector handshake refused: {reason}\n");
    let response = format!(
        "HTTP/1.1 403 Forbidden\r\nContent-Type: text/plain; charset=utf-8\r\n\
         Content-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    stream.write_all(response.as_bytes())?;
    stream.flush()
}

/// Sends the policy-violation close frame naming `reason`.
fn close_with_reason(stream: &mut TcpStream, reason: &str) -> std::io::Result<()> {
    let mut payload = POLICY_VIOLATION_CLOSE.to_be_bytes().to_vec();
    payload.extend_from_slice(reason.as_bytes());
    send_frame(stream, 0x8, &payload)
}

/// Whether a presented token matches the expected one, comparing the whole
/// length's worth of bytes so a mismatch's position does not short-circuit
/// the loop (the token is a local secret; the compare still avoids the
/// obvious timing leak).
fn token_matches(expected: &str, presented: &str) -> bool {
    let expected = expected.as_bytes();
    let presented = presented.as_bytes();
    let mut difference = expected.len() ^ presented.len();
    for index in 0..expected.len().max(presented.len()) {
        let left = expected.get(index).copied().unwrap_or(0);
        let right = presented.get(index).copied().unwrap_or(0);
        difference |= usize::from(left ^ right);
    }
    difference == 0
}

/// One parsed HTTP request head.
struct RequestHead {
    /// The request target's path, with the query stripped (the token never
    /// rides a field that could reach a log line).
    path: String,
    upgrade_key: Option<String>,
    /// The `Origin` header, verbatim (the browser-shape check's input).
    origin: Option<String>,
    /// The token from the query (`/ws?token=…`), percent-decoded.
    token: Option<String>,
}

/// Reads the request head (through the blank line), case-insensitive header
/// names. Body bytes (none for our two routes) are left in the reader. Each
/// line is capped at [`MAX_REQUEST_HEAD_LINE`] bytes — a head without a
/// newline inside the cap is a protocol violation, refused before it can
/// grow the session's memory without bound (`read_line` grows until `\n`).
fn read_request_head(reader: &mut BufReader<TcpStream>) -> std::io::Result<RequestHead> {
    let line = read_capped_line(reader)?;
    let target = line.split_whitespace().nth(1).unwrap_or("/");
    let (path, query) = target.split_once('?').unwrap_or((target, ""));
    let token = query
        .split('&')
        .filter_map(|pair| pair.split_once('='))
        .find(|(name, _)| name.eq_ignore_ascii_case(TOKEN_QUERY_PARAM))
        .map(|(_, value)| percent_decode(value));
    let mut upgrade_key = None;
    let mut origin = None;
    loop {
        let header = read_capped_line(reader)?;
        let trimmed = header.trim_end();
        if trimmed.is_empty() {
            break;
        }
        if let Some((name, value)) = trimmed.split_once(':') {
            if name.eq_ignore_ascii_case("sec-websocket-key") {
                upgrade_key = Some(value.trim().to_string());
            } else if name.eq_ignore_ascii_case("origin") {
                origin = Some(value.trim().to_string());
            }
        }
    }
    Ok(RequestHead {
        path: path.to_string(),
        upgrade_key,
        origin,
        token,
    })
}

/// Decodes a query value's percent escapes (`%XX`) and `+` spaces.
fn percent_decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        match bytes[index] {
            b'%' if index + 2 < bytes.len() => {
                let high = hex_value(bytes[index + 1]);
                let low = hex_value(bytes[index + 2]);
                if let (Some(high), Some(low)) = (high, low) {
                    decoded.push((high << 4) | low);
                    index += 3;
                    continue;
                }
                decoded.push(b'%');
                index += 1;
            }
            b'+' => {
                decoded.push(b' ');
                index += 1;
            }
            byte => {
                decoded.push(byte);
                index += 1;
            }
        }
    }
    String::from_utf8_lossy(&decoded).into_owned()
}

/// The hex digit's value, or `None` when `byte` is not one.
fn hex_value(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

/// Reads one `\n`-terminated line, refusing a line that outruns
/// [`MAX_REQUEST_HEAD_LINE`] bytes without terminating.
fn read_capped_line(reader: &mut BufReader<TcpStream>) -> std::io::Result<String> {
    let mut line = String::new();
    let taken = reader
        .take(MAX_REQUEST_HEAD_LINE as u64)
        .read_line(&mut line)?;
    if taken == MAX_REQUEST_HEAD_LINE && !line.ends_with('\n') {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            format!(
                "the request head's line outruns the {MAX_REQUEST_HEAD_LINE}-byte cap without a newline: a head this large is a protocol violation"
            ),
        ));
    }
    Ok(line)
}

/// Escapes a string for safe inclusion in the served HTML — the request
/// path reaches this response, so it never rides raw.
fn html_escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

/// Serves the embedded HTML client (any non-WS path).
fn serve_html(mut stream: &TcpStream, path: &str) -> std::io::Result<()> {
    let body = if path == "/" || path.starts_with("/index") {
        inspector_html()
    } else {
        format!(
            "<!doctype html><meta charset='utf-8'><title>Alacer inspector</title>\
             <p>Unknown path {}. The client lives at <a href='/'>/</a>, \
             the protocol at <code>/ws</code>.</p>",
            html_escape(path)
        )
    };
    let response = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\n\
         Content-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    stream.write_all(response.as_bytes())?;
    stream.flush()
}

/// The RFC 6455 server-side handshake.
fn accept_websocket(stream: &mut TcpStream, key: &str) -> std::io::Result<()> {
    let mut hasher = Sha1::new();
    hasher.update(key.as_bytes());
    hasher.update(WS_GUID.as_bytes());
    let accept = base64::engine::general_purpose::STANDARD.encode(hasher.finalize());
    let response = format!(
        "HTTP/1.1 101 Switching Protocols\r\n\
         Upgrade: websocket\r\n\
         Connection: Upgrade\r\n\
         Sec-WebSocket-Accept: {accept}\r\n\r\n"
    );
    stream.write_all(response.as_bytes())?;
    stream.flush()
}

/// One session: hello, then broadcast drain + client controls, until close.
///
/// The payloads the session serializes are infallible types (strings,
/// floats, and integers all the way down), but the serialization is
/// still a `Result` — and a session runs inside
/// [`std::io::Result`]-land, so a serialize failure reports through the
/// session's own error channel (the M23 discipline: the loop reports
/// what it cannot carry, it never panics under a live client) instead
/// of panicking past it.
fn run_session(
    stream: &mut TcpStream,
    reader: &mut BufReader<TcpStream>,
    recorder: &CausalRecorder,
    app: &str,
    gate: &std::sync::Arc<std::sync::Mutex<TierFilter>>,
) -> std::io::Result<()> {
    let serialize_error = |what: &str, error: serde_json::Error| -> std::io::Error {
        std::io::Error::other(format!("the {what} payload refused to serialize: {error}"))
    };
    // The session's starting gate (M145, ADR-0149): what the server
    // remembers — the gate a previous session left, or the whole stream
    // when none did. A poisoned lock recovers its data rather than
    // wedging every later session: the filter is a plain tier set whose
    // invariants survive a panic (the recovery the trails' rings made
    // room for), so the honest behavior is the memory it holds.
    let mut filter = gate
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .clone();
    let hello = Hello {
        kind: "hello",
        version: PROTOCOL_VERSION,
        app: app.to_string(),
        // The fact count the reconnecting client's cursor asks with
        // (M140): the number this greeting names is the `after` the
        // panel's later replay ask carries, and the burst answers only
        // the facts recorded since.
        facts: recorder.facts(),
        // The gate the session starts under (M145): what the server
        // remembers, named beside the cursor source — a reconnecting
        // panel reads its own ask back instead of re-asking blind (the
        // `facts` field's precedent, at the gate tier).
        gate: filter.ask(),
    };
    let hello_json =
        serde_json::to_string(&hello).map_err(|error| serialize_error("hello", error))?;
    send_text(stream, &hello_json)?;

    // The session's live-stream gate (M142): the remembered gate this
    // session starts under (M145) — the whole stream until a
    // `subscribe` ask narrows it, the shape every pre-M142 session rode
    // and the shape the bare ask restores. The gate is this session's
    // fan-out only: the recorder's capture, the rings, and the asks'
    // answers (replay, stats) ride whole regardless.

    // The session's incremental frame reader: its buffer owns the bytes
    // the socket delivered before a frame completed, across polls.
    let mut client_frames = ClientFrameReader::new();

    loop {
        // Push everything recorded since the last drain (oldest first),
        // the session's gate applied: a fact whose tier the panel
        // muted crosses nothing — the panel's own silence, never a
        // loss the recorder caused (the eviction counters name those;
        // the gate drops nothing the rings hold).
        let events = recorder
            .take_broadcast()
            .into_iter()
            .filter(|event| filter.admits(event))
            .collect::<Vec<_>>();
        let mut had_work = !events.is_empty();
        send_events(stream, events, &serialize_error)?;
        // Non-blocking read of whatever the client sent (controls, pings).
        match client_frames.poll(reader)? {
            None | Some(ClientFrame::Ignored) => {}
            Some(ClientFrame::Text(text)) => {
                match serde_json::from_str::<ClientMessage>(&text) {
                    // One control, answered beside the loop (the
                    // dispatch arm lifted into its own fn — the loop's
                    // shape unchanged): `false` ends the session.
                    Ok(message) => match message.finite_asks() {
                        Ok(()) => {
                            if !handle_control(stream, recorder, message, &mut filter, gate)? {
                                break;
                            }
                        }
                        Err(violation) => {
                            // A non-finite ask rides the malformed-control
                            // discipline (the docs' own contract): one
                            // debug line naming the violation, then the
                            // session ends — the answer never echoes an
                            // `asked` array serde re-renders as `null`.
                            tracing::debug!(
                                target: "alacer::inspect",
                                violation,
                                "inspector client sent a non-finite ask — closing the session"
                            );
                            break;
                        }
                    },
                    Err(error) => {
                        // A malformed control frame is not a goodbye: the
                        // session's own discipline reports what it cannot
                        // parse (the accept loop's rule at the frame tier —
                        // the operator debugging a silent client has
                        // something to read), then the session ends — the
                        // loop keeps serving.
                        tracing::debug!(
                            target: "alacer::inspect",
                            error = %error,
                            "inspector client sent a control frame that did not parse — closing the session"
                        );
                        break;
                    }
                }
                had_work = true;
            }
            Some(ClientFrame::Ping(payload)) => {
                send_frame(stream, 0xA, &payload)?;
                had_work = true;
            }
            Some(ClientFrame::Pong) => break,
            // RFC 6455 §5.5.1: echo the close reason back, then end. The
            // echo's own failure is named, never swallowed: the socket
            // that died mid-session is the dead panel's one clue (the
            // malformed frame's rule at the write tier — the operator
            // debugging a silent client has something to read).
            Some(ClientFrame::Close(payload)) => {
                if let Err(error) = send_frame(stream, 0x8, &payload) {
                    tracing::debug!(
                        target: "alacer::inspect",
                        error = %error,
                        "the close echo refused to write — the session's socket is already gone"
                    );
                }
                break;
            }
        }
        if !had_work {
            // No events and no client traffic: brief sleep, then re-poll.
            // A condvar would be tighter; a 2 ms poll keeps the session
            // simple and the latency invisible for a devtools stream.
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
    }
    // The session's goodbye. Its failure is named, never swallowed —
    // the operator debugging a panel that went dark reads the error,
    // not a silent drop (the accept loop's rule at the write tier).
    if let Err(error) = send_frame(stream, 0x8, &[]) {
        tracing::debug!(
            target: "alacer::inspect",
            error = %error,
            "the session's close frame refused to write — the socket is already gone"
        );
    }
    Ok(())
}

/// One client control frame, answered — the dispatch arm the session
/// loop lifted beside itself (the loop's shape unchanged): the rings'
/// asks answered whole, the gate re-set and remembered (M145), the
/// goodbye the `false` the loop breaks on.
fn handle_control(
    stream: &mut TcpStream,
    recorder: &CausalRecorder,
    message: ClientMessage,
    filter: &mut TierFilter,
    gate: &std::sync::Arc<std::sync::Mutex<TierFilter>>,
) -> std::io::Result<bool> {
    let serialize_error = |what: &str, error: serde_json::Error| -> std::io::Error {
        std::io::Error::other(format!("the {what} payload refused to serialize: {error}"))
    };
    match message {
        ClientMessage::Clear => recorder.clear(),
        ClientMessage::Replay { after } => {
            // The rings' durable history as one burst (the
            // ask's own rule): per trail oldest first, the
            // vocabulary's order, nothing drained — the live
            // stream beside it continues untouched, and the
            // facts the session saw live may repeat (the
            // client folds them; ADR-0029's observability
            // rule names the burst on the log). Since M140
            // the ask may carry the `after` cursor: only the
            // facts recorded above it answer, the history
            // the client already carried staying silent.
            let burst = match after {
                Some(cursor) => recorder.replay_after(cursor),
                None => recorder.replay(),
            };
            tracing::debug!(
                target: "alacer::inspect",
                events = burst.len(),
                cursor = ?after,
                "inspector client asked for the rings' replay"
            );
            send_events(stream, burst, &serialize_error)?;
        }
        ClientMessage::Stats => {
            // The rings' occupancy as one event (M141): the
            // fact count beside one row per ring, the look
            // reading without disturbing — the replay ask's
            // own rule at the stats tier (ADR-0029's rule
            // names the ask on the log).
            let answer = recorder.stats();
            tracing::debug!(
                target: "alacer::inspect",
                "inspector client asked what the rings hold"
            );
            let payload =
                serde_json::to_string(&answer).map_err(|error| serialize_error("stats", error))?;
            send_text(stream, &payload)?;
        }
        ClientMessage::Trace => {
            // The frame journal as a Chrome Trace document (M262,
            // ADR-0190): the rings' frames, read without disturbing
            // (the stats ask's own rule).
            let answer = crate::wire::WireEvent::Trace {
                trace: recorder.chrome_trace(),
            };
            tracing::debug!(
                target: "alacer::inspect",
                "inspector client asked for the frame-journal trace"
            );
            let payload =
                serde_json::to_string(&answer).map_err(|error| serialize_error("trace", error))?;
            send_text(stream, &payload)?;
        }
        ClientMessage::Provenance => {
            answer_provenance(stream, recorder)?;
        }
        ClientMessage::TreeDump => {
            // The resolved tree's shape as one event (the dump ask):
            // the state the observer's tree door retained, read without
            // disturbing (the replay ask's own rule — no ring drains,
            // the broadcast queue untouched), the contents the
            // secret-carrying rule keeps off the wire absent from the
            // shape (the wire_tree conversion's own contract).
            let answer = crate::wire::wire_tree(recorder.latest_tree().as_deref());
            let node_count = match &answer {
                crate::wire::WireEvent::Tree { nodes, .. } => nodes.len(),
                _ => 0,
            };
            tracing::debug!(
                target: "alacer::inspect",
                nodes = node_count,
                "inspector client asked for the resolved tree"
            );
            let payload =
                serde_json::to_string(&answer).map_err(|error| serialize_error("tree", error))?;
            send_text(stream, &payload)?;
        }
        ClientMessage::HitAsk { point } => {
            answer_hit_ask(stream, recorder, point)?;
        }
        ClientMessage::RegionAsk { rect } => {
            answer_region_ask(stream, recorder, rect)?;
        }
        ClientMessage::PathAsk { node } => {
            answer_path_ask(stream, recorder, node)?;
        }
        ClientMessage::DescendantsAsk { node } => {
            answer_descendants_ask(stream, recorder, node)?;
        }
        ClientMessage::SiblingsAsk { node } => {
            answer_siblings_ask(stream, recorder, node)?;
        }
        ClientMessage::FindAsk { query, role } => {
            if !answer_find_ask(stream, recorder, &query, role.as_deref())? {
                return Ok(false);
            }
        }
        ClientMessage::Bye => return Ok(false),
        ClientMessage::Subscribe { tiers } => {
            // The live-stream gate, re-set (M142): the bare
            // ask restores the whole stream, a list gates
            // the fan-out to the named tiers, an empty list
            // mutes it — the rings keep recording either
            // way (the gate is this session's fan-out, the
            // capture and the answers' doors untouched).
            // The gate takes hold from this frame's drain
            // onward: the facts the session delivered
            // before the ask landed crossed while the
            // stream was the stream it was. Since M145 the
            // ask's shape is what the server remembers
            // (ADR-0149): the next session starts under
            // this gate, the reconnecting panel reading
            // its own ask back from the greeting instead
            // of re-asking blind.
            tracing::debug!(
                target: "alacer::inspect",
                tiers = ?tiers,
                "inspector client asked the stream to gate by tier"
            );
            *filter = TierFilter::from_ask(tiers);
            *gate
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner) = filter.clone();
        }
    }
    Ok(true)
}

/// The point ask's answer (M146, ADR-0150), one dispatch arm lifted
/// beside the control's own (`handle_control`'s shape unchanged): which
/// node the asked point touches — the geometry query over the state the
/// observer's tree door retained, the dump ask's own rule at the point
/// tier: read without disturbing (no ring drains, the broadcast queue
/// untouched), the contents the secret-carrying rule keeps off the wire
/// absent from the shape (the `wire_hit` conversion's own contract).
fn answer_hit_ask(
    stream: &mut TcpStream,
    recorder: &CausalRecorder,
    point: [f32; 2],
) -> std::io::Result<()> {
    let serialize_error = |error: serde_json::Error| -> std::io::Error {
        std::io::Error::other(format!("the hit payload refused to serialize: {error}"))
    };
    let answer = crate::wire::wire_hit(recorder.latest_tree().as_deref(), point);
    let (landed, walked) = match &answer {
        crate::wire::WireEvent::Hit {
            landed, ancestry, ..
        } => (*landed, ancestry.len()),
        _ => (false, 0),
    };
    tracing::debug!(
        target: "alacer::inspect",
        landed,
        ancestry = walked,
        "inspector client asked which node the point touches"
    );
    let payload = serde_json::to_string(&answer).map_err(serialize_error)?;
    send_text(stream, &payload)
}

/// The provenance ask's answer (M276, ADR-0205), one dispatch arm lifted
/// beside the control's own (`handle_control`'s shape unchanged): the
/// write and edge rings beside the latest frame's pass ledger, read
/// without disturbing (the stats and trace asks' own rule) — the graph
/// the embedded client's provenance panel draws, write → node → pass.
fn answer_provenance(stream: &mut TcpStream, recorder: &CausalRecorder) -> std::io::Result<()> {
    let serialize_error = |error: serde_json::Error| -> std::io::Error {
        std::io::Error::other(format!(
            "the provenance payload refused to serialize: {error}"
        ))
    };
    let answer = crate::wire::wire_provenance(
        &recorder.writes(),
        &recorder.edges(),
        recorder.latest_frame().as_ref(),
    );
    let (writes, edges, passes) = match &answer {
        crate::wire::WireEvent::Provenance {
            writes,
            edges,
            passes,
            ..
        } => (writes.len(), edges.len(), passes.len()),
        _ => (0, 0, 0),
    };
    tracing::debug!(
        target: "alacer::inspect",
        writes,
        edges,
        passes,
        "inspector client asked for the provenance graph"
    );
    let payload = serde_json::to_string(&answer).map_err(serialize_error)?;
    send_text(stream, &payload)
}

/// The region ask's answer (M148, ADR-0152), one dispatch arm lifted
/// beside the control's own (`handle_control`'s shape unchanged): which
/// nodes the asked rect touches — the point ask's own rule at the
/// region tier: the geometry query over the state the observer's tree
/// door retained, read without disturbing (no ring drains, the
/// broadcast queue untouched), the contents the secret-carrying rule
/// keeps off the wire absent from the shape (the `wire_region`
/// conversion's own contract). A rect naming no positive area —
/// inverted or empty extents — touches nothing: the empty answer the
/// honest absence, never a refusal; a non-finite rect never reaches
/// this arm (the array parse refuses at the frame tier, the
/// report-and-close the point ask's own note names).
fn answer_region_ask(
    stream: &mut TcpStream,
    recorder: &CausalRecorder,
    rect: [f32; 4],
) -> std::io::Result<()> {
    let serialize_error = |error: serde_json::Error| -> std::io::Error {
        std::io::Error::other(format!("the region payload refused to serialize: {error}"))
    };
    let answer = crate::wire::wire_region(recorder.latest_tree().as_deref(), rect);
    let touched = match &answer {
        crate::wire::WireEvent::Region { matches, .. } => matches.len(),
        _ => 0,
    };
    tracing::debug!(
        target: "alacer::inspect",
        matches = touched,
        "inspector client asked which nodes the rect touches"
    );
    let payload = serde_json::to_string(&answer).map_err(serialize_error)?;
    send_text(stream, &payload)
}

/// The path ask's answer (M149, ADR-0153), one dispatch arm lifted
/// beside the control's own (`handle_control`'s shape unchanged): where
/// the asked node stands — the point ask's own rule at the address
/// tier: the ancestry query over the state the observer's tree door
/// retained, read without disturbing (no ring drains, the broadcast
/// queue untouched), the contents the secret-carrying rule keeps off
/// the wire absent from the shape (the `wire_path` conversion's own
/// contract).
fn answer_path_ask(
    stream: &mut TcpStream,
    recorder: &CausalRecorder,
    node: u64,
) -> std::io::Result<()> {
    let serialize_error = |error: serde_json::Error| -> std::io::Error {
        std::io::Error::other(format!("the path payload refused to serialize: {error}"))
    };
    let answer = crate::wire::wire_path(recorder.latest_tree().as_deref(), node);
    let (landed, walked) = match &answer {
        crate::wire::WireEvent::Path {
            landed, ancestry, ..
        } => (*landed, ancestry.len()),
        _ => (false, 0),
    };
    tracing::debug!(
        target: "alacer::inspect",
        landed,
        ancestry = walked,
        "inspector client asked where the node stands"
    );
    let payload = serde_json::to_string(&answer).map_err(serialize_error)?;
    send_text(stream, &payload)
}

/// The descendant ask's answer (M150, ADR-0154), one dispatch arm lifted
/// beside the control's own (`handle_control`'s shape unchanged): what
/// stands beneath the asked node — the path ask's own rule at the
/// beneath tier: the subtree query over the state the observer's tree
/// door retained, read without disturbing (no ring drains, the
/// broadcast queue untouched), the contents the secret-carrying rule
/// keeps off the wire absent from the shape (the `wire_descendants`
/// conversion's own contract).
fn answer_descendants_ask(
    stream: &mut TcpStream,
    recorder: &CausalRecorder,
    node: u64,
) -> std::io::Result<()> {
    let serialize_error = |error: serde_json::Error| -> std::io::Error {
        std::io::Error::other(format!(
            "the descendants payload refused to serialize: {error}"
        ))
    };
    let answer = crate::wire::wire_descendants(recorder.latest_tree().as_deref(), node);
    let (landed, stood) = match &answer {
        crate::wire::WireEvent::Descendants {
            landed, beneath, ..
        } => (*landed, beneath.len()),
        _ => (false, 0),
    };
    tracing::debug!(
        target: "alacer::inspect",
        landed,
        beneath = stood,
        "inspector client asked what stands beneath the node"
    );
    let payload = serde_json::to_string(&answer).map_err(serialize_error)?;
    send_text(stream, &payload)
}

/// The sibling ask's answer (M151, ADR-0155), one dispatch arm lifted
/// beside the control's own (`handle_control`'s shape unchanged): what
/// stands in the parent's row beside the asked node — the descendant
/// ask's own rule at the beside tier: the row query over the state the
/// observer's tree door retained, read without disturbing (no ring
/// drains, the broadcast queue untouched), the contents the
/// secret-carrying rule keeps off the wire absent from the shape (the
/// `wire_siblings` conversion's own contract).
fn answer_siblings_ask(
    stream: &mut TcpStream,
    recorder: &CausalRecorder,
    node: u64,
) -> std::io::Result<()> {
    let serialize_error = |error: serde_json::Error| -> std::io::Error {
        std::io::Error::other(format!(
            "the siblings payload refused to serialize: {error}"
        ))
    };
    let answer = crate::wire::wire_siblings(recorder.latest_tree().as_deref(), node);
    let (landed, stood) = match &answer {
        crate::wire::WireEvent::Siblings { landed, beside, .. } => (*landed, beside.len()),
        _ => (false, 0),
    };
    tracing::debug!(
        target: "alacer::inspect",
        landed,
        beside = stood,
        "inspector client asked what stands beside the node"
    );
    let payload = serde_json::to_string(&answer).map_err(serialize_error)?;
    send_text(stream, &payload)
}

/// The word ask's answer (M147, ADR-0151), one dispatch arm lifted
/// beside the control's own (`handle_control`'s shape unchanged): the
/// nodes whose resolved names carry the query — the point ask's own
/// rule at the name tier: the state the observer's tree door retained
/// answers, the ask reads without disturbing (no ring drains, the
/// broadcast queue untouched), the contents the secret-carrying rule
/// keeps off the wire absent from the shape (the query reads the
/// resolved names, never the values). The role word parses through the
/// core vocabulary's own parse door (`Role::from_name`); a word outside
/// the roles' list is a malformed control frame — the documented
/// report-and-close behavior, the `false` the loop breaks on (the
/// unknown control's rule, at the name tier).
fn answer_find_ask(
    stream: &mut TcpStream,
    recorder: &CausalRecorder,
    query: &str,
    role: Option<&str>,
) -> std::io::Result<bool> {
    let serialize_error = |error: serde_json::Error| -> std::io::Error {
        std::io::Error::other(format!("the find payload refused to serialize: {error}"))
    };
    let parsed = match role {
        None => Some(None),
        Some(word) => alacer_core::Role::from_name(word).map(Some),
    };
    let Some(role) = parsed else {
        tracing::debug!(
            target: "alacer::inspect",
            word = role.unwrap_or(""),
            "inspector client sent a find ask whose role word the vocabulary does not name — closing the session"
        );
        return Ok(false);
    };
    let answer = crate::wire::wire_find(recorder.latest_tree().as_deref(), query, role);
    let found = match &answer {
        crate::wire::WireEvent::Find { matches, .. } => matches.len(),
        _ => 0,
    };
    tracing::debug!(
        target: "alacer::inspect",
        matches = found,
        "inspector client asked which names carry the query"
    );
    let payload = serde_json::to_string(&answer).map_err(serialize_error)?;
    send_text(stream, &payload)?;
    Ok(true)
}

/// What the client sent, one frame at a time.
///
/// The WebSocket frame layer's public decode vocabulary (M173): the
/// `inspect_wire` fuzz target and the M173 exit-criteria suite drive
/// [`parse_client_frame`] with arbitrary bytes and assert every outcome is
/// one of these variants or a named refusal.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ClientFrame {
    /// A data frame's payload (text, or binary read as text), decoded as
    /// UTF-8; a payload that is not UTF-8 is a named refusal.
    Text(String),
    /// A ping control frame carrying its payload (the session echoes it
    /// back as a pong).
    Ping(Vec<u8>),
    /// A pong control frame (an unsolicited one ends the session).
    Pong,
    /// A close control frame carrying its reason (the session echoes it).
    Close(Vec<u8>),
    /// A well-formed frame of an opcode the session does not answer
    /// (continuations and reserved opcodes): consumed, no action.
    Ignored,
}

/// The largest client payload this server buffers, in bytes. Controls and
/// asks are small JSON documents; a declared length above the cap is a
/// protocol violation refused BEFORE any allocation — the old reader
/// trusted the client-declared length and `vec![0_u8; length]`-allocated
/// it, so one 14-byte header declaring a 64-bit length aborted the whole
/// process (an allocation failure aborts; it is not a catchable error).
pub const MAX_CLIENT_PAYLOAD: usize = 16 * 1024 * 1024;

/// The largest WebSocket frame header a client frame carries: two bytes,
/// an eight-byte extended length, and the four-byte mask.
const MAX_FRAME_HEADER: usize = 14;

/// The most bytes one in-flight client frame occupies: the payload cap plus
/// the largest header. The client frame buffer never grows past this, so a
/// parser fed arbitrary bytes allocates a bounded amount.
pub const MAX_CLIENT_FRAME: usize = MAX_CLIENT_PAYLOAD + MAX_FRAME_HEADER;

/// The largest request-head line this server parses, in bytes — a head
/// without a newline inside the cap is a protocol violation, never
/// unbounded memory growth (`read_line` grows until `\n` otherwise).
const MAX_REQUEST_HEAD_LINE: usize = 8 * 1024;

/// The client's frames, read incrementally: bytes accumulate in one buffer
/// across polls, so a frame TCP-segmented across packets parses whole. The
/// old reader parsed straight off the socket with `read_exact`, which
/// consumes the bytes it managed to read before reporting `WouldBlock` —
/// a header byte eaten by one poll was gone forever (the stream desynced
/// and the client's next control parsed as garbage), and a `WouldBlock`
/// landing mid-payload propagated out of the session loop and killed the
/// session for a frame that had merely arrived in two packets.
struct ClientFrameReader {
    buffer: Vec<u8>,
}

impl ClientFrameReader {
    fn new() -> Self {
        Self { buffer: Vec::new() }
    }

    /// Polls for one complete frame without blocking: drains what the
    /// socket offers into the buffer, then parses a frame from the front
    /// when one is complete. Returns `None` while the
    /// frame is still partial — the bytes stay buffered for the next
    /// poll, never re-read, never lost.
    fn poll(&mut self, reader: &mut BufReader<TcpStream>) -> std::io::Result<Option<ClientFrame>> {
        reader.get_mut().set_nonblocking(true)?;
        let ended = self.fill(reader);
        reader.get_mut().set_nonblocking(false)?;
        let ended = ended?;
        if ended {
            // The clean goodbye: EOF with nothing buffered. A partial
            // frame under EOF is a stream that ended mid-frame — a
            // protocol violation, not a goodbye.
            if self.buffer.is_empty() {
                return Ok(Some(ClientFrame::Close(Vec::new())));
            }
            return Err(std::io::Error::new(
                std::io::ErrorKind::UnexpectedEof,
                "the client stream ended mid-frame",
            ));
        }
        self.parse()
    }

    /// Drains everything the socket has already received into the buffer;
    /// the nonblocking `WouldBlock` ends the drain, the buffer keeps what
    /// it got. Returns whether the stream ended.
    fn fill(&mut self, reader: &mut BufReader<TcpStream>) -> std::io::Result<bool> {
        let mut chunk = [0_u8; 4096];
        loop {
            match reader.read(&mut chunk) {
                Ok(0) => return Ok(true),
                Ok(n) => feed_client_bytes(&mut self.buffer, &chunk[..n])?,
                Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => return Ok(false),
                Err(error) => return Err(error),
            }
        }
    }

    /// Parses one complete frame from the buffer's front, or `None` while
    /// the frame is still partial. The declared length is checked against
    /// the cap before anything allocates.
    fn parse(&mut self) -> std::io::Result<Option<ClientFrame>> {
        parse_client_frame(&mut self.buffer)
    }
}

/// Appends `bytes` to a client frame buffer, enforcing the payload cap
/// before anything allocates.
///
/// The buffer holds at most one in-flight frame: [`MAX_CLIENT_FRAME`]
/// bytes. A feed that would
/// grow it past that bound is refused with an
/// [`std::io::ErrorKind::InvalidData`] error naming the cap, and the buffer
/// is left unchanged.
///
/// # Errors
///
/// Returns an `InvalidData` error when the buffer would outgrow the cap.
pub fn feed_client_bytes(buffer: &mut Vec<u8>, bytes: &[u8]) -> std::io::Result<()> {
    if buffer.len().saturating_add(bytes.len()) > MAX_CLIENT_FRAME {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            format!(
                "the client streamed past the {MAX_CLIENT_PAYLOAD}-byte cap before a frame completed: protocol violation"
            ),
        ));
    }
    buffer.extend_from_slice(bytes);
    Ok(())
}

/// Parses one complete client frame from the front of `buffer`.
///
/// The declared length is checked against [`MAX_CLIENT_PAYLOAD`] before
/// anything allocates: a length the server would never buffer is a named
/// [`std::io::ErrorKind::InvalidData`] refusal, never a giant allocation.
/// A frame whose bytes have not all arrived answers `Ok(None)` and leaves
/// the buffer untouched (the caller feeds more and retries); a complete
/// frame is drained from the buffer.
///
/// # Errors
///
/// Returns an `InvalidData` error when the declared payload length is above
/// the cap or does not fit `usize`, and when a data frame's payload is not
/// valid UTF-8.
pub fn parse_client_frame(buffer: &mut Vec<u8>) -> std::io::Result<Option<ClientFrame>> {
    if buffer.len() < 2 {
        return Ok(None);
    }
    let opcode = buffer[0] & 0x0F;
    let masked = buffer[1] & 0x80 != 0;
    let mut length = u64::from(buffer[1] & 0x7F);
    let mut head = 2_usize;
    if length == 126 {
        if buffer.len() < head + 2 {
            return Ok(None);
        }
        length = u64::from(u16::from_be_bytes([buffer[2], buffer[3]]));
        head += 2;
    } else if length == 127 {
        if buffer.len() < head + 8 {
            return Ok(None);
        }
        let mut extended = [0_u8; 8];
        extended.copy_from_slice(&buffer[head..head + 8]);
        length = u64::from_be_bytes(extended);
        head += 8;
    }
    let mask: Option<[u8; 4]> = if masked {
        if buffer.len() < head + 4 {
            return Ok(None);
        }
        let bytes = [
            buffer[head],
            buffer[head + 1],
            buffer[head + 2],
            buffer[head + 3],
        ];
        head += 4;
        Some(bytes)
    } else {
        None
    };
    // A declared length above the cap is a protocol violation, refused
    // honestly BEFORE any allocation — never munged into a smaller read
    // and called a frame (the "named refusals, never silent drops" rule).
    if length > MAX_CLIENT_PAYLOAD as u64 {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            format!(
                "the client frame declares {length} bytes, above the {MAX_CLIENT_PAYLOAD}-byte payload cap: a length the server will never buffer is a protocol violation"
            ),
        ));
    }
    let Ok(length) = usize::try_from(length) else {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            "the declared length does not fit this platform's usize: protocol violation",
        ));
    };
    if buffer.len() < head + length {
        return Ok(None);
    }
    let mut payload = buffer[head..head + length].to_vec();
    if let Some(mask) = mask {
        for (index, byte) in payload.iter_mut().enumerate() {
            *byte ^= mask[index % 4];
        }
    }
    buffer.drain(..head + length);
    Ok(Some(match opcode {
        0x1 | 0x2 => ClientFrame::Text(String::from_utf8(payload).map_err(|error| {
            std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                format!("the client data frame is not valid UTF-8: {error}"),
            )
        })?),
        0x8 => ClientFrame::Close(payload),
        0x9 => ClientFrame::Ping(payload),
        0xA => ClientFrame::Pong,
        _ => ClientFrame::Ignored,
    }))
}

/// Sends one server frame (FIN + opcode; servers never mask, RFC 6455 §5.1).
fn send_frame(stream: &mut TcpStream, opcode: u8, payload: &[u8]) -> std::io::Result<()> {
    let mut frame = Vec::with_capacity(payload.len() + 10);
    frame.push(0x80 | opcode);
    let length = payload.len();
    if length < 126 {
        frame.push(alacer_core::num::usize_to_u8(length));
    } else if u16::try_from(length).is_ok() {
        frame.push(126);
        frame.extend_from_slice(&alacer_core::num::usize_to_u16(length).to_be_bytes());
    } else {
        frame.push(127);
        frame.extend_from_slice(&(length as u64).to_be_bytes());
    }
    frame.extend_from_slice(payload);
    stream.write_all(&frame)?;
    stream.flush()
}

/// Sends one text frame.
fn send_text(stream: &mut TcpStream, text: &str) -> std::io::Result<()> {
    send_frame(stream, 0x1, text.as_bytes())
}

/// Serializes and sends the session's events in order — the live
/// drain's push and the replay burst's stream are one shape (the wire's
/// own words, the session's two doors), so the loops are one helper
/// beside the call sites.
fn send_events(
    stream: &mut TcpStream,
    events: Vec<WireEvent>,
    serialize: &impl Fn(&str, serde_json::Error) -> std::io::Error,
) -> std::io::Result<()> {
    for event in events {
        let payload =
            serde_json::to_string(&event).map_err(|error| serialize("wire event", error))?;
        send_text(stream, &payload)?;
    }
    Ok(())
}

/// The embedded client: the standalone inspector app (§13.3 "the inspector
/// is a standalone app").
#[must_use]
pub fn inspector_html() -> String {
    include_str!("inspector.html").to_string()
}

/// The broadcast push the recorder handle performs (kept here so the wire
/// vocabulary and its cap live beside the session that drains them — the
/// cap the recorder imports from [`crate::recorder`], one constant the
/// two halves share, never two numbers a comment has to hold together).
/// The eviction is counted, not swallowed: the stats answer's `broadcast`
/// row names the stream's own loss (M141).
pub(crate) fn push_broadcast(
    queue: &mut std::collections::VecDeque<WireEvent>,
    evicted: &mut u64,
    event: WireEvent,
) {
    if queue.len() >= BROADCAST_RING_CAP {
        queue.pop_front();
        *evicted = evicted.saturating_add(1);
    }
    queue.push_back(event);
}

/// Makes the recorder's broadcast conversion available to the recorder
/// module without a public cross-module dependency cycle. Total: every
/// `InspectEvent` kind has a wire shape.
pub(crate) fn wire_event_of(event: &alacer_core::inspect::InspectEvent) -> WireEvent {
    match event {
        alacer_core::inspect::InspectEvent::Edge(activation) => wire::wire_edge(activation),
        alacer_core::inspect::InspectEvent::Write(write) => wire::wire_write(write),
        alacer_core::inspect::InspectEvent::Input(input) => WireEvent::Input {
            input: wire::input_name(input.kind).to_string(),
            target: input.target.map(alacer_core::NodeId::raw),
        },
        alacer_core::inspect::InspectEvent::Focus(record) => wire::wire_focus(record),
        alacer_core::inspect::InspectEvent::Edit(record) => wire::wire_edit(record),
        alacer_core::inspect::InspectEvent::Announce(record) => wire::wire_announce(record),
        alacer_core::inspect::InspectEvent::Key(record) => wire::wire_key(record),
        alacer_core::inspect::InspectEvent::Clipboard(record) => wire::wire_clipboard(record),
        alacer_core::inspect::InspectEvent::Value(record) => wire::wire_value(record),
        alacer_core::inspect::InspectEvent::Gesture(record) => wire::wire_gesture(record),
        alacer_core::inspect::InspectEvent::Scroll(record) => wire::wire_scroll(record),
        alacer_core::inspect::InspectEvent::TextWrite(record) => wire::wire_text_write(record),
        alacer_core::inspect::InspectEvent::RouteDrop(record) => wire::wire_route_drop(record),
        alacer_core::inspect::InspectEvent::KeyEdit(record) => wire::wire_key_edit(record),
        alacer_core::inspect::InspectEvent::Preedit(record) => wire::wire_preedit(record),
        alacer_core::inspect::InspectEvent::A11yEcho(record) => wire::wire_a11y_echo(record),
        alacer_core::inspect::InspectEvent::Action(record) => wire::wire_action(record),
        alacer_core::inspect::InspectEvent::FrameRefusal(record) => {
            wire::wire_frame_refusal(record)
        }
        alacer_core::inspect::InspectEvent::ViewPatch(record) => wire::wire_view_patch(record),
        alacer_core::inspect::InspectEvent::Theme(record) => wire::wire_theme(record),
        alacer_core::inspect::InspectEvent::Setting(record) => wire::wire_setting(record),
        alacer_core::inspect::InspectEvent::Cursor(record) => wire::wire_cursor(record),
        alacer_core::inspect::InspectEvent::Frame(summary) => wire::wire_frame(summary),
    }
}
