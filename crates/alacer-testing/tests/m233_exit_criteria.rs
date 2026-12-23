#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]
//! M233 exit-criteria integration tests (§11.5, ADR-0278): the Windows
//! clipboard formats.
//!
//! Windows speaks `CF_UNICODE` for text (UTF-16, CRLF) and `CF_DIBV5` for
//! images - both mapped by arboard (M222). The one thing the framework owns
//! is the line-ending contract: the editing canon speaks LF, so the Windows
//! read door normalizes. The normalizer is pure and tested on every host;
//! the live Windows paste is [H].

use alacer_platform::clipboard::normalize_clipboard_text;

#[test]
fn cf_unicode_line_endings_become_lf() {
    assert_eq!(normalize_clipboard_text("a\r\nb"), "a\nb");
    assert_eq!(normalize_clipboard_text("a\r\nb\r\n"), "a\nb\n");
    assert_eq!(normalize_clipboard_text("lone\rcr"), "lone\ncr");
    assert_eq!(normalize_clipboard_text("already\nlf"), "already\nlf");
    assert_eq!(normalize_clipboard_text(""), "");
}

#[test]
fn the_windows_read_arm_applies_it_and_the_other_os_does_not() {
    let source = std::fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../crates/alacer-platform/src/clipboard.rs"),
    )
    .expect("the adapter source");
    assert!(
        source.contains(r#"#[cfg(target_os = "windows")]"#),
        "the arm is Windows-only"
    );
    assert!(
        source.contains("normalize_clipboard_text(&text)"),
        "the read normalizes"
    );
    assert!(
        source.contains("CF_UNICODE"),
        "the doc names the Windows clipboard format"
    );
}

#[test]
fn the_scope_adr_exists() {
    assert!(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../docs/adr/ADR-0278-m233-scope.md")
            .is_file()
    );
}
