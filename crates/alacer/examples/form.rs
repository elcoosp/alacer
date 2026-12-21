#![allow(deprecated)]
//! The form primitives as a consumer's vocabulary (M270, ADR-0236): a
//! signup form whose fields group their label, input and message, whose
//! required words and validator closures decide what is valid, and whose
//! submit runs only when every enabled field passes.
//!
//! The beats the example exists to show: an empty required field is
//! rejected on Enter and its message is announced; typing clears the
//! rejection; a second Enter with a valid email submits once; and a
//! disabled field is skipped rather than judged.
//!
//! ```sh
//! RUST_LOG=alacer=info cargo run -p alacer --example form
//! ```
//!
//! `ALACER_SOFTWARE=1` forces the softbuffer path (VMs, CI, no-GPU).

use alacer::pipeline_default;
use alacer::platform::BackendPreference;
use alacer::widgets::{BoxedWidget as _, Button, Column, Field, Form, Label, TextInput};
use alacer_core::events::{Key, KeyEvent};
use alacer_core::passes::{PassPipeline, TreeSnapshot};
use alacer_core::widget::Role;
use std::cell::Cell;
use std::rc::Rc;

/// The viewport the demo's beats settle into.
const VIEWPORT_WIDTH: f32 = 520.0;
const VIEWPORT_HEIGHT: f32 = 460.0;

/// Prefers the software path when `ALACER_SOFTWARE=1` is set.
fn backend_choice() -> BackendPreference {
    if std::env::var_os("ALACER_SOFTWARE").is_some_and(|v| v == "1") {
        BackendPreference::Softbuffer
    } else {
        BackendPreference::Wgpu
    }
}

/// Ticks until no pass has work (the idle contract, A7).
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
    settle(pipeline);
}

/// Types `text` into the focused field, one character press at a time.
fn type_text(pipeline: &mut PassPipeline, text: &str) {
    for ch in text.chars() {
        let _ = pipeline.dispatch_key(&KeyEvent::char(ch));
    }
    settle(pipeline);
}

/// The word the tree says for one field group: its required and invalid
/// words, and whether it is the live region an error is announced through.
fn field_word(tree: Option<&TreeSnapshot>, name: &str) -> String {
    let node = tree.and_then(|t| t.find(Role::Region, name));
    match node {
        Some(node) => format!(
            "{name}: required={}, invalid={:?}, live={:?}",
            node.required, node.invalid, node.live
        ),
        None => format!("{name}: absent"),
    }
}

fn main() {
    let mut pipeline = pipeline_default();

    let root = pipeline.mount_root(Column::new().gap(10.0).padding(16.0).boxed());
    let _ = pipeline.add_child(
        root,
        Label::new("The form primitives: required words, validators, one submit (ADR-0236)")
            .boxed(),
    );

    let form = Form::new("Create your account");
    let form_id = pipeline.add_child(root, form.clone().boxed());

    // Two judged fields: the name must be present, the email must look like
    // one. One skipped field: the nickname is disabled, so submit never
    // judges it.
    let name = Field::new("Full name").required();
    let email = Field::new("Email")
        .required()
        .help("We never share it")
        .validator(|value| {
            if value.contains('@') && value.contains('.') {
                Ok(())
            } else {
                Err("Enter a valid email address".to_string())
            }
        });
    let nickname = Field::new("Nickname").required().disabled();

    for field in [&name, &email, &nickname] {
        form.handle().add_field(field);
        let group = pipeline.add_child(form_id, field.clone().boxed());
        let mut input = TextInput::new("");
        field.handle().bind_input(&mut input);
        form.handle().bind_enter(&mut input);
        let _ = pipeline.add_child(group, input.boxed());
        let _ = pipeline.add_child(group, field.message().boxed());
    }

    let submitted = Rc::new(Cell::new(0));
    let counter = Rc::clone(&submitted);
    form.handle().set_on_submit(move || {
        counter.set(counter.get() + 1);
    });
    let _ = pipeline.add_child(
        form_id,
        Button::new("Create account")
            .on_click(form.handle().submit_handler())
            .boxed(),
    );

    settle(&mut pipeline);

    // Beat one: Enter on the empty required name field is rejected, and the
    // field's live region carries the message.
    press(&mut pipeline, Key::Tab);
    press(&mut pipeline, Key::Enter);
    match form.handle().last_outcome() {
        alacer_widgets::SubmitOutcome::Invalid(errors) => tracing::info!(
            target: "alacer::form",
            blocked = errors.len(),
            first = errors.first().map(|error| error.message.as_str()).unwrap_or(""),
            "beat 1: the empty required field blocked the submit"
        ),
        other => tracing::info!(target: "alacer::form", ?other, "beat 1: unexpected"),
    }

    // Beat two: fill both fields. Typing clears the old rejection; Enter
    // validates again and the callback runs once.
    type_text(&mut pipeline, "Ada Lovelace");
    press(&mut pipeline, Key::Tab);
    type_text(&mut pipeline, "ada@example.com");
    press(&mut pipeline, Key::Enter);

    let tree = pipeline.a11y_snapshot().cloned();
    for word in [
        field_word(tree.as_ref(), "Full name"),
        field_word(tree.as_ref(), "Email"),
        field_word(tree.as_ref(), "Nickname"),
        format!("submit callback ran {} time(s)", submitted.get()),
    ] {
        let _ = pipeline.add_child(root, Label::new(word).boxed());
    }
    settle(&mut pipeline);

    let form_word = tree
        .as_ref()
        .and_then(|t| t.find(Role::Form, "Create your account"))
        .map(|node| node.label.clone());
    tracing::info!(
        target: "alacer::form",
        form = ?form_word,
        "the form landmark rides the tree"
    );

    if let Err(error) = alacer::run_window(
        pipeline,
        "Alacer form",
        (VIEWPORT_WIDTH, VIEWPORT_HEIGHT),
        backend_choice(),
    ) {
        eprintln!("alacer: {error}");
        std::process::exit(1);
    }
}
