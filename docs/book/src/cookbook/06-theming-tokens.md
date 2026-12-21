# Theming tokens

**Problem:** the app wants one theme vocabulary it can export (JSON for a
design tool, CSS for a docs site) and check for contrast, instead of
scattering colors through widgets.

**Solution:** `ThemeTokens` is the typed token table. It serializes to the
stable `alacer.theme-tokens` v1 JSON schema and to a `--alacer-*` CSS sheet,
and it audits its own color pairs against WCAG AA.

```rust
use alacer::core::theme::ThemeTokens;

let tokens = ThemeTokens::COMFORTABLE;
let css = tokens.to_css();
let json = tokens.to_json();
assert!(css.contains("--alacer-"));
assert!(json.contains("alacer.theme-tokens"));
// Audit the canon pair by pair instead of assuming it: `audit` returns the
// failures with their ratio and the AA minimum.
let _failures = tokens.audit();

let high = ThemeTokens::HIGH_CONTRAST;
assert!(high.assert_aa().is_ok());

println!("high contrast tokens: AA");
// => high contrast tokens: AA
```

**Gotchas**

- `audit()` returns the failing pairs with their ratio and the AA minimum;
  `assert_aa()` is the same check as a `Result` for a release gate. Print the
  failures, do not swallow them.
- The JSON schema is versioned. Treat it as an external contract before you
  rename a token.
- Tokens are values, not the runtime palette. To install a palette at run
  time, implement `ThemeSeam` and call `PassPipeline::set_theme`; the swap
  broadcasts `Change::PAINT` once.
- A swap that lands on the palette already installed answers `false` and
  streams nothing: the idle-frame property.

**See also:** [`crates/alacer-core/src/theme.rs`](../../../../crates/alacer-core/src/theme.rs)
owns both token sets and the audit, and
[`crates/alacer/examples/theme_export.rs`](../../../../crates/alacer/examples/theme_export.rs)
writes both exports and prints the audit.
