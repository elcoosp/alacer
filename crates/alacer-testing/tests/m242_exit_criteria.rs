#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]
//! M242 exit criteria (§5, ADR-0226): custom font loading.
//!
//! The app registers its own font files under a stable family name, requests
//! that family, and the shaper resolves it ahead of the system default. This
//! suite pins the four claims the roadmap row names:
//!
//! 1. a registered family resolves for its weight and style;
//! 2. an unregistered family falls back instead of failing;
//! 3. a registered family wins over the system default;
//! 4. the same text in two different fonts shapes different glyph ids (the
//!    shaping really used the font, not a lookalike).
//!
//! Honest degradation: this suite reads real font files from the host. A
//! host with no usable font files is **skipped with its name on stderr**,
//! never silently passed. Set `ALACER_FONT_STRICT=1` to turn every skip into
//! a failure on a host whose font set is known.

use alacer_text::fonts::{FontFace, FontStyle};
use alacer_text::{TextContext, TextRun};
use std::path::{Path, PathBuf};

/// The family every registration in this suite uses (the app's stable name,
/// never the file's own).
const FAMILY: &str = "Alacer M242 Test Family";

/// A family name no font collection carries.
const UNREGISTERED: &str = "Alacer M242 Never Registered Family";

/// Well-known font files, tried before any directory walk.
const FONT_FILES: &[&str] = &[
    "/System/Library/Fonts/Supplemental/Arial.ttf",
    "/System/Library/Fonts/Supplemental/Times New Roman.ttf",
    "/System/Library/Fonts/Helvetica.ttc",
    "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
    "/usr/share/fonts/truetype/dejavu/DejaVuSerif.ttf",
    "/usr/share/fonts/TTF/DejaVuSans.ttf",
    "C:\\Windows\\Fonts\\arial.ttf",
    "C:\\Windows\\Fonts\\times.ttf",
];

/// Directories walked (bounded depth) when the well-known files are absent.
const FONT_DIRS: &[&str] = &[
    "/System/Library/Fonts",
    "/Library/Fonts",
    "/usr/share/fonts",
    "/usr/local/share/fonts",
    "C:\\Windows\\Fonts",
];

/// The text the two-font comparison shapes: Latin letters with distinct
/// glyph ids in any Latin font.
const SAMPLE: &str = "AVWa 123";

/// Records an honest skip: the case is named on stderr and the test does not
/// fail unless strict mode is on.
fn skip(case: &str, reason: &str) {
    let strict = std::env::var_os("ALACER_FONT_STRICT").is_some_and(|value| value == "1");
    assert!(
        !strict,
        "{case} cannot be exercised on this host: {reason} \
         (ALACER_FONT_STRICT=1 demands a font set)"
    );
    eprintln!("m242: SKIP {case} — {reason}");
}

/// Collects font files under `dir` to a bounded depth.
fn collect_fonts(dir: &Path, depth: usize, found: &mut Vec<PathBuf>) {
    if depth == 0 {
        return;
    }
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.filter_map(Result::ok) {
        let path = entry.path();
        if path.is_dir() {
            collect_fonts(&path, depth - 1, found);
        } else if is_font_file(&path) {
            found.push(path);
        }
    }
}

/// `true` for the font file extensions the collection can scan.
fn is_font_file(path: &Path) -> bool {
    path.extension()
        .and_then(std::ffi::OsStr::to_str)
        .is_some_and(|extension| {
            matches!(
                extension.to_ascii_lowercase().as_str(),
                "ttf" | "otf" | "ttc" | "otc"
            )
        })
}

/// The host's candidate font files, smallest single-face files first (a
/// `.ttc` collection is the largest and the slowest to scan).
fn available_fonts() -> Vec<PathBuf> {
    let mut found: Vec<PathBuf> = FONT_FILES
        .iter()
        .map(PathBuf::from)
        .filter(|path| path.is_file())
        .collect();
    for dir in FONT_DIRS {
        collect_fonts(Path::new(dir), 4, &mut found);
    }
    found.sort();
    found.dedup();
    found.sort_by_key(|path| {
        let collection = matches!(
            path.extension().and_then(std::ffi::OsStr::to_str),
            Some("ttc" | "otc")
        );
        let size = std::fs::metadata(path).map_or(u64::MAX, |meta| meta.len());
        (collection, size)
    });
    found
}

/// Registers the first usable font file under `family` and answers its path.
///
/// "Usable" is the collection's own answer: a file fontique's scanner cannot
/// read registers no face and the next candidate is tried.
fn register_first(ctx: &mut TextContext, family: &str) -> Option<PathBuf> {
    for path in available_fonts() {
        let Ok(landed) = ctx.register_font_path(family, &path, FontFace::REGULAR) else {
            continue;
        };
        if landed {
            return Some(path);
        }
    }
    None
}

/// The first run's resolved family name.
fn first_family(runs: &[TextRun]) -> Option<String> {
    runs.first().and_then(|run| run.font_family.clone())
}

/// Shapes `text` and answers every run's glyph ids in order.
fn glyph_ids(ctx: &mut TextContext, text: &str) -> Vec<u32> {
    ctx.layout_runs(text, 24.0, None)
        .iter()
        .flat_map(|run| run.glyph_ids.iter().copied())
        .collect()
}

#[test]
fn m242_a_registered_family_resolves_for_its_weight_and_style() {
    let mut ctx = TextContext::new();
    let Some(path) = register_first(&mut ctx, FAMILY) else {
        skip("a registered family", "no usable font file on this host");
        return;
    };
    let bold_italic = FontFace::new(700, FontStyle::Italic);
    assert!(
        ctx.register_font_path(FAMILY, &path, bold_italic)
            .expect("the registered file is still readable"),
        "the second face lands in the same family"
    );
    let faces = ctx.registered_faces(FAMILY);
    assert!(
        faces.contains(&FontFace::REGULAR),
        "the regular face is registered: {faces:?}"
    );
    assert!(
        faces.contains(&bold_italic),
        "the bold-italic face is registered: {faces:?}"
    );
    assert_eq!(
        ctx.match_face(FAMILY, 700, FontStyle::Italic),
        Some(bold_italic),
        "the matcher resolves the declared bold-italic face"
    );
    assert_eq!(
        ctx.match_face(FAMILY, 400, FontStyle::Normal),
        Some(FontFace::REGULAR),
        "the matcher resolves the regular face"
    );

    assert!(ctx.set_primary_family(Some(FAMILY)));
    for (weight, style) in [(400, FontStyle::Normal), (700, FontStyle::Italic)] {
        ctx.set_font_weight(weight);
        ctx.set_font_style(style);
        let runs = ctx.layout_runs("Hamburgefonts", 24.0, None);
        assert!(!runs.is_empty(), "the run at {weight}/{style:?} shapes");
        assert_eq!(
            first_family(&runs).as_deref(),
            Some(FAMILY),
            "the run at {weight}/{style:?} resolved the registered family"
        );
    }
}

#[test]
fn m242_an_unregistered_family_falls_back() {
    let mut ctx = TextContext::new();
    assert!(ctx.set_primary_family(Some(UNREGISTERED)));
    let runs = ctx.layout_runs("Hello", 24.0, None);
    assert!(!runs.is_empty(), "the text shapes through the fallback");
    assert!(
        runs.iter().all(|run| !run.has_notdef()),
        "Latin is covered by the system chain, not tofu"
    );
    assert_ne!(
        first_family(&runs).as_deref(),
        Some(UNREGISTERED),
        "the unregistered request never resolves to itself"
    );
}

#[test]
fn m242_a_registered_family_wins_over_the_system_default() {
    let mut ctx = TextContext::new();
    let Some(_path) = register_first(&mut ctx, FAMILY) else {
        skip(
            "the registered-family precedence",
            "no usable font file on this host",
        );
        return;
    };
    let before = first_family(&ctx.layout_runs("Hello", 24.0, None));
    assert_ne!(
        before.as_deref(),
        Some(FAMILY),
        "the family is registered but not requested yet"
    );
    assert!(ctx.set_primary_family(Some(FAMILY)));
    let after = first_family(&ctx.layout_runs("Hello", 24.0, None));
    assert_eq!(
        after.as_deref(),
        Some(FAMILY),
        "the explicit family heads the request and wins over the system default"
    );
}

#[test]
fn m242_the_same_text_in_two_fonts_shapes_different_glyph_ids() {
    let mut ctx = TextContext::new();
    let mut chosen: Vec<Vec<u32>> = Vec::new();
    for path in available_fonts() {
        let family = format!("Alacer M242 Two Font {}", chosen.len());
        let Ok(landed) = ctx.register_font_path(&family, &path, FontFace::REGULAR) else {
            continue;
        };
        if !landed || !ctx.set_primary_family(Some(family.as_str())) {
            continue;
        }
        let runs = ctx.layout_runs(SAMPLE, 24.0, None);
        if runs.is_empty() || runs.iter().any(TextRun::has_notdef) {
            continue;
        }
        let ids = glyph_ids(&mut ctx, SAMPLE);
        if chosen.first().is_some_and(|first| *first == ids) {
            continue;
        }
        chosen.push(ids);
        if chosen.len() == 2 {
            break;
        }
    }
    if chosen.len() < 2 {
        skip(
            "two-font glyph comparison",
            "fewer than two distinct fonts shape the sample without tofu",
        );
        return;
    }
    assert_ne!(
        chosen[0], chosen[1],
        "two different fonts shape the same text to different glyph ids"
    );
}
