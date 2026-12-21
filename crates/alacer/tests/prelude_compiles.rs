#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]
//! The prelude's compile probe (M183, ADR-0196): every name the curated
//! `alacer::prelude` carries is used once, so a prelude item that stops
//! resolving - or a name dropped without its documentation moving - fails
//! to compile. The m183 exit suite in `alacer-testing` keeps this list in
//! step with the prelude source; the DAG keeps the probe here, because
//! `alacer-testing` cannot depend on the facade that depends on it.

#![expect(
    dead_code,
    reason = "the compile is the assertion: the aliases and the bound helper only have to type-check"
)]

use alacer::prelude::*;
use alacer::widgets::Label;

type EventWords = (
    EventPhase,
    ImeEvent,
    Key,
    KeyEvent,
    KeyState,
    Modifiers,
    MouseButton,
    PointerEvent,
);
type GeometryWords = (Point, Rect, Size, Vector);
type WidgetWords = (
    A11yAction,
    EventResponse,
    LabelSource,
    Role,
    ScrollOrientation,
    ScrollUnit,
);
type ViewWords = ViewNode;
type ReactiveWords = (Flux, FluxRwSignal<i32>, RenderBinding<String>);
type ColorWord = Color;
type ChangeWord = Change;

#[derive(Widget)]
#[widget(role = "button", label = "M183 probe")]
struct Probe;

fn assert_widget<T: Widget>() {}

#[test]
fn the_prelude_declares_a_view_and_a_widget() {
    assert_widget::<Probe>();
    assert_widget::<Label>();
    let _ = Role::Label;
    let _ = A11yAction::DefaultPress;
    let _ = Change::PAINT;
    let _ = ScrollUnit::Item;
    let _ = ScrollOrientation::Vertical;
    let _ = EventPhase::Bubble;
    let _ = KeyState::Pressed;
    let _ = MouseButton::Left;
    let _ = Key::Tab;
    let _ = Modifiers::default();
    let _ = Color::new(0, 0, 0, 255);
    let _ = Point::new(0.0, 0.0);
    let _ = Size::new(0.0, 0.0);
    let _ = Rect::new(Point::new(0.0, 0.0), Size::new(0.0, 0.0));
    let _ = Vector::new(0.0, 0.0);
    let flux = Flux::new();
    let signal: FluxRwSignal<i32> = flux.signal(0);
    let _ = signal;
    let _ = RenderBinding::new(String::new());
    let view: ViewNode = rsx! {
        column { gap: 1.0,
            label { text: "M183 probe" }
        }
    };
    let _ = view;
}
