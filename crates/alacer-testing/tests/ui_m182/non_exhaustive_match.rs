// The M182 seal, refusal class 2: an external exhaustive match on a
// `#[non_exhaustive]` enum. Every current variant is named, so the only
// uncovered arm is the wildcard the attribute requires. Expected: E0004,
// `_` not covered.
use alacer_core::inspect::ActionAsk;

fn describe(ask: ActionAsk) -> &'static str {
    match ask {
        ActionAsk::Press => "press",
    }
}

fn main() {
    let _ = describe(ActionAsk::Press);
}
