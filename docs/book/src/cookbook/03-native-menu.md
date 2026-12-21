# A native menu

**Problem:** the app wants the platform menubar, but the same commands must
also fire from keyboard chords, and the two tables must never drift.

**Solution:** build one `MenuModel` and route both sources through one
`MenuDispatcher`. `MenuDispatcher::bind` installs each action's chord into the
keymap under the action's id; the native adapter maps a menu click back to the
same id and calls `dispatch`. One command vocabulary, two sources.

```rust
use alacer::platform::menu::{MenuAction, MenuDispatcher, MenuModel};
use alacer_core::keymap::Keymap;

let model = MenuModel::standard("Alacer");
assert_eq!(model.submenus().len(), 3);
assert!(model.find(MenuAction::Quit).is_some());

let dispatcher = MenuDispatcher::new(|action| println!("action: {}", action.id()));
let mut keymap = Keymap::new();
dispatcher.bind(&mut keymap);
dispatcher.dispatch(MenuAction::Quit);

println!("menus: {}", model.submenus().len());
// => action: app.quit
// => menus: 3
```

**Gotchas**

- The model is toolkit-free and builds on every OS. Only the macOS adapter is
  behind the `native-menu` feature; everywhere else the chords still work.
- One dispatcher per app, shared by the keymap and the menubar. Two handlers
  is the drift the model exists to prevent.
- Menu actions are app commands, not widget events. Keep the handler small:
  write a signal or fire a patch channel.
- The live `NSMenu` leg is a human check. The model is what the tests pin.

**See also:** [`crates/alacer-platform/src/menu.rs`](../../../../crates/alacer-platform/src/menu.rs)
is the vocabulary, and [`crates/alacer/examples/native_menu.rs`](../../../../crates/alacer/examples/native_menu.rs)
shows the menubar and the chords logging the same action id.
