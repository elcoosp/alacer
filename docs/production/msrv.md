# MSRV policy (M163, gate G16)

- **Declared MSRV:** Rust **1.99** (edition 2024).
- **The contract:** `[workspace.package] rust-version = "1.99"` in `Cargo.toml`.
- **The pin:** `rust-toolchain.toml` (`channel = "1.99.1"`, minimal profile,
  `clippy` + `rustfmt`) so every contributor and CI job builds with the
  declared toolchain by default.
- **The gate (G16):** CI installs 1.99 and runs
  `cargo +1.99 check --workspace --all-features`. A change that needs a
  newer compiler fails there, not in a user's build.

## Why 1.99

Edition 2024 and the workspace's `resolver = "3"` (MSRV-aware dependency
resolution) set the floor; 1.99 is the first release the whole dependency
graph resolves under with `cargo update`. The resolver keeps the lockfile on
"the highest Rust 1.99 compatible version" of every dependency, so a routine
`cargo update` cannot silently raise the MSRV.

## Bump policy

- Raising the MSRV is a **minor** version bump (never a patch), announced in
  `CHANGELOG.md` and discussed in an issue first; it ships with the ADR or
  PR that justifies it and updates `Cargo.toml`, `rust-toolchain.toml`, this
  document, and the CI job in one commit.
- Lowering or keeping it: any PR that would break 1.99 must either avoid the
  feature or carry the bump decision explicitly.
- The supported-versions table lives in `SECURITY.md` once it lands (M199).
