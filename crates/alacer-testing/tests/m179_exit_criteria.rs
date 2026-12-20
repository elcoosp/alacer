#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]
//! The M179 exit criteria, as executable spec (roadmap §5, row M179;
//! ADR-0180): record/replay hardening.
//!
//! - **The version is explicit and round-trips** — the header's `schema`
//!   field is written, read back, and is the format's only version.
//! - **A newer version is refused by name** — before its steps parse, with
//!   `RecordingRefusal::UnsupportedSchema` on an `Unsupported` error; never
//!   a silent misparse, never a panic.
//! - **The replay-parser fuzz corpus round-trips** — every committed seed
//!   either parses and re-encodes exactly, or is refused for the reason it
//!   was seeded for; the target is registered.
//! - **The bug-report workflow doc exists and is linked.**

use alacer_testing::{RECORDING_SCHEMA, Recording, RecordingRefusal, Step};
use std::path::PathBuf;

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

/// The header's declared schema, read independently of the parser under
/// test (so a refusal cannot be excused by the parser's own answer).
fn declared_schema(text: &str) -> Option<u64> {
    serde_json::from_str::<serde_json::Value>(text)
        .ok()
        .and_then(|value| value.get("schema").and_then(serde_json::Value::as_u64))
}

#[test]
fn the_version_field_is_written_and_read() {
    let mut recording = Recording::new((320.0, 240.0));
    recording.push(Step::PressKey {
        key: "tab".to_string(),
    });

    let json = recording.to_json().expect("the .alc payload serializes");
    assert!(
        json.contains(&format!(r#""schema": {RECORDING_SCHEMA}"#)),
        "the header carries the version: {json}"
    );
    let parsed = Recording::parse(&json).expect("the payload parses");
    assert_eq!(parsed.schema, RECORDING_SCHEMA);
    assert_eq!(parsed, recording, "the payload round-trips exactly");

    // The file path writes and reads the same header.
    let path = std::env::temp_dir().join("alacer_m179_version.alc");
    recording.save(&path).expect("save");
    let loaded = Recording::load(&path).expect("load");
    let _ = std::fs::remove_file(&path);
    assert_eq!(loaded.schema, RECORDING_SCHEMA);
    assert_eq!(loaded, recording);
}

#[test]
fn a_newer_version_is_refused_by_name_before_its_steps_parse() {
    // The step vocabulary is deliberately one this reader has never heard
    // of: a version-first reader refuses on the header, a parse-first
    // reader would call it malformed (the misdiagnosis this hardens).
    let newer = r#"{
        "schema": 2,
        "viewport": [320.0, 240.0],
        "created_unix": 0,
        "steps": [{ "kind": "hover", "name": "not a v1 step" }]
    }"#;

    let error = Recording::parse(newer).expect_err("a newer schema refuses");
    assert_eq!(
        error.kind(),
        std::io::ErrorKind::Unsupported,
        "the refusal is the Unsupported kind: {error}"
    );
    let refusal = error
        .get_ref()
        .and_then(|cause| cause.downcast_ref::<RecordingRefusal>());
    assert_eq!(
        refusal,
        Some(&RecordingRefusal::UnsupportedSchema {
            found: 2,
            supported: RECORDING_SCHEMA,
        }),
        "the refusal is the named variant carrying both versions"
    );
    assert!(
        error.to_string().contains("unsupported recording schema 2"),
        "the message names the version: {error}"
    );

    // The same refusal through the file door.
    let path = std::env::temp_dir().join("alacer_m179_newer.alc");
    std::fs::write(&path, newer).expect("write");
    let error = Recording::load(&path).expect_err("a newer file refuses");
    let _ = std::fs::remove_file(&path);
    assert_eq!(error.kind(), std::io::ErrorKind::Unsupported);

    // An older/unknown version is refused the same way (no migration yet).
    let older = newer.replace(r#""schema": 2"#, r#""schema": 0"#);
    let error = Recording::parse(&older).expect_err("an unknown schema refuses");
    assert_eq!(error.kind(), std::io::ErrorKind::Unsupported);
}

#[test]
fn a_non_finite_number_is_refused_not_silently_misread() {
    // An overflowing f32 literal parses as an infinity, and an infinity
    // serializes as `null` — accepting it would hand back a recording that
    // can never be parsed again. The value rule refuses it at the door.
    let payload = r#"{
        "schema": 1,
        "viewport": [1e40, 240.0],
        "created_unix": 0,
        "steps": []
    }"#;
    let error = Recording::parse(payload).expect_err("a non-finite viewport refuses");
    assert_eq!(error.kind(), std::io::ErrorKind::InvalidData);
    let refusal = error
        .get_ref()
        .and_then(|cause| cause.downcast_ref::<RecordingRefusal>());
    assert_eq!(
        refusal,
        Some(&RecordingRefusal::NonFiniteFloat { field: "viewport" })
    );
    assert!(
        error.to_string().contains("non-finite number"),
        "the message names the rule: {error}"
    );

    // The step coordinates carry the same rule.
    let payload = r#"{
        "schema": 1,
        "viewport": [320.0, 240.0],
        "created_unix": 0,
        "steps": [{ "kind": "click", "position": [1e40, 0.0] }]
    }"#;
    let error = Recording::parse(payload).expect_err("a non-finite click refuses");
    assert_eq!(
        error
            .get_ref()
            .and_then(|cause| cause.downcast_ref::<RecordingRefusal>()),
        Some(&RecordingRefusal::NonFiniteFloat {
            field: "click position"
        })
    );
}

#[test]
fn the_fuzz_seed_corpus_round_trips() {
    let corpus = workspace_root().join("fuzz/corpus/alc_replay");
    let mut seeds: Vec<PathBuf> = std::fs::read_dir(&corpus)
        .expect("the alc_replay corpus exists")
        .map(|entry| entry.expect("a corpus entry").path())
        .collect();
    seeds.sort();
    assert!(
        seeds.len() >= 7,
        "the corpus carries the fixture, empty, newer, unknown-step, malformed, coordinate and non-finite seeds: {seeds:?}"
    );

    let mut valid = 0_usize;
    let mut refused = 0_usize;
    for seed in &seeds {
        let text = std::fs::read_to_string(seed)
            .unwrap_or_else(|error| panic!("seed {} unreadable: {error}", seed.display()));
        let declared = declared_schema(&text);
        match Recording::parse(&text) {
            Ok(recording) => {
                assert_eq!(recording.schema, RECORDING_SCHEMA);
                let reencoded = recording.to_json().expect("re-encodes");
                let reparsed = Recording::parse(&reencoded).expect("re-parses");
                assert_eq!(
                    recording,
                    reparsed,
                    "seed {} does not round-trip",
                    seed.display()
                );
                valid += 1;
            }
            Err(error) => {
                match declared {
                    Some(schema) if schema != u64::from(RECORDING_SCHEMA) => {
                        assert_eq!(
                            error.kind(),
                            std::io::ErrorKind::Unsupported,
                            "seed {} declares schema {schema} and must be refused by version: {error}",
                            seed.display()
                        );
                        assert!(
                            error
                                .get_ref()
                                .and_then(|cause| cause.downcast_ref::<RecordingRefusal>())
                                .is_some_and(|refusal| matches!(
                                    refusal,
                                    RecordingRefusal::UnsupportedSchema { .. }
                                )),
                            "seed {} carries the named refusal",
                            seed.display()
                        );
                    }
                    _ => {
                        // Malformed text or the format's value rule: a
                        // refusal with a cause, never a silent parse.
                        assert!(
                            matches!(
                                error.kind(),
                                std::io::ErrorKind::Other | std::io::ErrorKind::InvalidData
                            ),
                            "seed {} refuses honestly: {error}",
                            seed.display()
                        );
                    }
                }
                refused += 1;
            }
        }
    }
    assert!(valid >= 3, "valid seeds round-trip (got {valid})");
    assert!(refused >= 2, "refused seeds refuse (got {refused})");

    // The target is registered beside the corpus it reads.
    let manifest = read_workspace_file("fuzz/Cargo.toml");
    assert!(
        manifest.contains(r#"name = "alc_replay""#)
            && manifest.contains("fuzz_targets/alc_replay.rs"),
        "the alc_replay target is registered"
    );
    assert!(
        workspace_root()
            .join("fuzz/fuzz_targets/alc_replay.rs")
            .exists()
    );
}

#[test]
fn the_bug_report_workflow_doc_exists_and_is_linked() {
    let doc = workspace_root().join("docs/production/bug-report-as-test.md");
    let text = std::fs::read_to_string(&doc).expect("the workflow doc exists");
    assert!(
        text.contains(".alc") && text.contains("Recording") && text.contains("replay"),
        "the doc is the workflow, not a stub"
    );

    let adr = read_workspace_file("docs/adr/ADR-0180-m179-scope.md");
    assert!(
        adr.contains("bug-report-as-test.md"),
        "the scope ADR links the workflow doc"
    );
    let recording = read_workspace_file("crates/alacer-testing/src/recording.rs");
    assert!(
        recording.contains("bug-report-as-test.md"),
        "the format's module docs link the workflow"
    );
}
