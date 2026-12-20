//! RSX-TEXT-03: an interpolation's contents must parse as an expression.
use alacer_macro::rsx;

fn main() {
    let count = 1;
    let _ = rsx!(label { "clicked {count +} times" });
}
