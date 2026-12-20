//! RSX-FOR-02: a `for` header is `pattern in expression`.
use alacer_macro::rsx;

fn main() {
    let _ = rsx! {
        column {
            for item label { text: "x" }
        }
    };
}
