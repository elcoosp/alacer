#![no_main]

//! M160's fuzz target, hardened by M174 (ADR-0184): the real `rsx!`
//! reconcile path over a retained tree.
//!
//! The input bytes decode into a bounded churn script of randomly nested
//! keyed view frames (`alacer_testing::rsx_seed`). Every accepted frame
//! patches through `ViewRoot::update`; the target fails when the patched
//! tree's a11y snapshot diverges from a fresh mount of the same view, when
//! the keyed sibling order differs, or when the keyed ops fail to transform
//! the old key list into the new one at any nested level. A frame with a
//! repeated key is the keyed contract's documented refusal: the oracle
//! names it (never silently dropping it, never reaching the debug
//! assertion) and keeps the last accepted tree.

use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    if let Err(divergence) = alacer_testing::rsx_seed::drive_seed(data) {
        panic!("{divergence}");
    }
});
