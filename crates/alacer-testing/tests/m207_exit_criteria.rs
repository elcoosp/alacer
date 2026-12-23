#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]
//! M207 exit-criteria integration tests (§11.5, ADR-0279): Wayland depth.
//!
//! The four decisions (CSD/SSD, xdg activation, fractional scale, cursors)
//! are documented and tied to the code that implements them; the
//! compositor matrix is a human leg and must stay labelled.

use std::path::{Path, PathBuf};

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
fn the_four_decisions_are_recorded() {
    let doc = read("docs/production/wayland.md");
    for fragment in [
        "client-side decorations",
        "xdg activation",
        "wp_fractional_scale_v1",
        "CursorStyle",
        "M205",
        "M206",
        "M182",
    ] {
        assert!(doc.contains(fragment), "the record covers {fragment}");
    }
}

#[test]
fn the_matrix_is_labelled_unverified() {
    let doc = read("docs/production/wayland.md");
    assert!(doc.contains("UNVERIFIED"), "no Linux session exists here");
    assert!(doc.contains("[H]"), "the matrix is a human leg");
    for compositor in ["GNOME", "KDE", "sway"] {
        assert!(doc.contains(compositor), "the matrix names {compositor}");
    }
    assert!(
        !doc.contains("| GNOME (Mutter) | pass |"),
        "no cell claims a run"
    );
}

#[test]
fn the_decisions_point_at_real_code() {
    // CSD is the decorations default; the cursor table is the exhaustive switch.
    let platform = read("crates/alacer-platform/src/lib.rs");
    assert!(
        platform.contains("decorations: true"),
        "decorations default true"
    );
    assert!(
        platform.contains("fn cursor_icon_of"),
        "the cursor mapping exists"
    );
    let adr = read("docs/adr/ADR-0279-m207-scope.md");
    assert!(adr.contains("[H]"), "the ADR labels the live matrix");
}

#[test]
fn the_scope_adr_exists() {
    assert!(
        repo_root()
            .join("docs/adr/ADR-0279-m207-scope.md")
            .is_file()
    );
}
