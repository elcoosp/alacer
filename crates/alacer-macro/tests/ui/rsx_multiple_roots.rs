//! RSX-ROOT-02: exactly one root element; siblings need a container.
use alacer_macro::rsx;

fn main() {
    let _ = rsx! {
        label { text: "a" }
        label { text: "b" }
    };
}
