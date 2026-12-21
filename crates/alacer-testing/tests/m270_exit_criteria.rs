#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]
//! M270 exit-criteria integration tests (§11.1, ADR-0236): the form
//! primitives — a field that groups its label, input and message, and a form
//! that validates its fields on submit.
//!
//! Through M269 the tree had the form *landmark* and every input word the AT
//! reads beside it, but no widget owned the label/input relationship, no
//! word carried a validation state, and nothing decided *when* a form's
//! fields are judged. [`Field`] is the group landmark: a named region whose
//! required/invalid words are the field's state, whose message child is the
//! help or error text, and whose input child is named by the label when the
//! input carries no name. [`Form`] is the submit contract: it validates every
//! enabled field, lands the messages, and runs its callback only when all are
//! valid.
//!
//! The a11y pattern: the field group carries `required`, `invalid` and a
//! polite live region while a message is present (the appearing error is
//! announced); the input carries the label as its name; the message label
//! carries the text. Every test runs the real pipeline (A4) through the
//! harness: the a11y tree is the only official query API (ADR-10).

use alacer_core::NodeId;
use alacer_core::announce::Politeness;
use alacer_core::events::Key;
use alacer_core::widget::{InvalidKind, Role};
use alacer_testing::TestHarness;
use alacer_widgets::{
    BoxedWidget as _, Button, Column, Field, Form, SubmitOutcome, TextInput, ValidationState,
};
use std::cell::Cell;
use std::rc::Rc;

/// A mounted signup form: the group handles, the input's node, and the
/// submit callback's call count.
struct Signup {
    form: Form,
    email: Field,
    input: NodeId,
    calls: Rc<Cell<usize>>,
}

/// Mounts the form through the real pipeline: the form landmark, the email
/// field group, its input and message, and a submit button.
///
/// The field is required and validates an address shape; the input is
/// mounted with an empty name so the label association is what names it; the
/// input's Enter is bound to the form.
fn mount_signup(harness: &mut TestHarness, disabled: bool) -> Signup {
    let root = harness.mount(Column::new().gap(8.0).boxed());
    let form = Form::new("Sign up");
    let mut email = Field::new("Email").required().validator(|value| {
        if value.contains('@') {
            Ok(())
        } else {
            Err("Enter a valid email".to_string())
        }
    });
    if disabled {
        email = email.disabled();
    }
    form.handle().add_field(&email);

    let calls = Rc::new(Cell::new(0));
    let counter = Rc::clone(&calls);
    form.handle().set_on_submit(move || {
        counter.set(counter.get() + 1);
    });

    let form_id = harness.add_child(root, form.clone().boxed());
    let group_id = harness.add_child(form_id, email.clone().boxed());

    let mut input = TextInput::new("");
    email.handle().bind_input(&mut input);
    form.handle().bind_enter(&mut input);
    let input_id = harness.add_child(group_id, input.boxed());
    let _message = harness.add_child(group_id, email.message().boxed());
    let _submit = harness.add_child(
        form_id,
        Button::new("Create account")
            .on_click(form.handle().submit_handler())
            .boxed(),
    );
    harness.settle();

    Signup {
        form,
        email,
        input: input_id,
        calls,
    }
}

#[test]
fn m270_a_required_empty_field_is_invalid_on_submit_and_announced() {
    let mut harness = TestHarness::new(420.0, 320.0);
    let signup = mount_signup(&mut harness, false);

    // The walk lands the input (the group holds no focus).
    harness.press_key(Key::Tab);
    assert_eq!(harness.pipeline().focus(), Some(signup.input));
    harness.press_key(Key::Enter);

    // The group carries the form's words: required, invalid, and the live
    // region the appearing message is announced through.
    let group = harness.expect_a11y(Role::Region, "Email");
    assert!(group.required, "the form's ask rides the group");
    assert_eq!(
        group.invalid,
        Some(InvalidKind::True),
        "the empty required value is rejected on submit"
    );
    assert_eq!(
        group.live,
        Some(Politeness::Polite),
        "the appearing error is announced politely"
    );

    // The message is the validator's own words, on its own node.
    let message = harness.expect_a11y(Role::Label, "Email is required");
    assert_eq!(message.label, "Email is required");

    // The submit was blocked: the callback never ran.
    assert_eq!(signup.calls.get(), 0);
    assert!(matches!(
        signup.form.handle().last_outcome(),
        SubmitOutcome::Invalid(_)
    ));
    assert_eq!(
        signup.email.state(),
        ValidationState::Invalid("Email is required".into())
    );
    harness.assert_all_named();
}

#[test]
fn m270_enter_submits_and_a_valid_form_runs_the_callback_once() {
    let mut harness = TestHarness::new(420.0, 320.0);
    let signup = mount_signup(&mut harness, false);

    harness.press_key(Key::Tab);
    harness.type_text("ada@example.com");
    harness.press_key(Key::Enter);

    assert_eq!(signup.calls.get(), 1, "Enter ran the submit exactly once");
    assert_eq!(
        signup.form.handle().last_outcome(),
        SubmitOutcome::Submitted
    );
    let group = harness.expect_a11y(Role::Region, "Email");
    assert_eq!(group.invalid, None);
    assert!(group.required);
    assert_eq!(group.live, None, "no message, no live region");

    // The value stays in place (unlike the todo canon's submit).
    let input = harness.expect_a11y(Role::TextInput, "Email");
    assert_eq!(input.value.as_deref(), Some("ada@example.com"));

    // A second Enter is a second submit, still once per ask.
    harness.press_key(Key::Enter);
    assert_eq!(signup.calls.get(), 2);
}

#[test]
fn m270_label_association_names_the_input() {
    let mut harness = TestHarness::new(420.0, 320.0);
    let _signup = mount_signup(&mut harness, false);

    // The input was mounted unnamed; the field's label named it.
    let input = harness.expect_a11y(Role::TextInput, "Email");
    assert_eq!(input.label, "Email");
    assert!(
        harness.query(Role::TextInput).named("Email").count() == 1,
        "exactly one input carries the label's name"
    );
    harness.assert_all_named();
}

#[test]
fn m270_the_error_description_reaches_the_a11y_node() {
    let mut harness = TestHarness::new(420.0, 320.0);
    let signup = mount_signup(&mut harness, false);

    harness.press_key(Key::Tab);
    harness.type_text("not-an-address");
    harness.press_key(Key::Enter);

    // The validator's message is the message node's name, and the group is
    // the live region that announces it.
    let message = harness.expect_a11y(Role::Label, "Enter a valid email");
    assert_eq!(message.label, "Enter a valid email");
    assert_eq!(
        harness.expect_a11y(Role::Region, "Email").live,
        Some(Politeness::Polite)
    );
    assert_eq!(signup.calls.get(), 0, "the invalid submit ran nothing");
}

#[test]
fn m270_a_disabled_field_is_skipped() {
    let mut harness = TestHarness::new(420.0, 320.0);
    let signup = mount_signup(&mut harness, true);

    // The AT presses the submit control; the disabled required field is
    // skipped, so the form submits.
    harness.press(Role::Button, "Create account");

    assert_eq!(signup.calls.get(), 1);
    assert_eq!(
        signup.form.handle().last_outcome(),
        SubmitOutcome::Submitted
    );
    assert_eq!(signup.email.state(), ValidationState::Disabled);

    let group = harness.expect_a11y(Role::Region, "Email");
    assert!(!group.enabled, "the group says the field is held down");
    assert_eq!(group.invalid, None, "a skipped field is not rejected");
}
