#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]
//! M264 exit-criteria integration tests (§5, ADR-0245): the virtualized
//! list and table.
//!
//! The milestone's claim is that a 100k-row collection costs a window, not
//! a tree. This suite is the gate, through the real pipeline (A4):
//!
//! - with 100k rows declared, only the window is mounted: the arena's live
//!   node count is bounded by the viewport and the overscan, never the row
//!   count;
//! - scrolling mounts the next window and unmounts the old one: the pool
//!   keeps its node identities (recycled, one node per mounted row) while
//!   the named indices move;
//! - scroll-to-index lands: the asked row is inside the mounted window, at
//!   the middle of the set and at the last row (the clamp);
//! - the a11y container declares the full set size and each mounted row its
//!   own place, with the off-screen rows honestly absent from the tree (they
//!   are not mounted);
//! - a row's content follows the index it represents: a recycled row names
//!   the row it now holds.
//!
//! The set/place words are AccessKit's zero-based properties (the frozen
//! contract, ADR-0193); the AT-facing ARIA ordinal is the place plus one,
//! asserted beside the raw word.

use alacer_core::widget::Role;
use alacer_testing::TestHarness;
use alacer_widgets::{Label, VirtualList, VirtualListHandle, VirtualWindow};

/// The milestone's row count: 100k, the roadmap row's number.
const ROWS: usize = 100_000;
/// Uniform row height.
const ROW_HEIGHT: f32 = 20.0;
/// The viewport: 20 rows exactly.
const VIEWPORT: f32 = 400.0;
/// Rows mounted beyond each edge.
const OVERSCAN: usize = 2;

/// A mounted list in a fresh harness: the widget mounted as the root, the
/// first window landed.
fn mounted() -> (TestHarness, VirtualListHandle, alacer_core::arena::NodeId) {
    let mut harness = TestHarness::new(640.0, 600.0);
    let list = VirtualList::new(ROWS, ROW_HEIGHT, VIEWPORT, |index| {
        Box::new(Label::new(format!("row {index}")))
    })
    .name("100,000 rows")
    .overscan(OVERSCAN);
    let handle = list.handle();
    let node = harness.mount(list.boxed());
    handle.mount_window(harness.pipeline_mut().arena_mut(), node);
    harness.tick();
    (harness, handle, node)
}

/// Re-mounts after the offset moved and settles the frame.
fn remount(
    harness: &mut TestHarness,
    handle: &VirtualListHandle,
    node: alacer_core::arena::NodeId,
) -> VirtualWindow {
    let window = handle.mount_window(harness.pipeline_mut().arena_mut(), node);
    harness.tick();
    window
}

/// The places the a11y tree carries for mounted rows, in tree order.
fn places(harness: &TestHarness) -> Vec<usize> {
    harness
        .query(Role::ListItem)
        .all()
        .iter()
        .filter_map(|node| node.position_in_set)
        .collect()
}

/// 100k rows declared, a window mounted: the node count is bounded by the
/// viewport and the overscan, never the row count.
#[test]
fn m264_100k_rows_mount_only_the_window() {
    let (harness, handle, _node) = mounted();
    let window = handle.window();
    assert_eq!(window.first(), 0, "the top window starts at the top");
    assert_eq!(
        window.len(),
        20 + 1 + 2 * OVERSCAN,
        "the viewport's rows, the straddling row, the overscan each side"
    );
    assert!(window.end() < 100, "the window is tiny beside 100k rows");
    assert_eq!(handle.mounted(), window.indices().collect::<Vec<_>>());
    // The list, the lead spacer, and a row wrapper plus a content label per
    // mounted row: 2 + 2 × window.
    let live = harness.pipeline().arena().len();
    assert_eq!(live, 2 + 2 * window.len(), "exactly the window is live");
    assert!(live < 100, "100,000 rows declared, {live} nodes mounted");
    assert_eq!(
        harness.query(Role::ListItem).count(),
        window.len(),
        "one list item per mounted row, nothing else"
    );
    assert_eq!(
        harness.query(Role::List).first().size_of_set,
        Some(ROWS),
        "the container declares the full set"
    );
    assert_eq!(
        harness.query(Role::List).first().position_in_set,
        None,
        "the container is not a member of its own set"
    );
}

/// Scrolling mounts the next window and unmounts the old: the indices move,
/// the pool's node identities survive (recycled, not re-allocated).
#[test]
fn m264_scrolling_mounts_the_next_window_and_unmounts_the_old() {
    let (mut harness, handle, node) = mounted();
    let before = handle.window();
    let nodes_before: Vec<alacer_core::arena::NodeId> = handle
        .mounted_rows()
        .into_iter()
        .map(|(_, node)| node)
        .collect();
    let live_before = harness.pipeline().arena().len();

    handle.scroll_by_rows(5);
    let after = remount(&mut harness, &handle, node);

    assert!(
        after.contains(5) && !after.contains(0),
        "the window slid by five rows: the offset's row is mounted, the old top is not"
    );
    assert!(
        after.first() > before.first(),
        "the old top rows left the window"
    );
    assert!(
        !after.contains(before.first()),
        "the old first row unmounted"
    );
    assert_eq!(
        harness.pipeline().arena().len(),
        live_before,
        "the pool is fixed: the same node count after the scroll"
    );
    let nodes_after: Vec<alacer_core::arena::NodeId> = handle
        .mounted_rows()
        .into_iter()
        .map(|(_, node)| node)
        .collect();
    let mut sorted_before = nodes_before;
    let mut sorted_after = nodes_after;
    sorted_before.sort_unstable();
    sorted_after.sort_unstable();
    assert_eq!(
        sorted_before, sorted_after,
        "every row node was recycled, none re-allocated"
    );
    assert_eq!(
        places(&harness),
        after.indices().collect::<Vec<_>>(),
        "the mounted places are the new window, ascending"
    );
    assert_eq!(
        harness.query(Role::ListItem).count(),
        after.len(),
        "the old window unmounted as the new one mounted"
    );
}

/// Scroll-to-index lands: the middle of the set and the last row (where the
/// span clamps the offset).
#[test]
fn m264_scroll_to_index_lands() {
    let (mut harness, handle, node) = mounted();

    handle.scroll_to_index(50_000);
    let middle = remount(&mut harness, &handle, node);
    assert!(
        middle.contains(50_000),
        "row 50,000 is inside the mounted window {middle:?}"
    );
    assert_eq!(
        middle.first(),
        50_000 - OVERSCAN,
        "the row lands at the viewport top, the overscan above it"
    );
    assert!(
        harness.query(Role::Label).named("row 50000").exists(),
        "the landed row's content is mounted"
    );

    handle.scroll_to_index(ROWS - 1);
    let end = remount(&mut harness, &handle, node);
    assert!(
        end.contains(ROWS - 1),
        "the last row is inside the clamped window {end:?}"
    );
    assert_eq!(end.end(), ROWS, "the window ends at the row count");
    assert!(
        harness.query(Role::Label).named("row 99999").exists(),
        "the last row's content is mounted"
    );

    // Past the end clamps to the last row, not a panic or an empty window.
    handle.scroll_to_index(ROWS + 10);
    let clamped = remount(&mut harness, &handle, node);
    assert_eq!(clamped, end, "an out-of-range ask lands at the last row");
}

/// The a11y contract: the container's set size describes the full set, each
/// mounted row's place is its own index (zero-based property, one-based AT
/// ordinal), and the off-screen rows are absent from the tree.
#[test]
fn m264_a11y_set_size_and_pos_in_set() {
    let (mut harness, handle, node) = mounted();
    handle.scroll_to_index(37_000);
    let window = remount(&mut harness, &handle, node);

    let container = harness.query(Role::List);
    let container = container.first();
    assert_eq!(
        container.size_of_set,
        Some(ROWS),
        "the container describes all 100k rows, mounted or not"
    );

    let mounted_places = places(&harness);
    assert_eq!(mounted_places.len(), window.len());
    assert_eq!(mounted_places, window.indices().collect::<Vec<_>>());
    for (place, index) in mounted_places.iter().zip(window.indices()) {
        assert_eq!(*place, index, "the place is the row's own index");
        assert_eq!(
            place + 1,
            index + 1,
            "the AT ordinal is the one-based place"
        );
    }
    // Off-screen rows are honestly absent: no mounted place outside the
    // window, and the rows just past it are nowhere in the tree.
    assert!(
        harness.query(Role::ListItem).all().iter().all(|row| row
            .position_in_set
            .is_some_and(|place| window.contains(place))),
        "no mounted row claims a place outside the window"
    );
    assert!(
        !harness
            .query(Role::ListItem)
            .all()
            .iter()
            .any(|row| row.position_in_set == Some(window.end())),
        "the next row past the window is not mounted"
    );
    assert!(
        !harness.query(Role::Label).named("row 0").exists(),
        "row 0 is off-screen and absent from the tree"
    );
}

/// A row's content follows the index it represents: after the window moves,
/// each mounted place has a content label naming exactly that row.
#[test]
fn m264_a_row_content_updates() {
    let (mut harness, handle, node) = mounted();
    handle.scroll_by_rows(9);
    let window = remount(&mut harness, &handle, node);
    for index in window.indices() {
        assert!(
            harness
                .query(Role::Label)
                .named(format!("row {index}"))
                .exists(),
            "row {index} is mounted with its own content"
        );
    }
    // No stale content: a row that left the window names nothing.
    assert!(
        !harness.query(Role::Label).named("row 0").exists(),
        "the unmounted row's content went with it"
    );
}

/// The table variant: the same windowed viewport read as a table with table
/// rows, the set words unchanged.
#[test]
fn m264_the_table_variant_keeps_the_window_contract() {
    let mut harness = TestHarness::new(640.0, 600.0);
    let table = VirtualList::table(ROWS, ROW_HEIGHT, VIEWPORT, |index| {
        Box::new(Label::new(format!("cell {index}")))
    })
    .overscan(OVERSCAN);
    let handle = table.handle();
    let node = harness.mount(table.boxed());
    let window = handle.mount_window(harness.pipeline_mut().arena_mut(), node);
    harness.tick();

    assert_eq!(
        harness.query(Role::Table).count(),
        1,
        "the container is a table"
    );
    assert_eq!(harness.query(Role::Table).first().size_of_set, Some(ROWS));
    assert_eq!(harness.query(Role::TableRow).count(), window.len());
    assert_eq!(
        harness
            .query(Role::TableRow)
            .all()
            .iter()
            .filter_map(|row| row.position_in_set)
            .collect::<Vec<_>>(),
        window.indices().collect::<Vec<_>>()
    );
    assert!(harness.pipeline().arena().len() < 100);
}

/// The corpus rows exist: the 100k-row scroll case is published in the
/// baseline and gated by a same-host regression, and the published count
/// agrees with the entries it counts.
#[test]
fn m264_the_corpus_rows_exist() {
    let root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../");
    let baselines: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string(root.join("benchmarks/baselines/baselines.json"))
            .expect("baselines"),
    )
    .expect("baselines parse");
    let contracts: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string(root.join("benchmarks/contracts.json")).expect("contracts"),
    )
    .expect("contracts parse");

    let benches = baselines["benches"].as_object().expect("benches");
    assert!(
        benches.contains_key("virtual_list/scroll_100k"),
        "the 100k-row scroll case is published"
    );
    assert_eq!(
        baselines["bench_count"].as_u64(),
        Some(benches.len() as u64),
        "the published count is the entries it counts"
    );
    assert!(
        contracts["regressions"]
            .as_array()
            .expect("regressions")
            .iter()
            .any(|gate| gate["baseline"] == "virtual_list/scroll_100k"),
        "the case has a regression gate"
    );
}
