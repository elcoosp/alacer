//! RSX-FOR-01: a `for` body holds exactly one element.
use alacer_macro::rsx;

fn main() {
    let items = [1, 2];
    let _ = rsx! {
        column {
            for item in items {
            }
        }
    };
}
