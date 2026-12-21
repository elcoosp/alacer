# A native file dialog

**Problem:** the app needs the OS's own open/save panel (or an alert), not a
widget that imitates one.

**Solution:** build a `DialogRequest` and hand it to `NativeDialogs`. The
seam is synchronous by contract: on macOS the panel is an AppKit object that
must run on the main thread the event loop owns, so the call blocks while the
OS runs a nested modal loop. The outcome vocabulary keeps a dismissal named:
`DialogOutcome::Cancelled` is an answer, not an empty path.

```rust
use alacer::platform::{DialogRequest, FileFilter, NativeDialogs, OpenFile};

let request: DialogRequest = OpenFile::new("Open a note")
    .filter(FileFilter::new("Text", ["txt", "md"]))
    .multiple()
    .into();

let mut dialogs = NativeDialogs::new();
match dialogs.request(&request) {
    Ok(outcome) => println!("{} → {}", request.species(), outcome.species()),
    // Without the `dialogs` feature the backend refuses honestly.
    Err(error) => println!("{} → {error}", request.species()),
}
```

**Gotchas**

- The real panels need the `dialogs` feature (and a desktop session). The
  book build compiles the seam's model, not the OS adapter.
- Ask from the UI thread. The seam exists exactly because macOS cannot move
  the panel off it.
- Treat `Cancelled` as a first-class branch; never collapse it into "no
  path".
- `rfd` is the adopted core behind the seam. Do not import `rfd` types into
  app code; the seam's vocabulary is the contract.

**See also:** [`crates/alacer-platform/src/dialogs.rs`](../../../../crates/alacer-platform/src/dialogs.rs)
is the seam, and [`crates/alacer/examples/native_dialogs.rs`](../../../../crates/alacer/examples/native_dialogs.rs)
asks every request kind from a real window (`--features dialogs,tray`).
