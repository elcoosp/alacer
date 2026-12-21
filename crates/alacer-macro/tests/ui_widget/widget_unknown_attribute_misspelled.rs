//! WIDGET-ATTR-02: a misspelled attribute entry suggests the frozen surface.
use alacer_macro::Widget;

#[derive(Widget)]
#[widget(role = "button", label = "x", rol = "y")]
struct W;

fn main() {
    let _ = W;
}
