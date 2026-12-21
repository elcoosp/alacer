# ADR-0237: M275 scope — project templates: three apps and a smoke rule

- **Status:** Accepted (2026-12-21)
- **Implements:** `docs/roadmap-production.md` §5, row M275 — project templates
- **Builds on:** M274's hot-reload template (`template/`, ADR-0211) without restructuring it
- **Companion suite:** `crates/alacer-testing/tests/m275_exit_criteria.rs`

## Decision

M274 shipped one template: the minimal hot-reload app at `template/`. M275
ships the starting points a new app actually picks from, as three
cargo-generate templates under `templates/`:

| Template               | Shows                                                    | Dependencies              | `main.rs` |
| ---------------------- | -------------------------------------------------------- | ------------------------- | --------- |
| `templates/counter/`   | The smallest app: one signal, one bound label, one button | `alacer`                  | 65 lines  |
| `templates/todo/`      | State plus a keyed list: signals, `rsx!`, filter, footer  | `alacer`, `alacer-view`   | 200 lines |
| `templates/dashboard/` | Layout, two theme token sets and a chart canvas           | `alacer`, `alacer-view`   | 231 lines |

The ordering is deliberate and pinned by the suite: counter is the smallest,
todo is larger, dashboard is the largest. The sizes are recorded as counts in
this ADR but the suite compares the files, so the ordering is what is
enforced, not the exact numbers.

`template/` (the hot-reload app) stays exactly where M274 put it. The new
templates live beside it in `templates/`, documented in
`templates/README.md`, so nothing M274 documented or tested moves.

## Generate variables

Every template declares one variable in its `cargo-generate.toml`:

```toml
[template.variables]
alacer_path = { type = "string", prompt = "Path to the alacer checkout", default = ".." }
```

- `alacer_path` is the Alacer checkout root. The generated manifest depends
  on `{{alacer_path}}/crates/alacer` (and `{{alacer_path}}/crates/alacer-view`
  where `rsx!` expands to it) by path.
- The default `..` is correct when the generated project sits directly under
  the checkout, which is what running `cargo generate` from the repository
  root produces.
- Generating anywhere else passes `--define alacer_path=/abs/path`.
- Each generated manifest carries `[workspace]`, so the app is its own
  workspace and does not join the checkout it borrows the crates from.

`{{project-name}}` is cargo-generate's built-in project name, used for the
package name and the window title in the README.

## Smoke rule

The rule is: **generate each template with `--vcs none`, then `cargo check`
inside it.** The check compiles the template against this checkout by path,
so a renamed widget, a removed re-export or a broken `rsx!` property fails
the smoke before a user ever sees it.

M275 is assigned the `scripts` crate and the roadmap forbids editing
`.github/workflows/ci.yml` from this milestone, so the job is specified here
and lands in CI as its own change:

```yaml
  templates:
    name: project templates (M275)
    runs-on: ubuntu-latest
    steps:
      - uses: actions/checkout@v7
        with:
          persist-credentials: false
      - uses: ./.github/actions/linux-deps
      - name: Install Rust (rust-toolchain.toml)
        run: rustup show active-toolchain
      - uses: Swatinem/rust-cache@v2
      - name: Install cargo-generate
        run: cargo install cargo-generate --locked
      - name: Generate and check each template
        run: |
          set -euo pipefail
          mkdir -p /tmp/alacer-templates
          for kind in counter todo dashboard; do
            cargo generate --path "templates/$kind" \
              --name "smoke-$kind" \
              --destination /tmp/alacer-templates \
              --vcs none \
              --define alacer_path="$GITHUB_WORKSPACE"
            (cd "/tmp/alacer-templates/smoke-$kind" && cargo check --all-targets)
          done
```

Locally the same loop runs with `alacer_path="$PWD"` from the repository
root.

## Consequences

- A new app starts from a runnable template sized to what it needs, not from
  the hot-reload demo or an empty directory.
- The three templates are the consumer's-eye compile check: they depend on
  the facade and the view crate only, so they catch a public-surface break
  that the workspace's own examples (which reach into `alacer_core` and
  `alacer_widgets` directly) can miss.
- The matrix is ordered by size, so reading the templates in order is a
  tutorial path: counter, then todo, then dashboard.
- **Not done here.** No `dx`-style dev server, no watcher: the templates are
  plain cargo projects. No template ships hot reload; that stays M274's
  `template/`. No CI edit in this milestone; the job above is the spec.
