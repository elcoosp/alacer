# Reproducible builds (M201, ADR-0270)

The recipe: `scripts/check_reproducible.sh` - two clean release builds of
`alacer --example counter` in independent target directories, the pinned
toolchain and lockfile, `CARGO_INCREMENTAL=0`, a fixed `SOURCE_DATE_EPOCH`,
and `--remap-path-prefix` for both the checkout and the target directory.
The two binaries are compared by sha256.

Recorded result (2026-12-23):

- **Host:** Apple M4, macOS 26 (aarch64-apple-darwin), 10 CPUs
- **Toolchain:** rustc 1.99.1 (2026-10-13), edition 2024
- **Run a:** sha256:de6109604770aa633978f077ade4af2fa78ddf29d3d00abc2c29da50208ba536
- **Run b:** sha256:de6109604770aa633978f077ade4af2fa78ddf29d3d00abc2c29da50208ba536
- **Verdict:** byte-identical.

The comparison is a same-host proof. A rebuild on a different OS or linker
version may still differ; the record labels what was and was not proven.
