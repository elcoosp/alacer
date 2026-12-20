//! The `inspect_wire` fuzz seed format and the inspector protocol oracle
//! (M173, ADR-0177).
//!
//! The fuzz target in `fuzz/fuzz_targets/inspect_wire.rs` and the M173
//! exit-criteria suite share this module, so the bytes in
//! `fuzz/corpus/inspect_wire/` mean exactly one thing in both places.
//!
//! A seed begins with [`SEED_MAGIC`], then one mode byte:
//!
//! - [`MODE_COMMAND`] (`0`): the rest is one JSON control payload, parsed
//!   through [`alacer_inspect::wire::ClientMessage`]'s `serde` door;
//! - [`MODE_FRAMES`] (`1`): the rest is a raw WebSocket byte stream, fed to
//!   [`alacer_inspect::server::feed_client_bytes`] and decoded frame by
//!   frame through [`alacer_inspect::server::parse_client_frame`]; every
//!   text frame's payload is then parsed as a control.
//!
//! Every path asserts the milestone's invariants:
//!
//! - **no panic** — the driver returns normally for every input;
//! - **no unbounded allocation** — the frame buffer never grows past
//!   [`alacer_inspect::server::MAX_CLIENT_FRAME`], a declared length above
//!   the payload cap is refused before a payload is allocated, and every
//!   decoded payload is at most `MAX_CLIENT_PAYLOAD`;
//! - **every malformed input is a named refusal** — a refused frame is an
//!   `InvalidData` error with a non-empty message, and a refused control is
//!   a `serde` error with a non-empty message (the post-parse finiteness
//!   check is the third named refusal);
//! - **a valid round-trip re-encodes to an equivalent command** — a control
//!   that parsed and passed the finiteness check re-serializes and parses
//!   back to an equal value.

use alacer_inspect::server::{
    ClientFrame, MAX_CLIENT_FRAME, MAX_CLIENT_PAYLOAD, feed_client_bytes, parse_client_frame,
};
use alacer_inspect::wire::ClientMessage;

/// The four-byte corpus magic every seed begins with (`AIW1`).
pub const SEED_MAGIC: [u8; 4] = *b"AIW1";

/// The mode byte naming a seed whose payload is one JSON control.
pub const MODE_COMMAND: u8 = 0;

/// The mode byte naming a seed whose payload is a raw WebSocket stream.
pub const MODE_FRAMES: u8 = 1;

/// Builds a seed: the magic, the mode byte, then the payload.
#[must_use]
pub fn seed(mode: u8, payload: &[u8]) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(SEED_MAGIC.len() + 1 + payload.len());
    bytes.extend_from_slice(&SEED_MAGIC);
    bytes.push(mode);
    bytes.extend_from_slice(payload);
    bytes
}

/// What one seed exercised, counted so the suite can assert a seed is not
/// silently uninteresting.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Evidence {
    /// Complete frames the byte stream yielded.
    pub frames: usize,
    /// Text frames among them (each then parsed as a control).
    pub texts: usize,
    /// Frames of an opcode the session ignores.
    pub ignored_frames: usize,
    /// Controls that parsed as a [`ClientMessage`].
    pub commands: usize,
    /// Controls that parsed, passed the finiteness check, and round-tripped.
    pub round_trips: usize,
    /// Parsed asks whose post-parse finiteness check refused them.
    pub non_finite_asks: usize,
    /// Incomplete trailing frames (`Ok(None)`) left in the buffer.
    pub partials: usize,
    /// Frame-layer refusals (cap, `usize`, UTF-8) including feed refusals.
    pub refused_frames: usize,
    /// Control payloads `serde` refused.
    pub refused_commands: usize,
}

impl Evidence {
    /// Whether anything was actually decoded or refused: the seed is not
    /// silently uninteresting.
    #[must_use]
    pub fn decoded_anything(&self) -> bool {
        *self != Self::default()
    }

    /// The total number of refusals the input earned.
    #[must_use]
    pub fn refusals(&self) -> usize {
        self.refused_frames + self.refused_commands + self.non_finite_asks
    }
}

/// Drives one seed, or `None` when the bytes are too short or carry no
/// [`SEED_MAGIC`] (the fuzz target treats that as uninteresting).
///
/// The invariants in the module docs are asserted here, so a caller runs a
/// seed and trusts the `Evidence` it gets back.
///
/// # Panics
///
/// Panics when an invariant fails: a refusal without a name, an allocation
/// past the cap, or a control that fails to round-trip. These are the
/// properties the target exists to falsify.
#[must_use]
pub fn drive_seed(data: &[u8]) -> Option<Evidence> {
    let rest = data.strip_prefix(SEED_MAGIC.as_slice())?;
    let (&mode, payload) = rest.split_first()?;
    let mut evidence = Evidence::default();
    match mode {
        MODE_COMMAND => match std::str::from_utf8(payload) {
            Ok(text) => drive_command(text, &mut evidence),
            // JSON is UTF-8 by definition: a command payload that is not
            // is the malformed frame's own named refusal.
            Err(error) => {
                assert!(
                    !error.to_string().is_empty(),
                    "the refusal names its reason"
                );
                evidence.refused_commands += 1;
            }
        },
        MODE_FRAMES => drive_frames(payload, &mut evidence),
        // A mode outside the vocabulary is uninteresting, never a panic:
        // the target must survive arbitrary bytes.
        _ => {}
    }
    Some(evidence)
}

/// Feeds a raw WebSocket byte stream and decodes every frame it yields.
fn drive_frames(payload: &[u8], evidence: &mut Evidence) {
    let mut buffer = Vec::new();
    if feed_client_bytes(&mut buffer, payload).is_err() {
        // The whole stream is past the cap: a named refusal, and the
        // buffer stayed empty (the cap checked before the append).
        evidence.refused_frames += 1;
        assert!(buffer.is_empty(), "a refused feed allocated nothing");
        return;
    }
    assert!(
        buffer.len() <= MAX_CLIENT_FRAME,
        "the frame buffer never grows past the cap"
    );
    // Each complete frame consumes at least two bytes, so this many
    // iterations always drains the buffer; the bound keeps a malformed
    // stream from looping.
    for _ in 0..payload.len().saturating_add(1) {
        match parse_client_frame(&mut buffer) {
            Ok(None) => {
                evidence.partials += 1;
                return;
            }
            Err(error) => {
                assert_eq!(
                    error.kind(),
                    std::io::ErrorKind::InvalidData,
                    "a frame refusal is a protocol violation, got {error:?}"
                );
                assert!(
                    !error.to_string().is_empty(),
                    "a frame refusal names its reason"
                );
                evidence.refused_frames += 1;
                return;
            }
            Ok(Some(frame)) => {
                evidence.frames += 1;
                match frame {
                    ClientFrame::Text(text) => {
                        evidence.texts += 1;
                        assert!(
                            text.len() <= MAX_CLIENT_PAYLOAD,
                            "a decoded text payload is bounded by the cap"
                        );
                        drive_command(&text, evidence);
                    }
                    ClientFrame::Ping(bytes) | ClientFrame::Close(bytes) => {
                        assert!(
                            bytes.len() <= MAX_CLIENT_PAYLOAD,
                            "a decoded control payload is bounded by the cap"
                        );
                    }
                    ClientFrame::Pong => {}
                    ClientFrame::Ignored => evidence.ignored_frames += 1,
                }
            }
        }
    }
    panic!("the frame loop left bytes undecoded");
}

/// Parses one JSON control and, when it is valid, checks it round-trips.
fn drive_command(text: &str, evidence: &mut Evidence) {
    match serde_json::from_str::<ClientMessage>(text) {
        Ok(message) => {
            evidence.commands += 1;
            if message.finite_asks().is_err() {
                evidence.non_finite_asks += 1;
                return;
            }
            let encoded = serde_json::to_string(&message)
                .unwrap_or_else(|error| panic!("a parsed control re-encodes: {error}"));
            let reparsed = serde_json::from_str::<ClientMessage>(&encoded)
                .unwrap_or_else(|error| panic!("a re-encoded control parses: {error} ({encoded})"));
            assert_eq!(reparsed, message, "the round-trip is equivalent: {encoded}");
            evidence.round_trips += 1;
        }
        Err(error) => {
            assert!(
                !error.to_string().is_empty(),
                "a control refusal names its reason"
            );
            evidence.refused_commands += 1;
        }
    }
}
