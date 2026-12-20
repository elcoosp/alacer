//! RSX-SYNTAX-01: an element is `ident { ... }`; the body is not optional.
use alacer_macro::rsx;

fn main() {
    let _ = rsx!(column);
}
