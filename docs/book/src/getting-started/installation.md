# Installation

## Requirements

- **Rust 1.99 or newer** (edition 2024). The workspace pins its toolchain in
  `rust-toolchain.toml`.
- A GPU driver for the `wgpu` backend, or **none at all**: set
  `ALACER_SOFTWARE=1` to present through `softbuffer`. CI and the headless
  test suites run that exact path with the real pipeline and the real event
  loop, never a mock renderer.

## Get the workspace

```sh
git clone https://github.com/elcoosp/alacer
cd alacer
cargo run -p alacer --example counter
```

A 360×200 window opens with a label and an *Increment* button. Each click is
one write batch, and the scheduling contract collapses it into exactly one
layout and paint cycle.

## Explore the examples

```sh
cargo run -p alacer --example gallery        # the whole widget vocabulary
cargo run -p alacer --example counter_view   # the same counter as an rsx! view
cargo run -p alacer --example inspector_demo # counter + the Causality inspector
cargo test --workspace                      # headless: real pipeline, software raster
```

The full catalog of runnable examples lives in the
[examples gallery](https://github.com/elcoosp/alacer/blob/main/docs/examples.md).

## Where the API lives

The `alacer` crate is the public facade. Its [prelude](https://docs.rs/alacer/latest/alacer/prelude/)
imports the view and widget vocabulary; everything else is an
import-on-demand tier re-exported from the same facade (`alacer::widgets`,
`alacer::testing`, `alacer::core`, `alacer::platform`, ...). The workspace
layout and the dependency direction between the twelve crates are specified
in [`docs/architecture.md` §4.2](https://github.com/elcoosp/alacer/blob/main/docs/architecture.md#42-the-12-crate-dag).
