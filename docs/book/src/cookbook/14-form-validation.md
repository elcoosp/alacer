# Form validation

**Problem:** a signup form has required fields, one field with a format rule,
and a submit that must run only when every enabled field passes.

**Solution:** group fields under a `Form`, give each `Field` its required flag
and validator, and let the form's submit judge them. A disabled field is
skipped, not judged; a rejected submit lands each message on its field.

```rust
use alacer::widgets::{Field, Form};

let form = Form::new("Signup");
let email = Field::new("Email").required().validator(|value| {
    if value.contains('@') {
        Ok(())
    } else {
        Err("Enter an email address".to_string())
    }
});
form.handle().add_field(&email);

// Empty and required: refused, and the field carries the rejection.
let empty = form.handle().submit();
assert!(!empty.is_submitted());
assert!(form.handle().has_invalid());

// Filled with a valid value: the same submit passes.
assert!(email.handle().set_value("ada@example.com"));
let filled = form.handle().submit();
assert!(filled.is_submitted());

println!("empty: refused; filled: submitted");
// => empty: refused; filled: submitted
```

**Gotchas**

- `SubmitOutcome::Invalid` carries the rejected fields' labels and messages;
  announce them, do not just paint red.
- A validator is a closure returning `Result<(), String>`. The `Err` string is
  the user-facing message.
- Disabled fields keep their state `Disabled` and never block submit.
- Bind Enter with `form.handle().bind_enter(&mut input)` so the keyboard and
  the button take the same path.

**See also:** [`crates/alacer-widgets/src/form.rs`](../../../../crates/alacer-widgets/src/form.rs)
is the primitive set, and [`crates/alacer/examples/form.rs`](../../../../crates/alacer/examples/form.rs)
drives a whole signup form.
