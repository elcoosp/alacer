#![no_main]

//! M171's fuzz target: the scene journal's damaged partial repaint against a
//! full render of the same scene, on every present path that works
//! headlessly.
//!
//! The input bytes decode into a bounded sequence of journal mutations
//! (`alacer_testing::journal_equivalence`): add, remove, restyle, transform,
//! re-clip, and reorder retained node layers, plus one combined
//! transform-and-opacity op. After every step the damage is the union of the
//! touched layer's old and new primitive extents, merged by the real damage
//! model, and the repaint of exactly those regions must be pixel-equal to a
//! full render of the same snapshot:
//!
//! - the **software** present path always runs (`SoftwareRenderer`'s scissored
//!   redraw onto a persistent framebuffer, versus `SoftwareRenderer::render`);
//! - the **`wgpu_headless`** present path runs when the `gpu` feature is on:
//!   the GPU has no scissored present (it clears and redraws the whole
//!   target), so its oracle is the damage's coverage proof — every pixel
//!   outside the damage regions is byte-identical between the previous and
//!   the new GPU frame. A host with no headless adapter skips the GPU leg
//!   with the reason printed; it never fakes a pass.

use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    if let Err(divergence) = alacer_testing::journal_equivalence::drive_software(data) {
        panic!("software present path: {divergence}");
    }
    #[cfg(feature = "gpu")]
    gpu::drive(data);
});

#[cfg(feature = "gpu")]
mod gpu {
    //! The `wgpu_headless` leg: the same decoded program, rendered by the
    //! GPU, with the damage required to cover every changed pixel.

    use alacer_platform::BackendError;
    use alacer_platform::wgpu_headless::HeadlessRenderer;
    use alacer_testing::FuzzGlyphs;
    use alacer_testing::journal_equivalence::{snapped_regions, steps, viewport_px};

    /// Renders every step on the GPU and demands that the damage covers
    /// every changed pixel: outside the snapped damage regions, the
    /// previous frame and the new frame are byte-identical.
    pub fn drive(data: &[u8]) {
        let (width, height) = viewport_px();
        let mut renderer = match HeadlessRenderer::new(width, height) {
            Ok(renderer) => renderer,
            Err(BackendError::NoAdapter) => {
                eprintln!(
                    "journal_equivalence: GPU leg skipped: no headless wgpu adapter on this host \
                     (the software leg still ran)"
                );
                return;
            }
            Err(error) => panic!("headless wgpu renderer setup failed: {error}"),
        };
        let steps = steps(data);
        let Some(first) = steps.first() else {
            return;
        };
        let mut glyphs = FuzzGlyphs::new();
        let mut previous = renderer
            .render(&first.before, &mut glyphs)
            .expect("the headless readback delivers the initial frame");
        let row = usize::try_from(width).expect("the viewport width fits a usize");
        let rows = usize::try_from(height).expect("the viewport height fits a usize");
        for (index, step) in steps.iter().enumerate() {
            let current = renderer
                .render(&step.after, &mut glyphs)
                .expect("the headless readback delivers the frame");
            let regions = snapped_regions(&step.damage);
            let previous_bytes = previous.data();
            let current_bytes = current.data();
            let mut outside = 0_usize;
            let mut first_at = None;
            for y in 0..rows {
                for x in 0..row {
                    if regions.iter().any(|region| {
                        region.contains(
                            u32::try_from(x).expect("x fits u32"),
                            u32::try_from(y).expect("y fits u32"),
                        )
                    }) {
                        continue;
                    }
                    let offset = (y * row + x) * 4;
                    if previous_bytes[offset..offset + 4] != current_bytes[offset..offset + 4] {
                        outside += 1;
                        first_at.get_or_insert((x, y));
                    }
                }
            }
            assert!(
                outside == 0,
                "step {index}: {outside} pixels changed outside the damage (first at {first_at:?}); \
                 the damage under-covers the GPU present"
            );
            previous = current;
        }
    }
}
