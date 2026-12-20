//! RSX-TEXT-02: an opened `{` interpolation must be closed.
use alacer_macro::rsx;

fn main() {
    let count = 1;
    let _ = rsx!(label { "clicked {count times" });
}
