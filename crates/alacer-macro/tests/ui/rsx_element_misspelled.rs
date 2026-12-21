//! RSX-BODY-02: a misspelled element name suggests the close registry name.
use alacer_macro::rsx;

fn main() {
    let _ = rsx!(column { laebl });
}
