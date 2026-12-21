#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]
//! M265 exit criteria (ADR-0248): context menus by pointer and keyboard.
//!
//! Through the real pipeline (A4):
//!
//! - a secondary-button press opens the menu at the pointer, clamped into
//!   the viewport;
//! - the Menu key opens it anchored to the opener node (its laid-out
//!   bottom-left corner), the same clamp applied;
//! - Up/Down/Home/End move the active entry and Enter activates it, running
//!   the handler and closing the popup;
//! - Escape closes and returns focus to the opener;
//! - the popup's clamped position reaches layout (its resolved bounds sit at
//!   the clamped anchor when it is the only row of a viewport-origin layer);
//! - the a11y tree exposes the `menu` and its `menuitem` rows while open,
//!   with keyboard focus on the menu, and drops them once closed.

use std::cell::RefCell;
use std::rc::Rc;

use alacer_core::arena::NodeId;
use alacer_core::events::{Key, MouseButton, PointerEvent};
use alacer_core::geom::{Point, Size};
use alacer_core::widget::{EventResponse, Role};
use alacer_testing::TestHarness;
use alacer_widgets::{
    Column, ContextMenuController, ContextMenuEntry, ContextMenuHandle, ContextMenuPopup,
    ContextMenuTarget,
};

/// One mounted app: the opener, the controller, and the activation log.
struct App {
    harness: TestHarness,
    handle: ContextMenuHandle,
    controller: ContextMenuController,
    target: NodeId,
    fired: Rc<RefCell<Vec<String>>>,
}

impl App {
    fn new() -> Self {
        let mut harness = TestHarness::new(640.0, 480.0);
        let fired = Rc::new(RefCell::new(Vec::new()));
        let entry = |label: &str| {
            let log = Rc::clone(&fired);
            let name = label.to_string();
            ContextMenuEntry::new(label).on_select(move || log.borrow_mut().push(name.clone()))
        };
        let handle = ContextMenuHandle::new([
            entry("Cut"),
            entry("Copy"),
            entry("Paste"),
            ContextMenuEntry::new("Disabled").enabled(false),
        ]);
        handle.set_viewport(harness.viewport());

        let root = harness.mount(Column::new().boxed());
        let target = harness.add_child(
            root,
            ContextMenuTarget::new(handle.clone())
                .name("Editor")
                .width(300.0)
                .height(200.0)
                .boxed(),
        );
        let controller = ContextMenuController::new(handle.clone(), root, target);
        harness.settle();
        Self {
            harness,
            handle,
            controller,
            target,
            fired,
        }
    }

    /// Reconciles the popup and focus, then settles the frame.
    fn sync(&mut self) {
        self.controller.sync(self.harness.pipeline_mut());
        self.harness.settle();
    }

    /// A secondary-button press and release at `position`, then the sync.
    fn right_click(&mut self, position: Point) {
        self.harness.queue_pointer(PointerEvent::Down {
            position,
            button: MouseButton::Right,
            click_count: 1,
        });
        self.harness.queue_pointer(PointerEvent::Up {
            position,
            button: MouseButton::Right,
        });
        self.harness.settle();
        self.sync();
    }

    /// One key to the focused widget, then the sync.
    fn press(&mut self, key: Key) -> EventResponse {
        let response = self.harness.press_key(key);
        self.sync();
        response
    }

    fn focus_target(&mut self) {
        self.harness.pipeline_mut().request_focus(self.target);
        self.harness.settle();
    }

    fn popup(&self) -> NodeId {
        self.controller.popup_node().expect("the popup is mounted")
    }

    fn menu_count(&self) -> usize {
        self.harness.query(Role::Menu).named("Context menu").count()
    }
}

#[test]
fn m265_right_click_opens_at_the_pointer() {
    let mut app = App::new();
    let position = Point::new(120.0, 90.0);
    app.right_click(position);

    assert!(app.handle.is_open(), "the secondary press opened the menu");
    assert_eq!(
        app.handle.requested_position(),
        position,
        "the anchor is the pointer, in window coordinates"
    );
    assert_eq!(
        app.handle.position(),
        position,
        "with room on every side the clamp is the identity"
    );
    assert_eq!(app.menu_count(), 1, "the menu is mounted while open");
    assert_eq!(
        app.harness.pipeline().focus(),
        Some(app.popup()),
        "focus moved into the popup on open"
    );
}

#[test]
fn m265_menu_key_opens_at_the_node() {
    let mut app = App::new();
    app.focus_target();
    assert_eq!(app.harness.pipeline().focus(), Some(app.target));

    let response = app.press(Key::ContextMenu);
    assert_eq!(response, EventResponse::Handled, "the opener answers it");
    assert!(app.handle.is_open());
    assert_eq!(
        app.handle.anchor(),
        alacer_widgets::ContextMenuAnchor::Node,
        "the key anchor is the node, resolved by the controller"
    );
    assert_eq!(
        app.handle.requested_position(),
        Point::new(0.0, 200.0),
        "the menu opens under the opener's bottom-left corner"
    );
    assert_eq!(
        app.harness.pipeline().focus(),
        Some(app.popup()),
        "focus moved into the popup"
    );
}

#[test]
fn m265_arrows_move_and_enter_activates() {
    let mut app = App::new();
    app.right_click(Point::new(50.0, 40.0));
    assert_eq!(app.handle.active_index(), Some(0), "the first entry lands");

    assert_eq!(app.press(Key::ArrowDown), EventResponse::Handled);
    assert_eq!(app.handle.active_index(), Some(1));
    assert_eq!(app.press(Key::End), EventResponse::Handled);
    assert_eq!(
        app.handle.active_index(),
        Some(2),
        "End lands the last available entry, skipping the disabled one"
    );
    assert_eq!(app.press(Key::Home), EventResponse::Handled);
    assert_eq!(app.handle.active_index(), Some(0));
    assert_eq!(app.press(Key::ArrowDown), EventResponse::Handled);

    assert_eq!(app.press(Key::Enter), EventResponse::Handled);
    assert_eq!(
        app.fired.borrow().as_slice(),
        ["Copy"],
        "Enter ran the active entry's handler"
    );
    assert!(!app.handle.is_open(), "activation closes the popup");
    assert_eq!(app.menu_count(), 0, "the popup unmounted after the sync");
    assert_eq!(
        app.harness.pipeline().focus(),
        Some(app.target),
        "focus returned to the opener"
    );
}

#[test]
fn m265_escape_closes_and_restores_focus() {
    let mut app = App::new();
    app.right_click(Point::new(80.0, 60.0));
    let popup = app.popup();
    assert_eq!(app.harness.pipeline().focus(), Some(popup));

    assert_eq!(app.press(Key::Escape), EventResponse::Handled);
    assert!(!app.handle.is_open(), "Escape closed the popup");
    assert_eq!(app.controller.popup_node(), None, "the popup unmounted");
    assert_eq!(
        app.harness.pipeline().focus(),
        Some(app.target),
        "focus was restored to the opener, not dropped"
    );
    assert!(app.fired.borrow().is_empty(), "Escape activates nothing");
}

#[test]
fn m265_the_popup_clamps_at_the_viewport_edge() {
    let handle = ContextMenuHandle::new([
        ContextMenuEntry::new("Cut"),
        ContextMenuEntry::new("Copy"),
        ContextMenuEntry::new("Paste"),
        ContextMenuEntry::new("Disabled").enabled(false),
    ]);
    let viewport = Size::new(640.0, 480.0);
    handle.set_viewport(viewport);

    let anchor = Point::new(630.0, 470.0);
    assert!(handle.open_at(anchor));
    let popup_size = handle.popup_size();
    let expected = Point::new(
        viewport.width - popup_size.width,
        viewport.height - popup_size.height,
    );
    assert_eq!(
        handle.requested_position(),
        anchor,
        "the request keeps the raw pointer"
    );
    assert_eq!(
        handle.position(),
        expected,
        "the position pins the popup inside the viewport"
    );

    // The clamped position is a layout fact, not just arithmetic: in a
    // viewport-origin layer the popup's resolved bounds start there.
    let mut harness = TestHarness::new(viewport.width, viewport.height);
    let layer = harness.mount(
        Column::new()
            .width(viewport.width)
            .height(viewport.height)
            .boxed(),
    );
    let popup = harness.add_child(layer, ContextMenuPopup::new(handle).boxed());
    harness.settle();
    let bounds = harness.bounds(popup);
    assert!(
        (bounds.origin.x - expected.x).abs() < 0.01 && (bounds.origin.y - expected.y).abs() < 0.01,
        "the popup lays out at the clamped anchor: {bounds:?} vs {expected:?}"
    );
    assert!(
        bounds.origin.x + bounds.size.width <= viewport.width + 0.01
            && bounds.origin.y + bounds.size.height <= viewport.height + 0.01,
        "the popup is fully inside the viewport: {bounds:?}"
    );
}

#[test]
fn m265_a11y_exposes_the_menu_while_open() {
    let mut app = App::new();
    app.right_click(Point::new(30.0, 30.0));

    let menu = app.harness.expect_a11y(Role::Menu, "Context menu");
    assert_eq!(menu.size_of_set, Some(4), "the menu declares its span");
    assert_eq!(
        app.harness.query(Role::MenuItem).count(),
        4,
        "one menuitem per entry"
    );
    for label in ["Cut", "Copy", "Paste", "Disabled"] {
        assert!(
            app.harness.query(Role::MenuItem).named(label).exists(),
            "the AT can name {label:?}"
        );
    }
    assert!(
        !app.harness
            .query(Role::MenuItem)
            .named("Disabled")
            .first()
            .enabled,
        "the unavailable row reports its refusal before it happens"
    );
    assert_eq!(
        app.harness.pipeline().focus(),
        Some(app.popup()),
        "the focused node is the menu inside the popup"
    );

    app.press(Key::Escape);
    assert!(
        !app.harness.query(Role::Menu).named("Context menu").exists(),
        "the menu is gone from the tree once closed"
    );
    assert_eq!(app.harness.query(Role::MenuItem).count(), 0);
}
