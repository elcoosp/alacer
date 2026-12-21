# Semver contract (M190, G15)

The public surface is the product: twelve crates ship as one family. This is
the policy the blocking API gate enforces, and the record of how the baseline
that gate compares against is accepted.

- **Gate:** `python3 scripts/check_semver.py` (G15, blocking).
- **Baseline:** `docs/production/api/<crate>.txt`, one listing per crate.
- **Checker suite:** `scripts/test_check_semver.py`.
- **Exit suite:** `crates/alacer-testing/tests/m190_exit_criteria.rs`.
- **Scope ADR:** `docs/adr/ADR-0215-m190-scope.md`.

## Pre-1.0 rules

The workspace is on the `0.x` line. Under semver a `0.x` minor may break, so:

- A **breaking change is a minor bump** (`0.17` → `0.18`), never a patch.
  `cargo-semver-checks` calls this a “major” update; in `0.x` that word means
  minor.
- A **patch** (`0.17.0` → `0.17.1`) is compatible by definition: no break
  class below may land in one.
- The deprecation runway still applies: being pre-1.0 shortens the
  consequences of a break, not the notice owed to users.
- At `1.0` the ordinary contract takes over: a break is a major bump. The
  baseline and this policy carry over unchanged; only the bump arithmetic
  changes.

## Breaking-change definition

A change is breaking when existing downstream code can stop compiling or can
change meaning. The classes below are the complete list this contract
recognizes; the id is the label a review cites.

| Id | Class | Examples |
| --- | --- | --- |
| **B1** | Removed or renamed public item | Deleting `Widget::width`; renaming a module, type, function, constant or re-export. |
| **B2** | Changed signature | Parameter added/removed/reordered/retyped, return type changed, generic parameter or lifetime changed, `async`/`const`/`unsafe` changed, ABI changed. |
| **B3** | Added required trait method or associated item | A new `fn` without a default body, a new associated type/const without a default. A defaulted method is not this class. |
| **B4** | Narrowed enum | Removing a variant; adding a variant to an **exhaustive** enum (downstream matches stop covering); turning a variant into a struct variant or changing its fields. Adding a variant to a `#[non_exhaustive]` enum is not breaking. |
| **B5** | Changed trait bound | Adding a bound a downstream implementor must now satisfy, removing a bound consumers relied on, changing a supertrait, or changing an associated-type bound. |
| **B6** | MSRV bump | Raising the minimum supported Rust version. This is a **minor** change, never a patch, and it is announced in `README`, `docs/production/msrv.md` and the release notes. |
| **B7** | Changed struct shape | Removing/renaming a public field, changing a field type, adding a field to a struct consumers construct literally, or adding `#[non_exhaustive]` to such a struct. Adding a field to an already `#[non_exhaustive]` struct is not breaking. |
| **B8** | Sealed or removed implementation surface | Sealing a previously open trait, removing a public impl or a blanket impl users relied on, removing a public trait object's vtable method, changing a public type's layout contract. |

Not breaking, and allowed in a minor:

- adding a new public item, module, crate-level re-export or impl;
- adding a variant to a `#[non_exhaustive]` enum, or a field to a
  `#[non_exhaustive]` struct;
- adding a **defaulted** trait method or associated item;
- marking an item `#[deprecated]` (the deprecation itself is the notice, not
  the break);
- documentation, error-message and performance changes.

The `#[non_exhaustive]` classification itself is M182's: a type marked there
as exhaustive is a decision table, and a new variant is B4 on purpose.

## Deprecation runway

A break is announced for **at least one minor release** before it ships:

1. Mark the item `#[deprecated(since = "0.N.0", note = "...")]`, with the note
   naming the replacement and the earliest removal minor.
2. Keep the old item working for the whole runway: same behavior, same
   signature. A deprecation that already changes behavior is the break.
3. Remove or change it no earlier than the next minor. In the same release,
   the CHANGELOG's breaking section names it.
4. A break with no possible runway (a security hole, a soundness bug, an
   item that cannot be kept compiling) is accepted only with an ADR that
   says why, and it still gets a minor bump.

## The baseline: the last accepted API state

The gate compares against **the last accepted API state**, not the last
release tag. The tag `v0.17.0` predates the M0–M182 architecture work; the
M162 report (`docs/production/semver-baseline.md`) recorded its breaks, and
they are accepted history, not open findings. Re-litigating them on every PR
would make the gate fail forever and teach the team to ignore it.

### Format

- One file per workspace crate: `docs/production/api/<crate>.txt`.
- Plain text, one public item per line, sorted and de-duplicated, trailing
  whitespace stripped. This is the `cargo public-api --simplified` listing.
- Generated by `scripts/check_semver.py` from:

  ```bash
  cargo public-api -p <crate> --simplified
  ```

- Provenance of the committed baseline: cargo-public-api 0.53.0, rustc
  1.99.1 (edition 2024), macOS 26 (darwin, aarch64), 2026-12-21.
- The listings are a build product of the pinned toolchain, not hand-edited
  text. If the format changes with a tool upgrade, the whole baseline is
  regenerated in one reviewed commit.

### Accepting a new baseline

The baseline is re-accepted **only** by an explicit step in a reviewed PR:

```bash
python3 scripts/check_semver.py --accept
```

The PR must:

- state which break it accepts, its class id (B1–B8), and why the
  deprecation runway was not enough;
- include the baseline diff as the review artifact (the removed lines are
  the break);
- carry a CHANGELOG entry, and an ADR when the break has no runway.

CI never runs `--accept`. A green run with an unchanged baseline is the
normal state; a baseline update is always visible in the diff.

### Recorded history: `v0.17.0` → the M190 baseline

The first baseline was taken at M190, after the architecture work. The
breaks the M162 report recorded against `v0.17.0` are accepted here, once:

| Crate | Recorded finding (M162) | Class |
| --- | --- | --- |
| `alacer-core` | 7 major checks: removed/renamed items, added variants | B1, B4 |
| `alacer-inspect` | 5 major checks: removed/renamed wire items | B1 |
| `alacer-platform` | 3 major checks: removed/renamed items, enum changes | B1, B4 |
| `alacer-testing` | 3 major checks: removed/renamed harness items | B1 |
| `alacer-layout` | 1 major check | B1 |
| `alacer-render` | 1 major check | B1 |
| `alacer-view` | 1 major check: `PropValue` gained variants | B4 |
| `alacer-widgets` | 1 major check: `ListHandle::state`, `DataTableHandles::with_rows` | B1 |

`alacer`, `alacer-a11y`, `alacer-macro` and `alacer-text` reported no
required update. The `PropValue` class is now structurally prevented where
M182 sealed the type; the rest were intentional moves recorded in their
milestone ADRs. No entry here is pending: this table is the acceptance.

## The gate

`scripts/check_semver.py` regenerates the current surface for all twelve
crates and diffs it against the baseline:

- a baseline item that is **gone** fails the gate (B1, B2 and any removal
  inside B4/B7/B8 appear this way);
- a **new** item is printed but passes (additions are not breaking);
- a missing baseline file fails rather than passing silently.

What the text diff cannot decide alone is documented, not hidden: whether a
newly added trait method has a default body (B3), and whether a new enum
variant lands on an exhaustive enum (B4). Those are review classes; the
on-demand full-class report is:

```bash
cargo semver-checks --baseline-rev v0.17.0 --workspace
```

Its verdicts are read against the accepted-history table above, so it is a
signal for B3/B4, not the gate. The gate is the baseline diff.

## CI job

Replaces the advisory `semver` job in `.github/workflows/ci.yml`:

```yaml
  semver:
    name: semver (G15, M190)
    runs-on: ubuntu-latest
    steps:
      - uses: actions/checkout@v7
        with:
          persist-credentials: false
          fetch-depth: 0
      - uses: ./.github/actions/linux-deps
      - name: Install Rust (rust-toolchain.toml)
        run: rustup show active-toolchain
      - uses: Swatinem/rust-cache@v2
      - name: cargo-public-api
        run: cargo install cargo-public-api --version 0.53.0 --locked
      - name: The accepted baseline is not broken (G15)
        run: python3 scripts/check_semver.py
      - name: Unit-test the baseline checker
        run: python3 -m unittest scripts.test_check_semver
```

No `continue-on-error`: a removed or changed public item fails the PR.

## Reproduce

```bash
# check (regenerates all twelve surfaces, ~20 s warm)
python3 scripts/check_semver.py

# unit suite
python3 scripts/test_check_semver.py

# exit criteria
cargo test -p alacer-testing --test m190_exit_criteria
```
