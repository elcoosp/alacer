//! RSX-TEXT-01: a text prop and string children say the same thing twice.
use alacer_macro::rsx;

fn main() {
    let _ = rsx!(label { text: "a", "b" });
}
