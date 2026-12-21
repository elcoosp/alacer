#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]
//! The M182 seal's compile-fail corpus (G17's runner shape, the macro's
//! precedent at `crates/alacer-macro/tests/ui.rs`): one case per refusal
//! class the seal promises.
//!
//! - `sealed_trait_impl`: an external impl of a sealed trait is refused
//!   (`PaintSink` is sealed by `alacer_core::scene::sealed::Sealed`).
//! - `non_exhaustive_match`: an external match on a
//!   `#[non_exhaustive]` enum without a wildcard is refused
//!   (`ActionAsk`).
//!
//! Regenerate deliberately with
//! `TRYBUILD=overwrite cargo test -p alacer-testing --test m182_ui`,
//! then review every changed `.stderr` by hand before committing. The
//! `.stderr` files are toolchain-sensitive: they are pinned to the
//! workspace's toolchain (rust-toolchain.toml).

#[test]
fn ui() {
    let cases = trybuild::TestCases::new();
    cases.compile_fail("tests/ui_m182/*.rs");
}
