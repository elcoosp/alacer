# {{project-name}}

The smallest Alacer app: one signal, one bound label, one button.

```sh
cargo run
```

Click **Increment**: the handler writes the signal in one batch, the flux
bridge updates the binding, and the label re-measures and repaints. Set
`ALACER_SOFTWARE=1` to force the software backend on a machine without a GPU.
