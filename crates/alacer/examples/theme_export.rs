//! Theme token export and contrast audit (M277, ADR-0220): the typed
//! [`ThemeTokens`] table serialized two ways and checked against WCAG AA.
//!
//! The demo writes the stable JSON schema (`alacer.theme-tokens` v1) and the
//! CSS custom-property sheet to the system temp directory, then audits the
//! canon palette pair by pair and the high-contrast variant beside it.
//!
//! ```sh
//! cargo run -p alacer --example theme_export
//! ```

use alacer_core::theme::ThemeTokens;
use std::fs;
use std::path::Path;

/// Writes one export and prints where it landed.
fn write(path: &Path, contents: &str) -> Result<(), Box<dyn std::error::Error>> {
    fs::write(path, contents)?;
    println!("wrote {}", path.display());
    Ok(())
}

/// Prints one palette's audit: every failing pair, then the verdict.
fn print_audit(name: &str, tokens: &ThemeTokens) {
    println!("\n{name}:");
    let failures = tokens.audit();
    if failures.is_empty() {
        println!("  every required pair meets AA");
    }
    for (pair, ratio, minimum) in failures {
        println!("  FAIL {pair}: {ratio:.2}:1 (AA needs {minimum:.2}:1)");
    }
    match tokens.assert_aa() {
        Ok(()) => println!("  verdict: AA"),
        Err(failed) => println!("  verdict: {} pair(s) below AA", failed.len()),
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let tokens = ThemeTokens::COMFORTABLE;
    let directory = std::env::temp_dir();
    write(&directory.join("alacer-theme.json"), &tokens.to_json())?;
    write(&directory.join("alacer-theme.css"), &tokens.to_css())?;

    print_audit("canon palette", &tokens);
    print_audit("high-contrast palette", &ThemeTokens::HIGH_CONTRAST);
    Ok(())
}
