//! WIDGET-ATTR-01: an unknown `#[widget]` entry is refused, and the error
//! names the entry and the frozen accepted surface (M188, ADR-0193).
use alacer_macro::Widget;

#[derive(Widget)]
#[widget(role = "button", label = "x", paint = "y")]
struct W;

fn main() {
    let _ = W;
}
