# Alacer project templates

Three [cargo-generate](https://cargo-generate.github.io/cargo-generate/)
templates for new Alacer apps, one per subdirectory:

| Template    | Shows                                                    | Depends on            |
| ----------- | -------------------------------------------------------- | --------------------- |
| `counter/`  | The smallest app: one signal, one bound label, one button | `alacer`              |
| `todo/`     | State plus a keyed list: signals, `rsx!`, filter, footer  | `alacer`, `alacer-view` |
| `dashboard/`| Layout, theme tokens and a chart canvas                   | `alacer`, `alacer-view` |

The templates are ordered by size on purpose: `counter` is the smallest,
`todo` is larger, and `dashboard` is the largest. The M275 exit suite pins
that ordering by line count, so a template that grows past its neighbour is
a deliberate re-ordering, not an accident.

`template/` (the repository root) is the separate hot-reload template from
M274; it is unchanged and documented in `docs/production/hot-reload.md`.

## Generate

Run from the repository root so the default `alacer_path` (`..`) resolves to
this checkout:

```sh
cargo generate --path templates/counter --name my-counter --vcs none
cargo generate --path templates/todo    --name my-todo    --vcs none
cargo generate --path templates/dashboard --name my-dashboard --vcs none
```

When generating somewhere else, pass the checkout root explicitly:

```sh
cargo generate --path templates/todo --name my-todo --destination /tmp \
  --vcs none --define alacer_path=/path/to/the/alacer/checkout
```

Every template declares one variable:

- `alacer_path` (string, default `..`) - the Alacer checkout root. The
  generated manifest depends on `{{alacer_path}}/crates/alacer` (and, where
  `rsx!` is used, `{{alacer_path}}/crates/alacer-view`) by path.

## Smoke

The CI smoke rule is: generate each template with `--vcs none`, then run
`cargo check` inside it. The job YAML lives in the M275 scope ADR
(`docs/adr/ADR-0237-m275-scope.md`) because this milestone does not edit
`.github/workflows/ci.yml`.

Each generated app is its own workspace (`[workspace]` in its `Cargo.toml`),
so it does not join the Alacer workspace it borrows the crates from.
