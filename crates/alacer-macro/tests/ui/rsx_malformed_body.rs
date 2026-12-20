//! RSX-BODY-01: a body item is an element, `for`, `if`, text or a prop.
use alacer_macro::rsx;

fn main() {
    let _ = rsx!(column { 42 });
}
