# i18n: a message with a plural

**Problem:** a count appears in a sentence ("1 item" / "3 items"), the app has
more than one locale, and string concatenation gets the grammar wrong.

**Solution:** put the message in a `MessageCatalog` with ICU's plural syntax,
resolve it for a `Locale`, and pass the count as a number argument. The plural
rules come from the assembly's ICU/CLDR data, installed by
`pipeline_default()`.

```rust
use alacer::core::l10n::{Arguments, Locale, MessageCatalog};

let _pipeline = alacer::pipeline_default();

let english = Locale::parse("en-US").expect("a literal tag");
let french = Locale::parse("fr").expect("a literal tag");
let catalog = MessageCatalog::new()
    .with(
        "cart",
        english.clone(),
        "{count, plural, one {# item} other {# items}}",
    )
    .with(
        "cart",
        french.clone(),
        "{count, plural, one {# article} other {# articles}}",
    );

let one = catalog
    .format(&english, "cart", &Arguments::new().number("count", 1.0))
    .text()
    .to_string();
let many = catalog
    .format(&english, "cart", &Arguments::new().number("count", 3.0))
    .text()
    .to_string();
let un = catalog
    .format(&french, "cart", &Arguments::new().number("count", 1.0))
    .text()
    .to_string();

assert_eq!(one, "1 item");
assert_eq!(many, "3 items");
assert_eq!(un, "1 article");
println!("{one} / {many} / {un}");
// => 1 item / 3 items / 1 article
```

**Gotchas**

- Plural categories are per locale: French uses `one` for zero as well as
  one, English does not. Never branch on `count == 1` by hand.
- The fallback chain is the locale's: a `fr-CA` reader reaches a message
  written under `fr`. Missing everywhere is an honest absence, not an empty
  sentence.
- `pipeline_default()` installs the plural and decimal implementations. In a
  headless test, create a pipeline (or install the seam yourself) before
  formatting.
- Placeholders are named, not positional: `{name}`, `{count}`.

**See also:** [`crates/alacer-core/src/l10n.rs`](../../../../crates/alacer-core/src/l10n.rs)
is the seam, and [`crates/alacer/examples/localized.rs`](../../../../crates/alacer/examples/localized.rs)
switches locale live and grows the plural count.
