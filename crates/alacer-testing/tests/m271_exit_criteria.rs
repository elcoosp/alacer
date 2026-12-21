#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]
//! M271 exit-criteria integration tests (§7.2, ADR-0239): the disclosure
//! tier, the accordion group, and the tab strip's roving.
//!
//! Five contracts, each checked here through the real pipeline (A4):
//!
//! - **the disclosure toggles and its region mounts/unmounts**: Enter flips
//!   the expanded word, and the app's view mounts or removes the content
//!   region the header labels;
//! - **reduced motion is zero frames**: the M251 timeline completes at once
//!   under the OS fact, and no intermediate frame is counted;
//! - **the accordion roves and enforces single-open**: arrows move the
//!   active header, Enter toggles it, and opening one closes the other;
//! - **the tab strip roves with arrows and Home/End**: the active page moves
//!   and becomes the selection, and the page's selected word follows;
//! - **the a11y states are exposed**: expanded on a disclosure, selected on
//!   a tab, the group's name and span on an accordion.
//!
//! The a11y tree is the only official query API (ADR-10); the content
//! mount/unmount is the app's wiring, exactly the presence rule §6.2 names.

use alacer_core::NodeId;
use alacer_core::events::Key;
use alacer_core::passes::TreeNode;
use alacer_core::time::ManualClock;
use alacer_core::widget::Role;
use alacer_testing::TestHarness;
use alacer_widgets::{
    Accordion, AccordionHandle, AccordionPolicy, BoxedWidget as _, Column, Disclosure,
    DisclosurePanel, Tab, TabList, TabStripHandle,
};

/// The viewport every suite mounts into.
const WIDTH: f32 = 480.0;
const HEIGHT: f32 = 360.0;

/// The first node in the snapshot whose role and name match.
fn node(harness: &TestHarness, role: Role, name: &str) -> Option<TreeNode> {
    harness
        .pipeline()
        .a11y_snapshot()
        .and_then(|tree| tree.find(role, name).cloned())
}

/// Focuses `target` through the pipeline's own door and settles.
fn focus(harness: &mut TestHarness, target: NodeId) {
    harness.pipeline_mut().request_focus(target);
    harness.settle();
}

#[test]
fn m271_the_disclosure_toggles_and_the_region_mounts_and_unmounts() {
    let _guard = alacer_core::flux::batch_test_lock();
    let mut harness = TestHarness::new(WIDTH, HEIGHT);
    let root = harness.mount(Column::new().gap(6.0).boxed());
    let header = harness.add_child(root, Disclosure::new("Shipping").boxed());
    harness.settle();

    let announced =
        node(&harness, Role::Disclosure, "Shipping").expect("the header is in the tree");
    assert_eq!(
        announced.expanded,
        Some(false),
        "closed from the first frame"
    );

    focus(&mut harness, header);
    assert_eq!(
        harness.press_key(Key::Enter),
        alacer_core::widget::EventResponse::Handled
    );
    assert_eq!(
        node(&harness, Role::Disclosure, "Shipping")
            .expect("still there")
            .expanded,
        Some(true),
        "Enter opened the region"
    );

    // The view reads the state and mounts the region the header labels.
    let region = harness.add_child(header, DisclosurePanel::new("Shipping").boxed());
    harness.settle();
    assert!(
        node(&harness, Role::Region, "Shipping").is_some(),
        "the content region is mounted and labelled by the header"
    );

    assert_eq!(
        harness.press_key(Key::Enter),
        alacer_core::widget::EventResponse::Handled
    );
    assert_eq!(
        node(&harness, Role::Disclosure, "Shipping")
            .expect("still there")
            .expanded,
        Some(false),
        "Enter closed it"
    );
    harness.pipeline_mut().arena_mut().remove_subtree(region);
    harness.settle();
    assert!(
        node(&harness, Role::Region, "Shipping").is_none(),
        "the view unmounted the region"
    );
}

#[test]
fn m271_reduced_motion_completes_the_disclosure_motion_in_zero_frames() {
    let _guard = alacer_core::flux::batch_test_lock();
    let mut harness = TestHarness::new(WIDTH, HEIGHT);
    let root = harness.mount(Column::new().boxed());
    let header = harness.add_child(
        root,
        Disclosure::new("Advanced")
            .animated(true)
            .duration(std::time::Duration::from_secs(10))
            .boxed(),
    );
    harness.settle();
    focus(&mut harness, header);

    let opened = {
        let mut guard = harness.pipeline_mut().arena_mut().mutate(header);
        let widget = guard.widget_mut();
        let section = widget
            .as_any_mut()
            .downcast_mut::<Disclosure>()
            .expect("the mounted header is a Disclosure");
        let moved = section.set_expanded(true);
        guard.request(alacer_core::Change::A11Y | alacer_core::Change::PAINT);
        moved
    };
    assert!(opened);
    harness.settle();
    assert_eq!(
        node(&harness, Role::Disclosure, "Advanced")
            .expect("still there")
            .expanded,
        Some(true)
    );

    let clock = ManualClock::new();
    let (changed, frames) = {
        let mut guard = harness.pipeline_mut().arena_mut().mutate(header);
        let section = guard
            .widget_mut()
            .as_any_mut()
            .downcast_mut::<Disclosure>()
            .expect("the mounted header is a Disclosure");
        let changed = section.tick_with_reduced_motion(&clock, true);
        (changed, section.animation_frames())
    };
    assert_eq!(frames, 0, "zero frames under the fact");
    assert!(
        changed.contains(alacer_core::Change::LAYOUT),
        "the completion still asks for its one layout"
    );
}

#[test]
fn m271_the_accordion_roves_and_single_open_holds() {
    let _guard = alacer_core::flux::batch_test_lock();
    let mut harness = TestHarness::new(WIDTH, HEIGHT);
    let root = harness.mount(Column::new().boxed());
    let group = Accordion::new("Shipping options").policy(AccordionPolicy::Single);
    let handle: AccordionHandle = group.handle();
    let group_id = harness.add_child(root, group.boxed());
    let first = harness.add_child(
        group_id,
        Disclosure::new("Express")
            .in_accordion(handle.clone(), 0)
            .boxed(),
    );
    let second = harness.add_child(
        group_id,
        Disclosure::new("Standard")
            .in_accordion(handle.clone(), 1)
            .boxed(),
    );
    let _third = harness.add_child(
        group_id,
        Disclosure::new("Pickup")
            .in_accordion(handle.clone(), 2)
            .boxed(),
    );
    harness.settle();

    let announced =
        node(&harness, Role::Accordion, "Shipping options").expect("the group is in the tree");
    assert_eq!(
        announced.size_of_set,
        Some(3),
        "the group announces its span"
    );

    focus(&mut harness, group_id);
    assert_eq!(handle.active(), 0);
    assert_eq!(
        harness.press_key(Key::ArrowDown),
        alacer_core::widget::EventResponse::Handled
    );
    assert_eq!(handle.active(), 1, "the active header moved");
    assert_eq!(
        harness.press_key(Key::Enter),
        alacer_core::widget::EventResponse::Handled
    );
    assert_eq!(
        node(&harness, Role::Disclosure, "Standard")
            .expect("still there")
            .expanded,
        Some(true)
    );

    // Rove to the next header and open it: single-open closes the first.
    let _ = harness.press_key(Key::ArrowDown);
    let _ = harness.press_key(Key::Enter);
    assert_eq!(
        node(&harness, Role::Disclosure, "Pickup")
            .expect("still there")
            .expanded,
        Some(true)
    );
    assert!(
        node(&harness, Role::Disclosure, "Standard")
            .expect("still there")
            .expanded
            == Some(false),
        "single-open closed the previous header"
    );
    let _ = harness.press_key(Key::Home);
    assert_eq!(handle.active(), 0, "Home jumps to the first header");
    let _ = harness.press_key(Key::End);
    assert_eq!(handle.active(), 2, "End jumps to the last header");
    let _ = &first;
    let _ = &second;
}

#[test]
fn m271_the_tab_strip_roves_with_arrows_and_home_end() {
    let _guard = alacer_core::flux::batch_test_lock();
    let mut harness = TestHarness::new(WIDTH, HEIGHT);
    let root = harness.mount(Column::new().boxed());
    let handle = TabStripHandle::new();
    let strip = TabList::new("Settings pages").strip(handle.clone());
    let strip_id = harness.add_child(root, strip.boxed());
    let general = harness.add_child(
        root,
        Tab::new("General").in_strip(handle.clone(), 0).boxed(),
    );
    let editor = harness.add_child(root, Tab::new("Editor").in_strip(handle.clone(), 1).boxed());
    let terminal = harness.add_child(
        root,
        Tab::new("Terminal").in_strip(handle.clone(), 2).boxed(),
    );
    let _panel = harness.add_child(root, DisclosurePanel::new("Editor").boxed());
    harness.settle();

    focus(&mut harness, strip_id);
    assert_eq!(
        harness.press_key(Key::ArrowRight),
        alacer_core::widget::EventResponse::Handled
    );
    assert_eq!(handle.active(), 1);
    assert_eq!(handle.selected(), Some(1));
    assert_eq!(
        node(&harness, Role::Tab, "Editor")
            .expect("the tab")
            .selected,
        Some(true)
    );
    assert_eq!(
        node(&harness, Role::Tab, "General")
            .expect("the tab")
            .selected,
        Some(false)
    );
    assert_eq!(
        node(&harness, Role::Tab, "Terminal")
            .expect("the tab")
            .selected,
        Some(false)
    );

    let _ = harness.press_key(Key::End);
    assert_eq!(handle.active(), 2);
    assert_eq!(
        node(&harness, Role::Tab, "Terminal")
            .expect("the tab")
            .selected,
        Some(true)
    );
    let _ = harness.press_key(Key::Home);
    assert_eq!(handle.active(), 0);
    assert_eq!(
        node(&harness, Role::Tab, "General")
            .expect("the tab")
            .selected,
        Some(true)
    );

    let _ = &general;
    let _ = &editor;
    let _ = &terminal;
}
