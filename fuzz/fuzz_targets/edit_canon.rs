#![no_main]

//! M172's fuzz target: random edit, selection, word, clipboard, undo and
//! IME sequences against the real editing canon, compared after every
//! step with an independent reference model.
//!
//! The input bytes decode into a bounded op program (insert/delete text,
//! move the caret, extend the selection, word motions, select-all,
//! copy/cut/paste through the in-memory clipboard seam, undo/redo, IME
//! preedit commit/cancel) driven against a real `TextInput` through the
//! headless harness. The shared decoder, model and oracle live in
//! `alacer_testing::edit_canon`, so this target and the M172
//! exit-criteria suite drive exactly the same invariant.

use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    if let Err(divergence) = alacer_testing::edit_canon::drive_bytes(data) {
        panic!("{divergence}");
    }
});
