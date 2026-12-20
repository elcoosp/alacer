//! RSX-IF-02: an `if` branch holds exactly one element.
use alacer_macro::rsx;

fn main() {
    let show = true;
    let _ = rsx! {
        column {
            if show {
                label { text: "a" }
                label { text: "b" }
            } else {
                label { text: "c" }
            }
        }
    };
}
