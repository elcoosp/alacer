# Seams

A **seam** is a trait boundary the framework owns and an engine or app
implements: clipboard, text, time, keymap, theme, settings. Seams are why
`alacer-core` never depends on a platform crate: core states the contract,
and the platform crate wires the real engine.

| Seam | Contract | Engine in `alacer-platform` |
| --- | --- | --- |
| text | measurement, segmentation, hit-testing | parley + fontique + swash |
| clipboard | read/write the OS clipboard | arboard |
| time | one monotonic read | std `Instant` |
| keymap | shortcut consultation | the app's map |
| theme | the palette the roles borrow | the installed `ThemeSeam` |
| settings | the OS's dark/motion/contrast/accent/transparency/text-scale facts | winit |

Seams are also the test story: a headless suite installs a deterministic engine
(a `ManualClock`, a canon settings bundle) and the same code runs identically
in CI. A seam that grows a fact grows one method, never a second seam per
fact.

Read
[architecture §4.1 (layers)](https://github.com/elcoosp/alacer/blob/main/docs/architecture.md#41-layers).
