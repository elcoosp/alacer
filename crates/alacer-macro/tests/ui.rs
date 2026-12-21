#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]
//! The `rsx!` compile-fail corpus (M164, G17): one UI case per distinct
//! error class the macro emits, each with its reviewed `.stderr`.
//!
//! The corpus is the macro's diagnostic contract made executable: a case
//! fails to compile for exactly the reason its name says, and the pinned
//! stderr is the message a user reads. Regenerate deliberately with
//! `TRYBUILD=overwrite cargo test -p alacer-macro --test ui`, then review
//! every changed `.stderr` by hand before committing.
//!
//! The `.stderr` files are toolchain-sensitive: they were generated with
//! the workspace's pinned toolchain (rust-toolchain.toml, 1.99.1).
//!
//! The class -> case mapping is the ADR's table
//! (docs/adr/ADR-0167-m164-scope.md); the m164 exit-criteria suite checks
//! this corpus stays in step with it.

#[test]
fn ui() {
    let cases = trybuild::TestCases::new();
    // The rsx! grammar's corpus (M164, ADR-0167) ...
    cases.compile_fail("tests/ui/*.rs");
    // ... and the derive's attribute surface (M188, ADR-0193), in one
    // harness: trybuild shares a target directory, so two parallel
    // harness binaries would race.
    cases.compile_fail("tests/ui_widget/*.rs");
}
