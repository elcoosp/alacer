#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]
//! M171 exit criteria (§0, ADR-0183): the `journal_equivalence` fuzz target.
//!
//! The milestone's exit gate is a 60-second run with no crash (G14). That
//! run needs the nightly sanitizer toolchain and a wall clock, so the suite
//! proves what is checkable headlessly instead:
//!
//! - `fuzz/Cargo.toml` declares the `journal_equivalence` target over
//!   `fuzz_targets/journal_equivalence.rs`, the target drives the shared
//!   oracle (`alacer_testing::journal_equivalence::drive_software`) and the
//!   GPU leg is feature-gated on `gpu`;
//! - the seed corpus is non-empty, and every committed seed decodes to at
//!   least one op and drives the real software present path clean;
//! - the decoder is bounded: a huge input decodes to at most [`MAX_OPS`]
//!   ops and every primitive extent stays finite;
//! - a deterministic mutation sequence repaints partially (not only through
//!   the full fallback) over a genuinely stale framebuffer, and every
//!   damaged partial repaint is pixel-equal to the full render;
//! - the journal is retained: each step's scene is the next step's input.

use alacer_testing::journal_equivalence::{
    MAX_OPS, RepaintStats, VIEWPORT, drive_software, snapped_regions, steps, viewport_px,
};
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
    let directory = workspace_root().join("fuzz/corpus/journal_equivalence");
    let mut entries: Vec<(String, Vec<u8>)> = std::fs::read_dir(&directory)
        .unwrap_or_else(|error| panic!("corpus directory {}: {error}", directory.display()))
        .map(|entry| entry.expect("corpus entry reads"))
        .filter_map(|entry| {
            let name = entry.file_name().to_str()?.to_owned();
            if name.starts_with('.') {
                return None;
            }
            let bytes = std::fs::read(entry.path()).expect("corpus seed reads");
            Some((name, bytes))
        })
        .collect();
    entries.sort();
    entries
}

/// A twelve-op program, one per kind plus repeats, with every op on a
/// different slot so layers accumulate and churn.
fn deterministic_program() -> Vec<u8> {
    let kinds = [0_u8, 0, 2, 3, 5, 4, 6, 7, 1, 0, 3, 2];
    kinds
        .iter()
        .enumerate()
        .flat_map(|(index, kind)| {
            let slot = u8::try_from(index % 6).expect("slot fits a byte");
            [*kind, slot, 17, 29, 43, 61]
        })
        .collect()
}

/// Drives one program and asserts the oracle's sensitivity: the framebuffer
/// went stale, and the region path (not only the full fallback) repainted.
fn drive_sensitive(program: &[u8]) -> RepaintStats {
    let stats = drive_software(program).expect("partial repaint equals the full render");
    assert!(
        stats.stale_steps > 0,
        "the framebuffer really went stale at least once: a missed repaint would be visible"
    );
    assert!(
        stats.partial_steps > 0,
        "the region path ran at least once, not only the full fallback"
    );
    assert!(stats.damaged_steps > 0, "the program named damage");
    stats
}

#[test]
fn m171_the_fuzz_crate_declares_the_journal_equivalence_target() {
    let manifest = read_workspace_file("fuzz/Cargo.toml");
    assert!(
        manifest.contains("cargo-fuzz = true"),
        "the crate opts into cargo-fuzz"
    );
    assert!(
        manifest.contains("name = \"journal_equivalence\""),
        "the target is declared"
    );
    assert!(
        manifest.contains("path = \"fuzz_targets/journal_equivalence.rs\""),
        "the target points at its source"
    );
    assert!(
        manifest.contains("default = [\"gpu\"]"),
        "the GPU leg is on by default so the 60-second run drives both present paths"
    );
    let target = read_workspace_file("fuzz/fuzz_targets/journal_equivalence.rs");
    assert!(
        target.contains("alacer_testing::journal_equivalence::drive_software"),
        "the target drives the shared oracle"
    );
    assert!(
        target.contains("HeadlessRenderer"),
        "the target drives the wgpu_headless present path"
    );
    assert!(
        target.contains("#[cfg(feature = \"gpu\")]"),
        "the GPU leg is feature-gated"
    );
    assert!(
        target.contains("GPU leg skipped"),
        "a host with no adapter skips the GPU leg with the reason printed"
    );
}

#[test]
fn m171_the_seed_corpus_is_non_empty_and_every_seed_drives_clean() {
    let seeds = corpus_seeds();
    assert!(!seeds.is_empty(), "the seed corpus is non-empty");
    for (name, bytes) in seeds {
        let stats =
            drive_software(&bytes).unwrap_or_else(|divergence| panic!("seed {name}: {divergence}"));
        assert!(
            stats.steps > 0,
            "seed {name} decodes to at least one op ({} bytes)",
            bytes.len()
        );
    }
}

#[test]
fn m171_the_decoder_is_bounded_and_finite() {
    let huge = vec![0xA5_u8; 4_096];
    assert_eq!(
        steps(&huge).len(),
        MAX_OPS,
        "the op count is capped however long the input is"
    );
    assert!(steps(&[]).is_empty(), "empty input is an empty program");
    for step in steps(&huge) {
        for primitive in step.after.primitives.iter().chain(&step.before.primitives) {
            let extent = alacer_core::scene::primitive_extent(primitive);
            assert!(
                alacer_core::geom::rect_is_finite(extent),
                "coordinates are clamped finite: {extent:?}"
            );
        }
    }
}

#[test]
fn m171_a_deterministic_mutation_sequence_is_partial_equal_full_on_software() {
    let program = deterministic_program();
    let stats = drive_sensitive(&program);
    assert_eq!(stats.steps, 12, "one repaint per decoded op");
}

#[test]
fn m171_the_seed_corpus_programs_are_partial_equal_full() {
    for (name, bytes) in corpus_seeds() {
        if bytes.len() < 12 {
            continue;
        }
        let stats =
            drive_software(&bytes).unwrap_or_else(|divergence| panic!("seed {name}: {divergence}"));
        assert!(stats.steps >= 2, "seed {name} carries a sequence");
    }
}

#[test]
fn m171_the_journal_is_retained_across_steps() {
    let steps = steps(&deterministic_program());
    assert!(steps.len() > 1);
    for pair in steps.windows(2) {
        assert_eq!(
            pair[0].after, pair[1].before,
            "each step's snapshot is the next step's retained input, not a rebuild"
        );
    }
}

#[test]
fn m171_snapped_regions_are_whole_pixels_inside_the_viewport() {
    let (width, height) = viewport_px();
    assert_eq!(
        (
            f32::from(u16::try_from(width).unwrap()),
            f32::from(u16::try_from(height).unwrap())
        ),
        (VIEWPORT.width, VIEWPORT.height),
        "the pixel viewport is the fuzz viewport"
    );
    for step in steps(&deterministic_program()) {
        for region in snapped_regions(&step.damage) {
            assert!(region.x1 <= width && region.y1 <= height);
            assert!(region.x0 < region.x1 && region.y0 < region.y1);
        }
    }
}
