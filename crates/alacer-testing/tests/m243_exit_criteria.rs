#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]
//! M243 exit-criteria integration tests (§11.5, ADR-0280): complex scripts
//! and the color-emoji gap.
//!
//! The shaping half is real and tested here: Arabic letters take their
//! joined forms, an Indic cluster shapes into several glyphs, and a ZWJ
//! emoji sequence stays one covered run. The color-ink half (COLR/CBDT
//! emoji painted in color) needs the glyph bitmap to carry RGBA end to end;
//! it is recorded as blocked, and this suite pins the record to the code.

use std::path::{Path, PathBuf};

use alacer_text::TextContext;

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .expect("the workspace root is reachable from the testing crate")
}

fn read(rel: &str) -> String {
    let path = repo_root().join(rel);
    std::fs::read_to_string(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()))
}

#[test]
fn arabic_letters_take_their_joined_forms() {
    let mut ctx = TextContext::new();
    let isolated = ctx.layout_runs("ا", 24.0, None);
    let joined = ctx.layout_runs("با", 24.0, None);
    if isolated
        .iter()
        .chain(joined.iter())
        .any(|run| run.has_notdef())
    {
        eprintln!("skip: no Arabic-covering font on this host");
        return;
    }
    let last = |runs: &[alacer_text::TextRun]| runs.iter().flat_map(|r| r.glyph_ids.clone()).last();
    let iso = last(&isolated).expect("the isolated alef shaped");
    let fin = last(&joined).expect("the joined alef shaped");
    assert_ne!(
        iso, fin,
        "the alef's glyph id changes when it joins the beh (contextual shaping)"
    );
}

#[test]
fn an_indic_cluster_shapes_into_its_glyphs() {
    let mut ctx = TextContext::new();
    let runs = ctx.layout_runs("क्षि", 24.0, None);
    if runs.iter().any(|run| run.has_notdef()) {
        eprintln!("skip: no Devanagari-covering font on this host");
        return;
    }
    let glyphs: usize = runs.iter().map(|run| run.glyph_ids.len()).sum();
    assert!(
        glyphs >= 2,
        "ka+virama+ssa+i-matra reorders and decomposes into several glyphs, got {glyphs}"
    );
}

#[test]
fn a_zwj_emoji_sequence_is_one_covered_run() {
    let mut ctx = TextContext::new();
    let family = "👨‍👩‍👧‍👦";
    if ctx
        .covering_family(family.chars().next().unwrap_or_default())
        .is_none()
    {
        eprintln!("skip: no emoji-covering font on this host");
        return;
    }
    let runs = ctx.layout_runs(family, 24.0, None);
    assert_eq!(runs.len(), 1, "the ZWJ sequence stays one run");
    assert!(!runs[0].has_notdef(), "the emoji font covers it");
}

#[test]
fn the_color_ink_gap_is_recorded_and_matches_the_code() {
    let record = read("docs/production/color-emoji.md");
    for fragment in ["COLR", "CBDT", "blocked", "RGBA", "UNVERIFIED"] {
        assert!(record.contains(fragment), "the record names {fragment}");
    }
    let raster = read("crates/alacer-text/src/raster.rs");
    assert!(
        raster.contains("scale_outline"),
        "the outline path is still the only ink: the record matches the code"
    );
    let adr = repo_root().join("docs/adr/ADR-0280-m243-scope.md");
    assert!(adr.is_file(), "M243's scope ADR is committed");
}
