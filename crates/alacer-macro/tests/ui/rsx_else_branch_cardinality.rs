//! RSX-IF-03: an `else` branch holds exactly one element.
use alacer_macro::rsx;

fn main() {
    let show = true;
    let _ = rsx! {
        column {
            if show { label { text: "a" } } else {
            }
        }
    };
}
