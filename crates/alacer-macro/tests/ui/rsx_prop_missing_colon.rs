//! RSX-PROP-01: a prop is `name : value`; the colon is required.
use alacer_macro::rsx;

fn main() {
    let _ = rsx!(column { gap 8.0 });
}
