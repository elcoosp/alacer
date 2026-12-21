# {{project-name}}

An operations dashboard: a column layout, two theme token sets swapped at
runtime, and a chart canvas that paints CPU/memory bars from a shared ring of
samples.

```sh
cargo run
```

A ticker thread advances the samples and fires the patch channel; the hook
applies the pending theme and moves the CPU progress bar. **Toggle theme**
switches between the `midnight` and `canon` palettes. Set `ALACER_SOFTWARE=1`
to force the software backend on a machine without a GPU.
