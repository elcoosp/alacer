//! WIDGET-LABEL-01: a misspelled label keyword suggests `from_children`.
use alacer_macro::Widget;

#[derive(Widget)]
#[widget(role = "container", label = from_childrn)]
struct W;

fn main() {
    let _ = W;
}
