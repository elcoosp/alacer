//! RSX-IF-04: an `if` needs a condition before its body.
use alacer_macro::rsx;

fn main() {
    let _ = rsx! {
        column {
            if { label { text: "a" } } else { label { text: "b" } }
        }
    };
}
