# {{project-name}}

A todo app: a signal of items, a keyed `rsx!` list, a filter and a bound
footer.

```sh
cargo run
```

Type and press Enter to add, toggle a checkbox, delete a row, or narrow the
list with the filter words. Every interaction is one write batch, so the
keyed reconciler moves survivors in place and the footer re-renders once.
Set `ALACER_SOFTWARE=1` to force the software backend on a machine without
a GPU.
