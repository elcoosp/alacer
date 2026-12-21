// The M182 seal, refusal class 1: an external impl of a sealed trait.
// `PaintSink` carries a private supertrait, so a crate outside
// `alacer-core` cannot name an implementation even though it can call the
// methods through the trait object. Expected: E0277, `Sink: Sealed` not
// satisfied.
use alacer_core::scene::{PaintSink, Primitive};

struct Sink;

impl PaintSink for Sink {
    fn push(&mut self, _primitive: Primitive) {}
}

fn main() {
    let mut sink = Sink;
    let _: &mut dyn PaintSink = &mut sink;
}
