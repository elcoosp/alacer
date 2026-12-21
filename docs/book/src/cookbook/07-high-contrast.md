# High contrast

**Problem:** the OS asks for high contrast, and the app should raise its
hairlines and ink without munging the whole palette.

**Solution:** the contrast preference is one fact on the settings seam. Install
a `SettingSeam` that reports it; the pipeline broadcasts one repaint, and
`PaintCtx::high_contrast()` answers the decision during the paint pass. A
widget consults it where contrast itself is the question (a ring's width, a
muted ink's weight).

```rust
use alacer::core::color::Color;
use alacer::core::settings::SettingSeam;

struct HighContrast;

impl SettingSeam for HighContrast {
    fn dark_mode(&self) -> bool {
        false
    }
    fn reduced_motion(&self) -> bool {
        false
    }
    fn high_contrast(&self) -> bool {
        true
    }
    fn accent_color(&self) -> Option<Color> {
        None
    }
    fn reduced_transparency(&self) -> bool {
        false
    }
    fn text_scale(&self) -> Option<f32> {
        None
    }
}

let mut pipeline = alacer::pipeline_default();
let landed = pipeline.set_settings(Box::new(HighContrast));
assert!(landed);
println!("high contrast installed: {landed}");
// => high contrast installed: true
```

**Gotchas**

- The seam carries every OS fact, not just contrast. Answer the ones your
  platform does not report honestly (`false`, `None`), never with a guess.
- `set_settings` compares the whole facts bundle: a second install of the
  same facts answers `false` and repaints nothing.
- The fact does not rewrite the palette. It is a decision the vocabulary
  consults, so a widget that ignores it simply paints as before.
- Pair the fact with an AA audit of your colors; contrast is both a
  preference and a measured ratio.

**See also:** [`crates/alacer-core/src/settings.rs`](../../../../crates/alacer-core/src/settings.rs)
is the seam, and [`crates/alacer/examples/high_contrast.rs`](../../../../crates/alacer/examples/high_contrast.rs)
drives a probe that paints from the fact.
