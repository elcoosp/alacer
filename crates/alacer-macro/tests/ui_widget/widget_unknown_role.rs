//! WIDGET-ROLE-01: a misspelled role word suggests `Role::name`'s vocabulary.
use alacer_macro::Widget;

#[derive(Widget)]
#[widget(role = "buton", label = "x")]
struct W;

fn main() {
    let _ = W;
}
