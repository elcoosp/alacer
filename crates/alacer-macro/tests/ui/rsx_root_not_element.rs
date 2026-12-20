//! RSX-ROOT-01: the root must be an element, not a bare literal.
use alacer_macro::rsx;

fn main() {
    let _ = rsx!(42);
}
