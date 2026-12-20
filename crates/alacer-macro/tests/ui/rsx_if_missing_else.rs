//! RSX-IF-01: an `if` in rsx! writes both outcomes explicitly.
use alacer_macro::rsx;

fn main() {
    let show = true;
    let _ = rsx! {
        column {
            if show { label { text: "shown" } }
        }
    };
}
