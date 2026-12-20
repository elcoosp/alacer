#![no_main]

//! M160's fuzz target: the real `rsx!` reconcile path over a retained tree.
//!
//! The input bytes decode into a churn script of keyed view frames
//! (`alacer_testing::rsx_seed`). Every frame mounts, then patches through
//! `ViewRoot::update`; the target fails when the patched tree's a11y
//! snapshot diverges from a fresh mount of the same view, or when the
//! keyed ops fail to transform the old key list into the new one.

use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    if let Err(divergence) = alacer_testing::rsx_seed::drive_seed(data) {
        panic!("{divergence}");
    }
});
