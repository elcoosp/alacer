//! RSX-FOR-03: a `for` header starts with a pattern.
use alacer_macro::rsx;

fn main() {
    let items = [1, 2];
    let _ = rsx! {
        column {
            for in items { label { text: "x" } }
        }
    };
}
