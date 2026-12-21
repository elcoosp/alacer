//! RSX-PROP-03: a reserved prop without its colon suggests the prop form.
use alacer_macro::rsx;

fn main() {
    let _ = rsx!(column { text "a" });
}
