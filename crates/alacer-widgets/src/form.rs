//! The form primitives (M270, ADR-0236): a field that groups a label, an
//! input and its message, and a form that validates its fields on submit.
//!
//! "A form" was a vocabulary hole through M269: the tree had the form
//! *landmark* ([`crate::Landmark::form`], M144) and every input word the
//! AT reads beside it, but no widget owned the relationship between a
//! label and the input it names, no word carried a validation state, and
//! nothing decided *when* a form's fields are judged. An app wired the
//! pieces by hand: a label node beside an input node with a duplicated
//! string, an error label that existed whether or not it said anything,
//! and a submit button whose handler re-checked every field itself.
//!
//! The primitives are the app's model, not the widget's guess:
//!
//! - [`FieldHandle`] owns one field's shared state — its label, value,
//!   required/disabled words, help text, validator closure and the
//!   [`ValidationState`] the last validation landed. The app writes the
//!   value (through the input's change handler), the app's validator
//!   judges it; the widget only reports.
//! - [`Field`] is the group landmark the AT walks: a named region whose
//!   `required`/`invalid` words are the field's, whose child message node
//!   is the help or error text, and whose input child is named by the
//!   label when the input carries no name of its own.
//! - [`FormHandle`] owns the submit contract: the fields it groups, the
//!   callback that runs only when every enabled field is valid, and the
//!   Enter binding a text field opts into.
//! - [`Form`] is the form landmark: the region whose controls submit
//!   together, carrying the last submit's rejection at the tree tier.
//!
//! The state is app-driven by construction: a field is never invalid
//! because a widget guessed so, only because the app's validator said so
//! (or because a required field is empty). The widgets are the a11y
//! surface of that state, not a second copy of it.

use alacer_core::announce::Politeness;
use alacer_core::events::{EventCtx, PointerEvent};
use alacer_core::style::Style;
use alacer_core::widget::{EventResponse, InvalidKind, LabelSource, Role, Widget};
use std::cell::RefCell;
use std::rc::Rc;

use crate::TextInput;

/// One field's validation state (M270, ADR-0236): the vocabulary the app's
/// validator answers in, exposed on the field and read by the a11y tree.
///
/// The state is *app-driven*: a widget never decides that a value is
/// wrong. `Untouched` is the first frame's honest absence (nothing has
/// been judged), `Valid` and `Invalid(reason)` are the validator's two
/// answers, and `Disabled` is the field held down by the app's own word.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum ValidationState {
    /// The field has not been validated yet.
    #[default]
    Untouched,
    /// The field's value passed its validator.
    Valid,
    /// The field's value failed; the reason is the message the AT reads.
    Invalid(String),
    /// The field is disabled: it is skipped by the form's submit.
    Disabled,
}

impl ValidationState {
    /// The state's stable `snake_case` word (the wire vocabulary's naming
    /// rule).
    #[must_use]
    pub const fn name(&self) -> &'static str {
        match self {
            Self::Untouched => "untouched",
            Self::Valid => "valid",
            Self::Invalid(_) => "invalid",
            Self::Disabled => "disabled",
        }
    }

    /// Whether the state is a rejection.
    #[must_use]
    pub const fn is_invalid(&self) -> bool {
        matches!(self, Self::Invalid(_))
    }

    /// The rejection's reason, when the state is a rejection.
    #[must_use]
    pub fn message(&self) -> Option<&str> {
        match self {
            Self::Invalid(reason) => Some(reason),
            _ => None,
        }
    }

    /// The `invalid` a11y word the state maps onto: a rejection is
    /// [`InvalidKind::True`], every other state the honest absence.
    #[must_use]
    pub const fn invalid_kind(&self) -> Option<InvalidKind> {
        match self {
            Self::Invalid(_) => Some(InvalidKind::True),
            _ => None,
        }
    }
}

/// One field's rejection as the submit outcome reports it (M270): the
/// field's label and the validator's message, so a submit handler can say
/// *which* field needs attention without walking the tree.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FieldError {
    /// The field's label (the name its input carries).
    pub label: String,
    /// The validator's message for the rejected value.
    pub message: String,
}

/// What one [`FormHandle::submit`] answered (M270): the outcome the
/// callback runs on, or the fields that blocked it.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum SubmitOutcome {
    /// No submit has run yet.
    #[default]
    Idle,
    /// Every enabled field passed; the submit callback ran.
    Submitted,
    /// At least one field failed; the callback did not run, and each
    /// rejection carries its field's label and message.
    Invalid(Vec<FieldError>),
}

impl SubmitOutcome {
    /// Whether the submit ran.
    #[must_use]
    pub const fn is_submitted(&self) -> bool {
        matches!(self, Self::Submitted)
    }

    /// The rejection's fields, when the submit was blocked.
    #[must_use]
    pub fn errors(&self) -> Option<&[FieldError]> {
        match self {
            Self::Invalid(errors) => Some(errors),
            _ => None,
        }
    }
}

/// A validator closure: the app's one judgement of a field's value.
type Validator = Rc<dyn Fn(&str) -> Result<(), String>>;

/// One field's shared state.
struct FieldState {
    label: String,
    help: Option<String>,
    value: String,
    required: bool,
    disabled: bool,
    validation: ValidationState,
    validator: Option<Validator>,
}

/// The app-side handle to one field (M270, ADR-0236): clone it into the
/// [`Field`] widget, the input's change handler, and the form that submits
/// it; every node reads the same state.
#[derive(Clone)]
pub struct FieldHandle {
    state: Rc<RefCell<FieldState>>,
}

impl FieldHandle {
    /// A field labeled `label`, untouched and enabled.
    #[must_use]
    pub fn new(label: impl Into<String>) -> Self {
        Self {
            state: Rc::new(RefCell::new(FieldState {
                label: label.into(),
                help: None,
                value: String::new(),
                required: false,
                disabled: false,
                validation: ValidationState::Untouched,
                validator: None,
            })),
        }
    }

    /// The field's label (the input's accessible name, when the input has
    /// none of its own).
    #[must_use]
    pub fn label(&self) -> String {
        self.state.borrow().label.clone()
    }

    /// The value the input last wrote.
    #[must_use]
    pub fn value(&self) -> String {
        self.state.borrow().value.clone()
    }

    /// Writes the value the input carries. A rejection belonged to the old
    /// value, so the state returns to `Untouched` until the next submit.
    /// Answers whether anything moved.
    pub fn set_value(&self, value: impl Into<String>) -> bool {
        let value = value.into();
        let mut state = self.state.borrow_mut();
        if state.value == value {
            return false;
        }
        state.value = value;
        if state.validation.is_invalid() {
            state.validation = ValidationState::Untouched;
        }
        true
    }

    /// Whether the field must carry a value before the form submits.
    #[must_use]
    pub fn required(&self) -> bool {
        self.state.borrow().required
    }

    /// Sets the required word.
    pub fn set_required(&self, required: bool) {
        self.state.borrow_mut().required = required;
    }

    /// Whether the field is disabled (and therefore skipped on submit).
    #[must_use]
    pub fn disabled(&self) -> bool {
        self.state.borrow().disabled
    }

    /// Disables or enables the field. Disabling parks the state at
    /// [`ValidationState::Disabled`]; enabling returns it to `Untouched`.
    pub fn set_disabled(&self, disabled: bool) {
        let mut state = self.state.borrow_mut();
        if state.disabled == disabled {
            return;
        }
        state.disabled = disabled;
        state.validation = if disabled {
            ValidationState::Disabled
        } else {
            ValidationState::Untouched
        };
    }

    /// Sets the help text the field shows while it carries no rejection.
    pub fn set_help(&self, help: Option<String>) {
        self.state.borrow_mut().help = help;
    }

    /// Installs the validator: the app's judgement of the value. `Ok(())`
    /// is valid, `Err(reason)` is the message the AT reads.
    pub fn set_validator(&self, validator: impl Fn(&str) -> Result<(), String> + 'static) {
        self.state.borrow_mut().validator = Some(Rc::new(validator));
    }

    /// The state the last validation landed.
    #[must_use]
    pub fn state(&self) -> ValidationState {
        self.state.borrow().validation.clone()
    }

    /// The `invalid` a11y word: the last rejection, or the honest absence.
    #[must_use]
    pub fn invalid_kind(&self) -> Option<InvalidKind> {
        self.state.borrow().validation.invalid_kind()
    }

    /// The message the AT reads: the rejection's reason while rejected,
    /// otherwise the help text (if any).
    #[must_use]
    pub fn message(&self) -> Option<String> {
        let state = self.state.borrow();
        match &state.validation {
            ValidationState::Invalid(reason) => Some(reason.clone()),
            _ => state.help.clone(),
        }
    }

    /// Runs the field's validator over its value and lands the state.
    /// A disabled field is skipped (`Disabled`, answers valid). A
    /// required field with an empty value is rejected before the
    /// validator runs. Answers whether the field is valid to submit.
    #[must_use]
    pub fn validate(&self) -> bool {
        let (label, value, validator, required, disabled) = {
            let state = self.state.borrow();
            (
                state.label.clone(),
                state.value.clone(),
                state.validator.clone(),
                state.required,
                state.disabled,
            )
        };
        let validation = if disabled {
            ValidationState::Disabled
        } else if required && value.trim().is_empty() {
            ValidationState::Invalid(format!("{label} is required"))
        } else if let Some(validator) = validator {
            match validator(&value) {
                Ok(()) => ValidationState::Valid,
                Err(reason) => ValidationState::Invalid(reason),
            }
        } else {
            ValidationState::Valid
        };
        let valid = !validation.is_invalid();
        self.state.borrow_mut().validation = validation;
        valid
    }

    /// Returns the field to `Untouched` (a form reset).
    pub fn reset(&self) {
        let mut state = self.state.borrow_mut();
        state.value.clear();
        state.validation = if state.disabled {
            ValidationState::Disabled
        } else {
            ValidationState::Untouched
        };
    }

    /// Wires a text input into this field: names it with the field's label
    /// when it carries no name, carries the required and availability
    /// words, and writes every committed edit back into the shared value.
    pub fn bind_input(&self, input: &mut TextInput) {
        if input.name().is_empty() {
            input.set_name(self.label());
        }
        input.set_required(self.required());
        input.set_enabled(!self.disabled());
        let handle = self.clone();
        input.set_on_changed(Some(Box::new(move |value: &str| {
            let _ = handle.set_value(value);
        })));
    }
}

/// The group landmark one field reads as (M270, ADR-0236): a named region
/// whose `required`/`invalid` words are the field's state and whose
/// children are the input it names and the message it shows.
///
/// # Examples
///
/// ```rust
/// use alacer_core::widget::{Role, Widget};
/// use alacer_widgets::Field;
///
/// let field = Field::new("Email").required();
/// assert_eq!(field.role(), Role::Region);
/// assert!(alacer_core::widget::Widget::required(&field));
/// ```
///
/// # Accessibility
///
/// Role `region`, named by the field's label. It carries the required and
/// invalid words and is a polite live region while a message is present,
/// so the appearing error is announced. It holds no focus and answers no
/// activation.
///
/// # Keyboard
///
/// None: the input child owns the focus.
#[derive(Clone)]
pub struct Field {
    handle: FieldHandle,
}

impl Field {
    /// A field labeled `label`, untouched and enabled.
    #[must_use]
    pub fn new(label: impl Into<String>) -> Self {
        Self {
            handle: FieldHandle::new(label),
        }
    }

    /// Marks the field required.
    #[must_use]
    pub fn required(self) -> Self {
        self.handle.set_required(true);
        self
    }

    /// Disables the field (the form's submit skips it).
    #[must_use]
    pub fn disabled(self) -> Self {
        self.handle.set_disabled(true);
        self
    }

    /// Sets the help text shown while the field is not rejected.
    #[must_use]
    pub fn help(self, help: impl Into<String>) -> Self {
        self.handle.set_help(Some(help.into()));
        self
    }

    /// Installs the validator (the app's judgement, never the widget's).
    #[must_use]
    pub fn validator(self, validator: impl Fn(&str) -> Result<(), String> + 'static) -> Self {
        self.handle.set_validator(validator);
        self
    }

    /// The field's shared handle.
    #[must_use]
    pub fn handle(&self) -> FieldHandle {
        self.handle.clone()
    }

    /// The message node: a label reading the shared help/error text. Mount
    /// it under the field's group so the live region has content to
    /// announce.
    #[must_use]
    pub fn message(&self) -> FieldMessage {
        FieldMessage {
            handle: self.handle.clone(),
        }
    }

    /// The field's validation state.
    #[must_use]
    pub fn state(&self) -> ValidationState {
        self.handle.state()
    }

    /// Runs the field's validator and lands the state.
    #[must_use]
    pub fn validate(&self) -> bool {
        self.handle.validate()
    }

    /// Builds the boxed widget.
    #[must_use]
    pub fn boxed(self) -> Box<dyn Widget> {
        Box::new(self)
    }
}

impl Widget for Field {
    fn as_any_mut(&mut self) -> &mut dyn std::any::Any {
        self
    }

    fn role(&self) -> Role {
        Role::Region
    }

    fn label(&self) -> LabelSource {
        LabelSource::text(self.handle.label())
    }

    fn style(&self) -> Style {
        Style::column()
    }

    fn required(&self) -> bool {
        self.handle.required()
    }

    fn invalid(&self) -> Option<InvalidKind> {
        self.handle.invalid_kind()
    }

    fn enabled(&self) -> bool {
        !self.handle.disabled()
    }

    /// The error's announcement: while a message is present the group is a
    /// polite live region, so the message child appearing is spoken.
    fn live(&self) -> Option<Politeness> {
        if self.handle.message().is_some() {
            Some(Politeness::Polite)
        } else {
            None
        }
    }

    fn on_pointer_event(&mut self, _ctx: &mut EventCtx, _event: &PointerEvent) -> EventResponse {
        EventResponse::Ignored
    }
}

/// The message node of a [`Field`] (M270, ADR-0236): a label whose text is
/// the shared help or error message, so the field's live region has
/// content that changes when validation lands.
///
/// # Accessibility
///
/// Role `label`; the accessible name is the current message (empty while
/// there is none). It holds no focus and answers no activation.
///
/// # Keyboard
///
/// None: it is not focusable.
pub struct FieldMessage {
    handle: FieldHandle,
}

impl FieldMessage {
    /// Builds the boxed widget.
    #[must_use]
    pub fn boxed(self) -> Box<dyn Widget> {
        Box::new(self)
    }
}

impl Widget for FieldMessage {
    fn as_any_mut(&mut self) -> &mut dyn std::any::Any {
        self
    }

    fn role(&self) -> Role {
        Role::Label
    }

    fn label(&self) -> LabelSource {
        LabelSource::text(self.handle.message().unwrap_or_default())
    }

    fn enabled(&self) -> bool {
        true
    }

    fn on_pointer_event(&mut self, _ctx: &mut EventCtx, _event: &PointerEvent) -> EventResponse {
        EventResponse::Ignored
    }
}

/// One form's shared state.
struct FormState {
    name: String,
    fields: Vec<FieldHandle>,
    on_submit: Option<Box<dyn FnMut()>>,
    last: SubmitOutcome,
}

/// The app-side handle to one form (M270, ADR-0236): clone it into the
/// [`Form`] landmark, the submit button's click handler, and every field's
/// Enter binding.
#[derive(Clone)]
pub struct FormHandle {
    state: Rc<RefCell<FormState>>,
}

impl FormHandle {
    /// A form named `name` with no fields yet.
    #[must_use]
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            state: Rc::new(RefCell::new(FormState {
                name: name.into(),
                fields: Vec::new(),
                on_submit: None,
                last: SubmitOutcome::Idle,
            })),
        }
    }

    /// The form's accessible name.
    #[must_use]
    pub fn name(&self) -> String {
        self.state.borrow().name.clone()
    }

    /// Adds a field to the form's submit set.
    pub fn add_field(&self, field: &Field) {
        self.state.borrow_mut().fields.push(field.handle());
    }

    /// The number of fields the form groups.
    #[must_use]
    pub fn field_count(&self) -> usize {
        self.state.borrow().fields.len()
    }

    /// Installs the callback that runs **only** when every enabled field is
    /// valid on submit.
    pub fn set_on_submit(&self, handler: impl FnMut() + 'static) {
        self.state.borrow_mut().on_submit = Some(Box::new(handler));
    }

    /// The last submit's outcome.
    #[must_use]
    pub fn last_outcome(&self) -> SubmitOutcome {
        self.state.borrow().last.clone()
    }

    /// Validates every field and runs the callback when all are valid.
    ///
    /// Required empty fields and validator rejections land their messages
    /// on the fields; a disabled field is skipped (its state is
    /// `Disabled`). The callback runs at most once per call, and never when
    /// any field was rejected.
    #[must_use]
    pub fn submit(&self) -> SubmitOutcome {
        let (fields, mut callback) = {
            let mut state = self.state.borrow_mut();
            (state.fields.clone(), state.on_submit.take())
        };
        let mut errors = Vec::new();
        for field in &fields {
            if !field.validate() {
                errors.push(FieldError {
                    label: field.label(),
                    message: field.message().unwrap_or_default(),
                });
            }
        }
        let outcome = if errors.is_empty() {
            SubmitOutcome::Submitted
        } else {
            SubmitOutcome::Invalid(errors)
        };
        if outcome.is_submitted()
            && let Some(callback) = callback.as_mut()
        {
            callback();
        }
        {
            let mut state = self.state.borrow_mut();
            state.last = outcome.clone();
            state.on_submit = callback;
        }
        outcome
    }

    /// Opts a text field into the form's Enter semantics: Enter validates and
    /// submits, and the field keeps its value (unlike the todo canon's
    /// `on_submit`, which clears).
    pub fn bind_enter(&self, input: &mut TextInput) {
        let form = self.clone();
        input.set_on_enter(Some(Box::new(move |_value: &str| {
            let _ = form.submit();
        })));
    }

    /// A click handler for a submit control: the same submit, at most once
    /// per click.
    pub fn submit_handler(&self) -> impl FnMut() + 'static {
        let form = self.clone();
        move || {
            let _ = form.submit();
        }
    }

    /// Whether any grouped field currently carries a rejection.
    #[must_use]
    pub fn has_invalid(&self) -> bool {
        let fields = self.state.borrow().fields.clone();
        fields.iter().any(|field| field.invalid_kind().is_some())
    }
}

/// The form landmark (M270, ADR-0236): the named region whose controls
/// submit together, carrying the submit's rejection at the tree tier.
///
/// # Examples
///
/// ```rust
/// use alacer_core::widget::{Role, Widget};
/// use alacer_widgets::{Field, Form};
///
/// let form = Form::new("Sign up").field(&Field::new("Email").required());
/// assert_eq!(form.role(), Role::Form);
/// assert_eq!(form.label().resolve(), "Sign up");
/// ```
///
/// # Accessibility
///
/// Role `form`, named by the form's name. It carries the invalid word while
/// any grouped field is rejected and is a polite live region while the last
/// submit was blocked, so the rejection is announced. It holds no focus and
/// answers no activation: the controls inside it own both.
///
/// # Keyboard
///
/// None of its own: Enter rides the fields the app binds.
#[derive(Clone)]
pub struct Form {
    handle: FormHandle,
}

impl Form {
    /// A form named `name` with no fields yet.
    #[must_use]
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            handle: FormHandle::new(name),
        }
    }

    /// Adds a field to the form's submit set.
    #[must_use]
    pub fn field(self, field: &Field) -> Self {
        self.handle.add_field(field);
        self
    }

    /// Installs the submit callback.
    #[must_use]
    pub fn on_submit(self, handler: impl FnMut() + 'static) -> Self {
        self.handle.set_on_submit(handler);
        self
    }

    /// The form's shared handle.
    #[must_use]
    pub fn handle(&self) -> FormHandle {
        self.handle.clone()
    }

    /// Builds the boxed widget.
    #[must_use]
    pub fn boxed(self) -> Box<dyn Widget> {
        Box::new(self)
    }
}

impl Widget for Form {
    fn as_any_mut(&mut self) -> &mut dyn std::any::Any {
        self
    }

    fn role(&self) -> Role {
        Role::Form
    }

    fn label(&self) -> LabelSource {
        LabelSource::text(self.handle.name())
    }

    fn style(&self) -> Style {
        Style::column()
    }

    fn invalid(&self) -> Option<InvalidKind> {
        if self.handle.has_invalid() {
            Some(InvalidKind::True)
        } else {
            None
        }
    }

    /// The form's announcement: a blocked submit is a polite live region.
    fn live(&self) -> Option<Politeness> {
        if matches!(self.handle.last_outcome(), SubmitOutcome::Invalid(_)) {
            Some(Politeness::Polite)
        } else {
            None
        }
    }

    fn on_pointer_event(&mut self, _ctx: &mut EventCtx, _event: &PointerEvent) -> EventResponse {
        EventResponse::Ignored
    }
}

#[cfg(test)]
mod tests {
    use super::{Field, Form, SubmitOutcome, ValidationState};
    use crate::TextInput;
    use alacer_core::widget::{InvalidKind, Role, Widget as _};

    #[test]
    fn the_vocabulary_names_its_four_states() {
        assert_eq!(ValidationState::Untouched.name(), "untouched");
        assert_eq!(ValidationState::Valid.name(), "valid");
        assert_eq!(ValidationState::Disabled.name(), "disabled");
        let invalid = ValidationState::Invalid("bad".into());
        assert_eq!(invalid.name(), "invalid");
        assert!(invalid.is_invalid());
        assert_eq!(invalid.message(), Some("bad"));
        assert_eq!(invalid.invalid_kind(), Some(InvalidKind::True));
        assert_eq!(ValidationState::Valid.invalid_kind(), None);
    }

    #[test]
    fn a_required_empty_field_is_rejected_before_any_validator() {
        let field = Field::new("Email").required().validator(|_| Ok(()));
        assert!(!field.validate());
        assert_eq!(
            field.state(),
            ValidationState::Invalid("Email is required".into())
        );
    }

    #[test]
    fn the_validator_is_the_apps_judgement() {
        let field = Field::new("Email").validator(|value| {
            if value.contains('@') {
                Ok(())
            } else {
                Err("Enter a valid email".into())
            }
        });
        assert!(!field.validate());
        assert_eq!(
            field.handle().message().as_deref(),
            Some("Enter a valid email")
        );
        field.handle().set_value("a@b.c");
        assert!(field.validate());
        assert_eq!(field.state(), ValidationState::Valid);
    }

    #[test]
    fn binding_names_an_unnamed_input_from_the_label() {
        let field = Field::new("Email");
        let mut input = TextInput::new("");
        field.handle().bind_input(&mut input);
        assert_eq!(input.name(), "Email");
        assert!(!alacer_core::widget::Widget::required(&input));
    }

    #[test]
    fn a_disabled_field_is_skipped_by_submit() {
        let form = Form::new("Sign up");
        let skipped = Field::new("Nickname").required().disabled();
        let judged = Field::new("Email").required();
        form.handle().add_field(&skipped);
        form.handle().add_field(&judged);
        let outcome = form.handle().submit();
        assert!(matches!(outcome, SubmitOutcome::Invalid(_)));
        assert_eq!(skipped.state(), ValidationState::Disabled);
        assert!(skipped.validate(), "a disabled field answers valid");
    }

    #[test]
    fn a_valid_form_runs_the_callback_once() {
        let form = Form::new("Sign up");
        let called = std::rc::Rc::new(std::cell::Cell::new(0));
        let counter = std::rc::Rc::clone(&called);
        form.handle()
            .set_on_submit(move || counter.set(counter.get() + 1));
        let field = Field::new("Email").required();
        field.handle().set_value("a@b.c");
        form.handle().add_field(&field);
        assert_eq!(form.handle().submit(), SubmitOutcome::Submitted);
        assert_eq!(called.get(), 1);
    }

    #[test]
    fn the_form_landmark_carries_the_words() {
        let form = Form::new("Sign up").field(&Field::new("Email").required());
        assert_eq!(form.role(), Role::Form);
        assert_eq!(form.label().resolve(), "Sign up");
        assert!(!form.focusable());
    }
}
