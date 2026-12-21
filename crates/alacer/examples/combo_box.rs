#![allow(deprecated)]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
//! The combo-box tier as a consumer's vocabulary (M266, ADR-0228): the
//! opener that holds a choice, the popup it opens with its options, and
//! the auto-complete field that filters its suggestions as you type.
//!
//! The beat the example exists to show: the opener says the expanded state
//! and the listbox target, the popup says the set's span, the options say
//! their pick and their place, and the typed field says the same contract
//! with the filter narrowing the visible set. The active option is the
//! keyboard's stand exposed through the handle (the model has no
//! `aria-activedescendant` word).
//!
//! ```sh
//! RUST_LOG=alacer=info cargo run -p alacer --example combo_box
//! ```
//!
//! `ALACER_SOFTWARE=1` forces the softbuffer path (VMs, CI, no-GPU).

use alacer::pipeline_default;
use alacer::platform::BackendPreference;
use alacer::widgets::{
    AutoComplete, BoxedWidget as _, Column, ComboBox, Label, ListBox, OptionItem,
};
use alacer_core::events::{Key, KeyEvent};
use alacer_core::passes::PassPipeline;
use alacer_core::widget::Role;

/// The viewport the demo's beats settle into.
const VIEWPORT_WIDTH: f32 = 520.0;
const VIEWPORT_HEIGHT: f32 = 420.0;

/// Prefers the software path when `ALACER_SOFTWARE=1` is set.
fn backend_choice() -> BackendPreference {
    if std::env::var_os("ALACER_SOFTWARE").is_some_and(|v| v == "1") {
        BackendPreference::Softbuffer
    } else {
        BackendPreference::Wgpu
    }
}

/// Ticks until no pass has work (the idle contract's demo shape, A7).
fn settle(pipeline: &mut PassPipeline) {
    for _ in 0..16 {
        let Ok(report) = pipeline.tick(alacer_core::geom::Size::new(
            VIEWPORT_WIDTH,
            VIEWPORT_HEIGHT,
        )) else {
            return;
        };
        if report.is_idle() {
            return;
        }
    }
}

/// Sends one pressed key to the focused control.
fn press(pipeline: &mut PassPipeline, key: Key) {
    let _ = pipeline.dispatch_key(&KeyEvent::pressed(key));
}

fn main() {
    let mut pipeline = pipeline_default();

    let root = pipeline.mount_root(Column::new().gap(10.0).padding(16.0).boxed());
    let _ = pipeline.add_child(
        root,
        Label::new("The combo-box tier: pick one of a set, or type ahead (ADR-0228)").boxed(),
    );

    // The picker: the opener carries the choice and the open state, the
    // popup it opens reads the same handle, and its options say their
    // pick and their place.
    let combo = ComboBox::new("Fruit")
        .options(["Apple", "Banana", "Blueberry", "Cherry"])
        .selected(0);
    let combo_handle = combo.handle();
    let combo_id = pipeline.add_child(root, combo.boxed());
    let popup_id = pipeline.add_child(
        combo_id,
        ListBox::new("Fruit options", combo_handle.clone()).boxed(),
    );
    for index in 0..combo_handle.options().len() {
        let _ = pipeline.add_child(
            popup_id,
            OptionItem::new(combo_handle.clone(), index).boxed(),
        );
    }

    // The typed field: the same popup contract over a text input, the
    // visible set narrowing as the query grows.
    let field = AutoComplete::new("City").suggestions(["Oslo", "Paris", "Prague", "Rome"]);
    let field_handle = field.handle();
    let field_id = pipeline.add_child(root, field.boxed());
    let suggestions_id = pipeline.add_child(
        field_id,
        ListBox::new("City suggestions", field_handle.clone()).boxed(),
    );
    for index in 0..field_handle.options().len() {
        let _ = pipeline.add_child(
            suggestions_id,
            OptionItem::new(field_handle.clone(), index).boxed(),
        );
    }

    settle(&mut pipeline);

    // Beat one: the keyboard opens the picker, walks it, and commits.
    press(&mut pipeline, Key::Tab);
    press(&mut pipeline, Key::ArrowDown);
    press(&mut pipeline, Key::ArrowDown);
    press(&mut pipeline, Key::Enter);
    settle(&mut pipeline);
    tracing::info!(
        target: "alacer::combo_box",
        value = combo_handle.selected_value().unwrap_or_default(),
        "beat 1: the arrows walked the popup and Enter committed the active option"
    );

    // Beat two: typing filters the suggestions and the arrow walks what is
    // left.
    press(&mut pipeline, Key::Tab);
    for ch in ['p', 'r'] {
        let _ = pipeline.dispatch_key(&KeyEvent::char(ch));
    }
    press(&mut pipeline, Key::ArrowDown);
    settle(&mut pipeline);
    tracing::info!(
        target: "alacer::combo_box",
        query = field_handle.query(),
        visible = field_handle.visible_len(),
        active = field_handle.active_value().unwrap_or_default(),
        "beat two: the query narrowed the popup and the active option followed"
    );

    // The tree says the words back: the opener's expanded state and target,
    // the popup's span, the options' picks.
    let snapshot = pipeline.a11y_snapshot().cloned();
    let opener = snapshot
        .as_ref()
        .and_then(|tree| tree.find(Role::ComboBox, "Fruit"))
        .cloned();
    let line = match opener {
        Some(node) => format!(
            "Fruit: value {:?}, expanded {:?}, popup {:?}",
            node.value, node.expanded, node.has_popup
        ),
        None => "Fruit: absent".to_string(),
    };
    let _ = pipeline.add_child(root, Label::new(line).boxed());
    settle(&mut pipeline);

    if let Err(error) = alacer::run_window(
        pipeline,
        "Alacer combo_box",
        (VIEWPORT_WIDTH, VIEWPORT_HEIGHT),
        backend_choice(),
    ) {
        eprintln!("alacer: {error}");
        std::process::exit(1);
    }
}
