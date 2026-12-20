#![no_main]

//! M173's fuzz target: the inspector's client frame and control parsers.
//!
//! The input bytes decode as one seed (`alacer_testing::inspect_wire`): a
//! JSON control payload, or a raw WebSocket stream parsed through the real
//! `alacer-inspect` entry points. Every path asserts the milestone's
//! invariants inside the shared driver: no panic, no allocation past the
//! payload cap, every malformed input a named refusal, and every valid
//! control a round-trip to an equivalent command.

use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    // `None` is an input without the corpus magic: uninteresting, not a
    // failure. Everything the driver does decode asserts its invariants.
    let _ = alacer_testing::inspect_wire::drive_seed(data);
});
