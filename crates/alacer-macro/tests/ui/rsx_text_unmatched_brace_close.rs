//! RSX-TEXT-04: a lone `}` is not an escape and must not stall the scanner.
use alacer_macro::rsx;

fn main() {
    let _ = rsx!(label { "a } b" });
}
