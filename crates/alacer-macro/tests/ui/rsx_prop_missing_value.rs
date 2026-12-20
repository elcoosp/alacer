//! RSX-PROP-02: a prop's value is an expression; the colon alone is not one.
use alacer_macro::rsx;

fn main() {
    let _ = rsx!(column { gap: });
}
