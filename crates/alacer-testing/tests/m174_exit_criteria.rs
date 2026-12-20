#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]
//! M174 exit criteria (§0, ADR-0184): `rsx_reconcile` hardened.
//!
//! The milestone's exit gate is a 60-second fuzz run with no crash (G14).
//! That run needs the nightly sanitizer toolchain and a wall clock, so the
//! suite proves what is checkable headlessly:
//!
//! - the `rsx_reconcile` target is still declared and still drives the
//!   shared oracle;
//! - the seed corpus is non-empty and every committed seed drives;
//! - the decoder stays bounded on adversarial long input;
//! - empty and one-element keyed lists reconcile exactly;
//! - a deterministic set of adversarial trees (duplicate keys, nested keyed
//!   children, reorders, element swaps, text changes, inserts and removes)
//!   either reconciles to a fresh rebuild or is refused by name.

use alacer_testing::rsx_seed::{
    ChurnScript, MAX_FRAMES, SEED_MAGIC, check_frame, drive_frames, drive_seed,
};
use alacer_view::{ViewNode, apply, reconcile};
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

/// A keyed leaf element.
fn leaf(key: u64, text: &str) -> ViewNode {
    ViewNode::element("label").key(key).prop("text", text)
}

/// A keyed container element with children.
fn row(key: u64, children: Vec<ViewNode>) -> ViewNode {
    let mut node = ViewNode::element("row")
        .key(key)
        .prop("text", format!("row {key}"));
    for child in children {
        node = node.child(child);
    }
    node
}

/// The frame root: a `column` over the given keyed children.
fn frame(children: Vec<ViewNode>) -> ViewNode {
    let mut root = ViewNode::element("column");
    for child in children {
        root = root.child(child);
    }
    root
}

#[test]
fn m174_the_rsx_reconcile_target_is_declared() {
    let manifest = read_workspace_file("fuzz/Cargo.toml");
    assert!(
        manifest.contains("name = \"rsx_reconcile\""),
        "the hardened target keeps its name"
    );
    assert!(
        manifest.contains("path = \"fuzz_targets/rsx_reconcile.rs\""),
        "the target builds the declared source"
    );
    let target = read_workspace_file("fuzz/fuzz_targets/rsx_reconcile.rs");
    assert!(
        target.contains("drive_seed"),
        "the target drives the shared seed oracle"
    );
}

#[test]
fn m174_the_seed_corpus_is_non_empty_and_drives() {
    let directory = workspace_root().join("fuzz/corpus/rsx_reconcile");
    let seeds: Vec<PathBuf> = std::fs::read_dir(&directory)
        .unwrap_or_else(|error| panic!("corpus directory {}: {error}", directory.display()))
        .map(|entry| entry.expect("corpus entry reads").path())
        .filter(|path| {
            path.file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| !name.starts_with('.'))
        })
        .collect();
    assert!(!seeds.is_empty(), "the seed corpus is non-empty");
    for seed in seeds {
        let bytes = std::fs::read(&seed)
            .unwrap_or_else(|error| panic!("seed {} unreadable: {error}", seed.display()));
        let evidence = drive_seed(&bytes)
            .unwrap_or_else(|divergence| panic!("seed {} diverged: {divergence}", seed.display()))
            .unwrap_or_else(|| panic!("seed {} carries no ARX1 magic", seed.display()));
        assert!(
            evidence.frames >= 2,
            "seed {} patches at least one frame, got {}",
            seed.display(),
            evidence.frames
        );
    }
}

#[test]
fn m174_the_decoder_stays_bounded_on_long_input() {
    for pattern in [[0xff_u8; 4], [6, 0, 0, 0], [0, 1, 2, 3]] {
        let mut data = SEED_MAGIC.to_vec();
        data.extend(pattern.iter().copied().cycle().take(4096));
        let script = ChurnScript::decode(&data).expect("the magic decodes");
        assert!(
            script.frame_count() <= MAX_FRAMES,
            "frames are capped: {} > {MAX_FRAMES}",
            script.frame_count()
        );
        drive_seed(&data)
            .unwrap_or_else(|divergence| panic!("long input diverged: {divergence}"))
            .expect("the magic decodes");
    }
}

#[test]
fn m174_empty_and_one_element_lists_reconcile_exactly() {
    // The keyed ops are exact at the two boundary shapes.
    let ops = reconcile(&[], &[7_u64]).ops;
    assert_eq!(apply(&[], &ops), vec![7], "empty → one inserts exactly");
    let ops = reconcile(&[7_u64], &[]).ops;
    assert_eq!(apply(&[7], &ops), Vec::<u64>::new(), "one → empty removes");
    let ops = reconcile(&[7_u64], &[7]).ops;
    assert_eq!(apply(&[7], &ops), vec![7], "one → same keeps");

    // And the real pipeline agrees with the rebuild across those frames.
    let frames = [
        frame(Vec::new()),
        frame(vec![leaf(1, "one")]),
        frame(vec![leaf(1, "one")]),
        frame(Vec::new()),
        frame(vec![leaf(2, "two")]),
    ];
    let evidence = drive_frames(&frames).expect("boundary lists reconcile");
    assert_eq!(evidence.frames, frames.len());
    assert_eq!(evidence.refused, 0, "no boundary frame is refused");
}

#[test]
fn m174_duplicate_keys_are_refused_by_name() {
    let duplicate = frame(vec![leaf(1, "a"), leaf(1, "b")]);
    let refusal = check_frame(&duplicate).expect_err("a repeated key is refused");
    assert_eq!(refusal.key(), 1);
    assert_eq!(refusal.path(), "/");
    assert!(
        refusal.to_string().contains("duplicate key 1"),
        "the refusal is named: {refusal}"
    );

    // The oracle names the refusal and never patches that frame.
    let evidence = drive_frames(&[frame(vec![leaf(1, "a"), leaf(2, "b")]), duplicate])
        .expect("a refusal is not a divergence");
    assert_eq!(evidence.refused, 1, "one frame refused by name");
    assert!(evidence.a11y_nodes > 0, "the accepted tree stays mounted");
}

#[test]
fn m174_nested_duplicate_keys_name_their_path() {
    let nested = frame(vec![row(10, vec![leaf(2, "a"), leaf(2, "b")])]);
    let refusal = check_frame(&nested).expect_err("the nested list is refused");
    assert_eq!(refusal.key(), 2);
    assert_eq!(refusal.path(), "/0/", "the path names the nested list");

    let deep = frame(vec![row(
        10,
        vec![row(11, vec![leaf(3, "a"), leaf(3, "b")])],
    )]);
    let refusal = check_frame(&deep).expect_err("the deep list is refused");
    assert_eq!(refusal.key(), 3);
    assert_eq!(refusal.path(), "/0/0/");
}

#[test]
fn m174_adversarial_keyed_trees_equal_the_rebuild() {
    // A deterministic churn over keyed trees: reorder, nest, reorder the
    // nested list, swap elements, rewrite words, insert, remove, empty and
    // refill. Every frame is compared against a fresh rebuild.
    let frames = [
        frame(vec![leaf(1, "a"), leaf(2, "b"), leaf(3, "c")]),
        frame(vec![leaf(3, "c"), leaf(1, "a"), leaf(2, "b")]),
        frame(vec![
            row(10, vec![leaf(4, "d"), leaf(5, "e"), leaf(6, "f")]),
            leaf(3, "c"),
        ]),
        frame(vec![
            row(10, vec![leaf(6, "f"), leaf(4, "d"), leaf(5, "e")]),
            leaf(3, "c"),
            leaf(7, "g"),
        ]),
        frame(vec![
            row(
                10,
                vec![
                    ViewNode::element("button")
                        .key(6_u64)
                        .prop("text", "save 6"),
                    leaf(4, "d"),
                    leaf(5, "e"),
                ],
            ),
            ViewNode::element("button")
                .key(3_u64)
                .prop("text", "save 3"),
            leaf(7, "g"),
        ]),
        frame(vec![
            row(10, vec![leaf(4, "D"), leaf(6, "F")]),
            leaf(7, "G"),
            leaf(8, "h"),
        ]),
        frame(Vec::new()),
        frame(vec![leaf(9, "i")]),
        frame(vec![leaf(9, "i"), leaf(8, "h")]),
    ];
    let evidence = drive_frames(&frames).expect("adversarial keyed trees reconcile");
    assert_eq!(evidence.frames, frames.len());
    assert_eq!(evidence.refused, 0);
    assert!(evidence.moved > 0, "at least one reorder moved a child");
    assert!(evidence.created > 0, "at least one insert mounted");
    assert!(evidence.removed > 0, "at least one remove unmounted");
    assert!(
        evidence.patched > 0,
        "at least one text/element change patched"
    );
}
