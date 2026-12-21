# Packaging an app

**Problem:** the app runs from `cargo run`, and now it must ship as a binary
with an icon, metadata and a release story.

**Solution:** the app-side step is an ordinary release build with your
`WindowConfig` metadata (title, size, icon). The repository-side release
tooling is tracked by the roadmap, not invented here: name reservation and
docs.rs metadata (M193), the publish pipeline (M194), the first cut (M195),
docs.rs green (M196), and the per-OS packaging recipes (M216). The honest
state today is that `check_publish.py` is the packaging pre-flight that
exists.

```rust
use alacer::platform::Icon;

// The window/app icon is validated at the boundary: a malformed bitmap is
// an honest Err, never a panic.
let icon = Icon::from_rgba(vec![255, 191, 0, 255], 1, 1);
assert!(icon.is_ok());

println!("app icon: 1x1 RGBA accepted");
// => app icon: 1x1 RGBA accepted
```

**Gotchas**

- A desktop bundle is more than the binary: `.desktop` entry, icon, and on
  Linux a portal for dialogs. That is M216's work, and it is not in this tree
  yet.
- Publish order matters: the 12 crates form a DAG, so they go to crates.io in
  dependency order.
- Keep the release profile reproducible: a pinned toolchain and a committed
  lockfile.
- Do not claim a store or package format the repository does not build. Link
  the roadmap row instead.

**See also:** [`scripts/check_publish.py`](../../../../scripts/check_publish.py)
is the pre-flight, and [`docs/roadmap-production.md`](../../../../docs/roadmap-production.md)
§5 carries the packaging rows (M193–M196, M216).
