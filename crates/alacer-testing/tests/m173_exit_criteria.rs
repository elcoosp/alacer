#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]
//! M173 exit criteria (§0, ADR-0177): the `inspect_wire` fuzz target and the
//! inspector protocol's malformed-input discipline.
//!
//! The milestone's exit gate is a 60-second run with no crash (G14). That
//! run needs the nightly sanitizer toolchain and a wall clock, so the suite
//! proves what is checkable headlessly instead:
//!
//! - `fuzz/Cargo.toml` declares the `inspect_wire` target over
//!   `fuzz_targets/inspect_wire.rs`, and the target drives the shared
//!   driver (`alacer_testing::inspect_wire::drive_seed`);
//! - the seed corpus is non-empty, every seed carries the corpus magic, and
//!   every seed drives without panic through the real parsing entry points;
//! - a deterministic set of malformed frames and controls each yields a
//!   named refusal (no panic) through the public parsing API;
//! - a valid frame and control round-trip to equivalent values.

use alacer_inspect::server::{
    ClientFrame, MAX_CLIENT_FRAME, MAX_CLIENT_PAYLOAD, feed_client_bytes, parse_client_frame,
};
use alacer_inspect::wire::ClientMessage;
use alacer_testing::inspect_wire::{SEED_MAGIC, drive_seed, seed};
use std::path::PathBuf;

/// The workspace root: the suite rides `crates/alacer-testing`, two levels
/// down.
fn workspace_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../")
        .canonicalize()
        .expect("workspace root resolves")
}

fn read_workspace_file(path: &str) -> String {
    let path = workspace_root().join(path);
    std::fs::read_to_string(&path)
        .unwrap_or_else(|error| panic!("required file {} missing: {error}", path.display()))
}

/// The committed seeds, name and bytes, sorted by name.
fn corpus_seeds() -> Vec<(String, Vec<u8>)> {
    let directory = workspace_root().join("fuzz/corpus/inspect_wire");
    let mut entries: Vec<(String, Vec<u8>)> = std::fs::read_dir(&directory)
        .unwrap_or_else(|error| panic!("corpus directory {}: {error}", directory.display()))
        .map(|entry| entry.expect("corpus entry reads"))
        .filter_map(|entry| {
            let name = entry.file_name().to_str()?.to_owned();
            if name.starts_with('.') {
                return None;
            }
            let bytes = std::fs::read(entry.path()).expect("seed reads");
            Some((name, bytes))
        })
        .collect();
    entries.sort();
    entries
}

/// A masked client text frame carrying `payload` (mask zero, so the
/// payload is itself on the wire).
fn masked_text(payload: &[u8]) -> Vec<u8> {
    assert!(payload.len() < 126, "the helper's short-length form");
    let mut frame = vec![
        0x81,
        0x80 | u8::try_from(payload.len()).expect("length fits"),
    ];
    frame.extend_from_slice(&[0, 0, 0, 0]);
    frame.extend_from_slice(payload);
    frame
}

#[test]
fn m173_the_fuzz_crate_declares_the_inspect_wire_target() {
    let manifest = read_workspace_file("fuzz/Cargo.toml");
    assert!(
        manifest.contains("cargo-fuzz = true"),
        "the crate opts into cargo-fuzz"
    );
    assert!(
        manifest.contains("name = \"inspect_wire\""),
        "the target is named inspect_wire"
    );
    assert!(
        manifest.contains("path = \"fuzz_targets/inspect_wire.rs\""),
        "the target builds the declared source"
    );
    assert!(
        manifest.contains("libfuzzer-sys"),
        "the target links libFuzzer"
    );

    let target = read_workspace_file("fuzz/fuzz_targets/inspect_wire.rs");
    assert!(
        target.contains("fuzz_target!"),
        "the target is a fuzz target"
    );
    assert!(
        target.contains("inspect_wire::drive_seed"),
        "the target drives the shared seed driver"
    );
}

#[test]
fn m173_the_corpus_is_non_empty_and_every_seed_drives() {
    let seeds = corpus_seeds();
    assert!(!seeds.is_empty(), "the seed corpus is non-empty");
    assert!(
        seeds.len() >= 30,
        "the corpus covers the documented examples, got {}",
        seeds.len()
    );
    for (name, bytes) in &seeds {
        assert!(
            bytes.starts_with(&SEED_MAGIC),
            "seed {name} carries the corpus magic"
        );
        let evidence =
            drive_seed(bytes).unwrap_or_else(|| panic!("seed {name} decoded nothing at all"));
        assert!(
            evidence.decoded_anything(),
            "seed {name} exercised nothing: {evidence:?}"
        );
    }
}

#[test]
fn m173_the_seed_helper_builds_the_corpus_shape() {
    let built = seed(0, b"{\"kind\":\"stats\"}");
    assert_eq!(&built[..4], &SEED_MAGIC, "the magic leads");
    assert_eq!(built[4], 0, "the mode byte follows");
    assert_eq!(&built[5..], b"{\"kind\":\"stats\"}", "the payload follows");
}

#[test]
fn m173_a_valid_frame_and_control_round_trip() {
    let payload = b"{\"kind\":\"subscribe\",\"tiers\":[\"frames\"]}";
    let mut buffer = masked_text(payload);
    let frame = parse_client_frame(&mut buffer)
        .expect("the complete frame parses")
        .expect("the frame is complete");
    assert!(buffer.is_empty(), "the frame drains its bytes");
    let ClientFrame::Text(text) = frame else {
        panic!("a text frame decodes as text");
    };
    assert_eq!(text.as_bytes(), payload, "the mask decodes verbatim");

    let message: ClientMessage = serde_json::from_str(&text).expect("the control parses");
    assert!(message.finite_asks().is_ok(), "the ask is finite");
    let encoded = serde_json::to_string(&message).expect("the control re-encodes");
    let reparsed: ClientMessage = serde_json::from_str(&encoded).expect("the encoding parses");
    assert_eq!(reparsed, message, "the round-trip is equivalent: {encoded}");
}

#[test]
fn m173_oversized_length_prefixes_are_refused_before_allocating() {
    // The 64-bit length form declares a length above the cap. The buffer is
    // exactly a header: no payload bytes exist, so any allocation would be
    // the refusal's own doing, never the input's.
    let mut buffer = vec![0x82_u8, 0xFF];
    buffer.extend_from_slice(&(u64::MAX).to_be_bytes());
    buffer.extend_from_slice(&[0, 0, 0, 0]);
    let before = buffer.clone();
    let error = parse_client_frame(&mut buffer).expect_err("the giant length is refused");
    assert_eq!(error.kind(), std::io::ErrorKind::InvalidData);
    let message = error.to_string();
    assert!(
        message.contains("above the") && message.contains("payload cap"),
        "the refusal names the cap: {message}"
    );
    assert_eq!(buffer, before, "a refusal drains nothing");

    // Exactly one byte past the documented cap is refused too.
    let mut buffer = vec![0x82_u8, 0xFF];
    buffer.extend_from_slice(&u64::try_from(MAX_CLIENT_PAYLOAD + 1).unwrap().to_be_bytes());
    buffer.extend_from_slice(&[0, 0, 0, 0]);
    parse_client_frame(&mut buffer).expect_err("one past the cap is refused");
}

#[test]
fn m173_the_feed_cap_refuses_without_growing_the_buffer() {
    // Fill to the documented bound, then one byte more is refused and the
    // buffer stays at the bound.
    let mut buffer = vec![0_u8; MAX_CLIENT_FRAME];
    let error = feed_client_bytes(&mut buffer, &[0]).expect_err("one past the bound refuses");
    assert_eq!(error.kind(), std::io::ErrorKind::InvalidData);
    assert!(
        error.to_string().contains("cap"),
        "the refusal names the cap: {error}"
    );
    assert_eq!(buffer.len(), MAX_CLIENT_FRAME, "the buffer did not grow");

    // A feed that would jump far past the bound allocates nothing either.
    let mut empty = Vec::new();
    let error = feed_client_bytes(&mut empty, &vec![0_u8; MAX_CLIENT_FRAME + 1])
        .expect_err("an oversized feed refuses");
    assert_eq!(error.kind(), std::io::ErrorKind::InvalidData);
    assert!(empty.is_empty(), "the refused feed left the buffer empty");
}

#[test]
fn m173_truncated_frames_are_incomplete_not_refusals() {
    // One header byte: not even a header.
    let mut buffer = vec![0x81_u8];
    assert!(
        parse_client_frame(&mut buffer)
            .expect("partial parses")
            .is_none(),
        "a lone byte is incomplete"
    );

    // A masked header whose payload has not arrived.
    let complete = masked_text(b"{\"kind\":\"bye\"}");
    let mut buffer = complete[..complete.len() - 3].to_vec();
    let before = buffer.clone();
    assert!(
        parse_client_frame(&mut buffer)
            .expect("partial parses")
            .is_none(),
        "a header with a short payload is incomplete"
    );
    assert_eq!(buffer, before, "an incomplete frame keeps its bytes");

    // The 64-bit length form with only four length bytes.
    let mut buffer = vec![0x82_u8, 0xFF, 0, 0, 0, 0];
    assert!(
        parse_client_frame(&mut buffer)
            .expect("partial parses")
            .is_none(),
        "a short extended length is incomplete"
    );
}

#[test]
fn m173_invalid_utf8_in_a_data_frame_is_a_named_refusal() {
    let mut buffer = masked_text(&[0xFF, 0xFE]);
    let error = parse_client_frame(&mut buffer).expect_err("invalid UTF-8 is refused");
    assert_eq!(error.kind(), std::io::ErrorKind::InvalidData);
    assert!(
        error.to_string().contains("UTF-8"),
        "the refusal names UTF-8: {error}"
    );
}

#[test]
fn m173_malformed_controls_each_name_their_refusal() {
    // (payload, the species the serde error must name)
    let cases: &[(&str, &str)] = &[
        (r#"{"kind":"nope"}"#, "unknown variant"),
        (
            r#"{"kind":"subscribe","tiers":["broadcast"]}"#,
            "unknown variant",
        ),
        (r#"{"kind":"hit_ask","point":null}"#, "invalid type"),
        (r#"{"kind":"hit_ask","point":[1.0]}"#, "invalid length"),
        (r#"{"kind":"replay","after":-1}"#, "invalid value"),
        (
            r#"{"kind":"path_ask","node":18446744073709551616}"#,
            "invalid type",
        ),
        (
            r#"{"kind":'#, "EOF"),
        (r#"not json at all"#,
            "expected value",
        ),
    ];
    for (payload, species) in cases {
        let error = serde_json::from_str::<ClientMessage>(payload)
            .expect_err("the malformed control is refused");
        let message = error.to_string();
        assert!(
            message.contains(species),
            "the refusal for {payload} names {species}: {message}"
        );
    }
}

#[test]
fn m173_non_finite_asks_are_refused_after_the_parse() {
    for payload in [
        r#"{"kind":"hit_ask","point":[1e39,0.0]}"#,
        r#"{"kind":"region_ask","rect":[0.0,0.0,1e39,1.0]}"#,
    ] {
        let message: ClientMessage = serde_json::from_str(payload).expect("it parses");
        let violation = message
            .finite_asks()
            .expect_err("the cast smuggled infinity");
        assert!(!violation.is_empty(), "the violation is named");
    }
    let finite: ClientMessage =
        serde_json::from_str(r#"{"kind":"hit_ask","point":[1.0,2.0]}"#).expect("it parses");
    assert!(finite.finite_asks().is_ok(), "a finite ask passes");
}
