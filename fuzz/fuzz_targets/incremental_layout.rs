#![no_main]

//! M170's fuzz target: incremental dirty propagation against a full rebuild.
//!
//! The input bytes decode into a bounded program of layout mutations
//! (`alacer_testing::incremental_layout`): insert, remove and reorder
//! children, restyle, rewrite text, resize the viewport. Each step is applied
//! to a mounted persistent tree through the real `LayoutHost`, and the
//! resulting absolute boxes are compared with a fresh arena and engine that
//! rebuild the same logical tree. The shared decoder and oracle live in
//! `alacer_testing::incremental_layout`, so this target and the M170
//! exit-criteria suite drive exactly the same invariant.

use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    if let Err(divergence) = alacer_testing::incremental_layout::drive_bytes(data) {
        panic!("{divergence}");
    }
});
