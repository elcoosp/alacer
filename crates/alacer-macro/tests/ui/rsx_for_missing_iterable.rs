//! RSX-FOR-04: a `for` header ends with an iterable expression.
use alacer_macro::rsx;

fn main() {
    let _ = rsx! {
        column {
            for item in { label { text: "x" } }
        }
    };
}
