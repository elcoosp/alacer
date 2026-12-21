# ADR-0210: M184 scope — the feature powerset is a gate, and hot-reload is the only door to subsecond

- **Status:** Accepted (2026-12-21)
- **Implements:** `docs/roadmap-production.md` §5, row M184 (release train R5) — G20: `cargo hack --feature-powerset` on facade/platform/core; hot-reload off ⇒ no subsecond in the tree
- **Builds on:** ADR-0040 (the backend feature matrix), ADR-7 (§13.2, hot reload), ADR-9 (workspace and discipline), ADR-0186 (the public-surface audit)
- **Companion suite:** `crates/alacer-testing/tests/m184_exit_criteria.rs`

## Context

The workspace has nine declared features across the three crates this row
names: five on the facade (`alacer`), three on the platform
(`alacer-platform`), one on the core (`alacer-core`). G6 (the backend
feature matrix) checks a hand-written list of five shapes on the platform
and the facade. A hand-written list is a promise to keep itself complete:
a feature added later compiles alone or it does not, and nothing notices
until someone thinks to add it to the list.

Two properties were never checked as properties:

- **Every combination compiles.** Both backends on, either alone, neither,
  hot-reload beside each, `ci-bundle`, `fast-arena` on and off. The code is
  written with `#[cfg]` arms for exactly these shapes (the platform's
  `Backend` selection, the facade's `hot` module), and a `cfg` arm that no
  job builds is dead weight that can rot.
- **The optional dependency is reachable only through its feature.**
  `subsecond` is the hot-reload runtime. If it leaks into the normal
  dependency graph of a build without `hot-reload`, the feature is a lie:
  the runtime is linked, the tree is heavier, and "hot reload off" costs
  the same as on.

## Decision

### 1. The feature matrix

The checked set is exactly the declared set: every feature below appears
in at least one combination that `cargo hack --feature-powerset` compiles.
`In the powerset` = `yes` means it is in the compiled set; a feature that
were instead only valid beside another would read `no` and name its partner
in the last column. There are no mutually exclusive pairs: both backends
together are the default, and `ci-bundle` is the composite of the three
non-default features, so every subset is a legal build.

| Crate | Feature | Enables | In the powerset | Mutually exclusive with |
| --- | --- | --- | --- | --- |
| alacer | default | backend-wgpu, backend-softbuffer | yes | none |
| alacer | backend-wgpu | alacer-platform/backend-wgpu | yes | none |
| alacer | backend-softbuffer | alacer-platform/backend-softbuffer | yes | none |
| alacer | hot-reload | dep:subsecond | yes | none |
| alacer | native-menu | alacer-platform/native-menu | yes | none |
| alacer | dialogs | alacer-platform/dialogs | yes | none |
| alacer | tray | alacer-platform/tray | yes | none |
| alacer | ci-bundle | backend-wgpu, backend-softbuffer, hot-reload | yes | none |
| alacer-platform | default | backend-wgpu, backend-softbuffer | yes | none |
| alacer-platform | backend-wgpu | dep:wgpu | yes | none |
| alacer-platform | backend-softbuffer | dep:softbuffer | yes | none |
| alacer-platform | native-menu | dep:muda (macOS menubar only) | yes | none |
| alacer-platform | dialogs | dep:rfd | yes | none |
| alacer-platform | tray | dep:tray-icon | yes | none |
| alacer-core | fast-arena | dep:tree_arena | yes | none |

The exit suite parses this table and the three manifests: a declared
feature missing from the table fails, a table row naming an undeclared
feature fails, and a row that is not `yes` must name its exclusive partner.

### 2. The combinations checked

The exact command, run on the pinned toolchain with cargo-hack 0.6.48:

```sh
cargo hack check --feature-powerset -p alacer -p alacer-platform -p alacer-core
```

19 combinations, all green:

- `alacer` (12): the empty set; `default`; `default,hot-reload`;
  `backend-softbuffer`; `backend-wgpu`; both backends; `ci-bundle`;
  `ci-bundle,default`; `hot-reload`; each backend with `hot-reload`; both
  backends with `hot-reload`.
- `alacer-core` (2): the empty set; `fast-arena`.
- `alacer-platform` (5): the empty set; `default`; `backend-softbuffer`;
  `backend-wgpu`; both backends.

`cargo hack --feature-powerset` does not re-test a set that is a subset of
a composite feature already tested (the `ci-bundle` superset), and does not
test the full set (that is `--all-features`, which G2 already builds).
Adding `--workspace` to the same command (as the roadmap text spells it)
expands the run to all twelve members, 29 combinations, also green; CI uses
the three-crate form so a failure names the crate this gate owns.

No combination was broken, so nothing was fixed and no feature was
weakened to go green.

### 3. The subsecond proof

`subsecond` is declared `optional = true` in the workspace dependencies and
in the facade, and exactly one feature names it: `hot-reload =
["dep:subsecond"]`. The tree proves the wiring:

```text
$ cargo tree -p alacer --no-default-features -e normal | grep subsecond
(no output; grep exits 1)

$ cargo tree -p alacer --no-default-features --features hot-reload -e normal | grep subsecond
└── subsecond v0.7.10
    ├── subsecond-types v0.7.10
```

The first command is the contract: hot-reload off, no `subsecond` anywhere
in the normal graph. The second is the control that keeps the first from
passing vacuously (a renamed package would make both empty). `-e normal`
excludes build and dev dependencies; the facade's dev-dependency on
`tracing` is unaffected, and the platform and core manifests never mention
`subsecond` at all.

### 4. The G20 job

Lands in `.github/workflows/ci.yml` beside the backend matrix job (G6):

```yaml
  feature-powerset:
    name: feature powerset (M184, G20)
    runs-on: ubuntu-latest
    steps:
      - uses: actions/checkout@v7
        with:
          persist-credentials: false
      - uses: ./.github/actions/linux-deps
      - name: Install Rust (rust-toolchain.toml)
        run: rustup show active-toolchain
      - uses: Swatinem/rust-cache@v2
      - name: Install cargo-hack
        run: cargo install cargo-hack --locked
      - name: Every feature combination compiles
        run: cargo hack check --feature-powerset -p alacer -p alacer-platform -p alacer-core
      - name: hot-reload off ⇒ no subsecond in the tree
        run: |
          ! cargo tree -p alacer --no-default-features -e normal | grep subsecond
          cargo tree -p alacer --no-default-features --features hot-reload -e normal | grep -q 'subsecond v'
```

The negative step is `! … | grep`, so a `subsecond` line fails the job; the
positive step is the non-vacuity control. `pipefail` is not needed because
each line's exit status is the pipeline's last command.

## Consequences

- Adding a feature to any of the three crates extends G20 automatically;
  adding it without a table row fails the exit suite, so the ADR and the
  manifests stay in step.
- A `subsecond` leak outside `hot-reload` fails CI even if it compiles:
  the assertion is on the tree, not on the build.
- The powerset is a compile check, not a test run: it proves each shape
  type-checks (all targets are still built by G2 with `--all-features`),
  and it does not replace the backend matrix's runtime refusal tests.
- **Not done here.** No change to `.github/workflows/ci.yml` in this
  commit (the job above is the milestone's deliverable, pasted by the
  packaging pass); no new feature; no change to the backend matrix.
