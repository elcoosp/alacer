#![no_main]

//! M179's fuzz target: the `.alc` replay parser.
//!
//! The input bytes are a candidate `.alc` payload driven through the real
//! `Recording::parse` / `to_json` / replay path. Every input must satisfy
//! the milestone's invariants (see `alacer_testing::alc_replay`): no
//! panic, an unknown version is the named refusal, and a valid recording
//! round-trips and replays deterministically. The corpus seeds are the
//! committed `.alc` fixtures plus the malformed and newer-version files the
//! format rules name.

use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    alacer_testing::alc_replay::drive_seed(data);
});
