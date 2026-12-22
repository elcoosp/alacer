#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]
//! M232 exit criteria (ADR-0253): Windows dialogs and tray.
//!
//! - the owner-window handle reaches the dialog backend on every request,
//!   including one the platform fills into the slot after the handle exists;
//! - the dialog and tray **models** are shared with macOS, not duplicated: no
//!   `cfg(target_os)` forks the model, and the OS split stays inside `rfd`
//!   and `tray-icon`;
//! - the Windows-specific handling is behind the right `cfg`: the tray's
//!   tooltip cut is the one `cfg(target_os = "windows")` arm, and the dialog
//!   adapter parents every panel through the shared `DialogOwner`;
//! - the Windows notification-area tooltip limit is modeled and cut at a
//!   `char` boundary;
//! - the record labels the live Windows leg UNVERIFIED with the exact ask.
//!
//! The live leg (a real `IFileDialog` / `TaskDialogIndirect` and a real
//! notification-area icon) is `[HW]`: it needs a Windows host, so nothing
//! here opens a panel or shows an icon.

use std::cell::RefCell;
use std::fs;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use alacer_platform::{
    DialogBackend, DialogError, DialogOutcome, DialogOwner, DialogRequest, NativeDialogs, OpenFile,
    TrayConfig, TrayMenu, WINDOWS_TOOLTIP_UTF16_LIMIT,
};
use raw_window_handle::{
    DisplayHandle, HandleError, HasDisplayHandle, HasWindowHandle, WindowHandle,
};

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .expect("the workspace root is reachable from the testing crate")
}

fn read(relative: &str) -> String {
    let path = repo_root().join(relative);
    fs::read_to_string(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()))
}

// ----------------------------------------------------------------------
// 1. The owner handle threads into every request.
// ----------------------------------------------------------------------

/// A stand-in native window: no real handle, so the delegation answers the
/// honest error (the shape a mock platform gives).
struct FakeWindow;

impl HasWindowHandle for FakeWindow {
    fn window_handle(&self) -> Result<WindowHandle<'_>, HandleError> {
        Err(HandleError::Unavailable)
    }
}

impl HasDisplayHandle for FakeWindow {
    fn display_handle(&self) -> Result<DisplayHandle<'_>, HandleError> {
        Err(HandleError::Unavailable)
    }
}

#[test]
fn the_owner_slot_threads_the_window_into_every_request() {
    /// Records whether each request had an owner attached.
    struct OwnerFake {
        seen: Rc<RefCell<Vec<bool>>>,
    }

    impl DialogBackend for OwnerFake {
        fn set_owner(&mut self, owner: Option<&DialogOwner>) {
            self.seen.borrow_mut().push(owner.is_some());
        }

        fn request(&mut self, _request: &DialogRequest) -> Result<DialogOutcome, DialogError> {
            Ok(DialogOutcome::Cancelled)
        }

        fn name(&self) -> &'static str {
            "owner-fake"
        }
    }

    let seen = Rc::new(RefCell::new(Vec::new()));
    let mut dialogs = NativeDialogs::with_backend(OwnerFake {
        seen: Rc::clone(&seen),
    });
    let slot = dialogs.owner_slot();
    let request = DialogRequest::from(OpenFile::new("Open"));

    // Before the window exists there is no owner: the backend must see the
    // absence, not a guess.
    dialogs.request(&request).unwrap();

    // The platform fills the slot when the window is created (resumed), and
    // the next request picks it up.
    let owner = DialogOwner::new(FakeWindow);
    assert!(matches!(
        owner.window_handle(),
        Err(HandleError::Unavailable)
    ));
    *slot.borrow_mut() = Some(owner);
    dialogs.request(&request).unwrap();

    // The direct setter writes the same slot.
    dialogs.set_owner(DialogOwner::new(FakeWindow));
    dialogs.request(&request).unwrap();

    assert_eq!(*seen.borrow(), vec![false, true, true]);
}

// ----------------------------------------------------------------------
// 2. The model is shared with macOS, not duplicated.
// ----------------------------------------------------------------------

/// The source before the adopted core's adapter module: the model half.
fn model_half<'a>(source: &'a str, adapter: &str) -> &'a str {
    let end = source
        .find(adapter)
        .unwrap_or_else(|| panic!("{adapter} marks where the model ends"));
    &source[..end]
}

#[test]
fn the_models_are_shared_with_macos_not_duplicated() {
    let dialogs = read("crates/alacer-platform/src/dialogs.rs");
    let tray = read("crates/alacer-platform/src/tray.rs");

    // The model half is OS-blind: no cfg forks the request/outcome or the
    // menu/icon vocabulary per platform.
    let dialogs_model = model_half(&dialogs, "mod rfd_backend");
    let tray_model = model_half(&tray, "mod native");
    for (name, model) in [("dialogs", dialogs_model), ("tray", tray_model)] {
        assert!(
            !model.contains("target_os"),
            "{name}: the model is shared with macOS, not forked by target_os"
        );
        assert!(
            !model.contains("mod windows") && !model.contains("mod macos"),
            "{name}: one model module, not one per OS"
        );
    }

    // The OS split stays in the adopted cores: rfd picks IFileDialog vs
    // NSOpenPanel, tray-icon picks Shell_NotifyIcon vs NSStatusItem. Alacer's
    // dialog adapter carries no target_os at all.
    assert!(
        !dialogs.contains("#[cfg(target_os"),
        "dialogs: the OS split is rfd's, not the adapter's"
    );

    // The tray has exactly one Windows-specific arm: the tooltip cut.
    assert_eq!(
        tray.matches("#[cfg(target_os = \"windows\")]").count(),
        1,
        "tray: one Windows-specific arm, the tooltip cut"
    );
    assert!(
        tray.contains("config.windows_tooltip()"),
        "tray: the Windows arm applies the modeled cut"
    );
}

// ----------------------------------------------------------------------
// 3. The rfd adapter parents every panel through DialogOwner.
// ----------------------------------------------------------------------

#[test]
fn the_rfd_adapter_attaches_the_owner_to_every_panel() {
    let source = read("crates/alacer-platform/src/dialogs.rs");

    assert!(
        source.contains("impl HasWindowHandle for DialogOwner"),
        "DialogOwner is what rfd's set_parent requires"
    );
    assert!(
        source.contains("impl HasDisplayHandle for DialogOwner"),
        "rfd's set_parent requires both handle traits"
    );
    assert!(
        source.contains("fn set_owner(&mut self, _owner: Option<&DialogOwner>)"),
        "the backend trait carries the owner with a documented default"
    );
    assert!(
        source.matches(".set_parent(owner)").count() >= 3,
        "every file panel and alert is parented to the owner: {}",
        source.matches(".set_parent(owner)").count()
    );
    assert!(
        source.contains("WindowHandle::borrow_raw"),
        "the docs say why a raw handle is not accepted (unsafe)"
    );

    // The platform supplies it from the live window, through the M186 seam.
    let platform = read("crates/alacer-platform/src/platform.rs");
    assert!(
        platform.contains("fn dialog_owner(&self) -> Option<crate::dialogs::DialogOwner>"),
        "the platform seam answers the dialog owner"
    );
    let lib = read("crates/alacer-platform/src/lib.rs");
    assert!(
        lib.contains("DialogOwner::new(self.window.clone())"),
        "the winit platform hands the live window as the owner"
    );
    assert!(
        lib.contains("slot.replace(Some(owner))"),
        "the loop fills the app's slot when the window resumes"
    );
}

// ----------------------------------------------------------------------
// 4. The Windows tray tooltip limit is modeled, cut at a char boundary.
// ----------------------------------------------------------------------

fn tray_with_tooltip(tooltip: &str) -> TrayConfig {
    let icon = alacer_platform::TrayIcon::from_rgba(vec![0; 2 * 2 * 4], 2, 2).unwrap();
    TrayConfig::new(icon, TrayMenu::new()).tooltip(tooltip)
}

#[test]
fn the_windows_tray_tooltip_is_cut_at_the_notify_icon_data_limit() {
    // NOTIFYICONDATAW::szTip is 128 UTF-16 units.
    assert_eq!(WINDOWS_TOOLTIP_UTF16_LIMIT, 128);

    let long = tray_with_tooltip(&"a".repeat(300));
    let cut = long.windows_tooltip().unwrap();
    assert_eq!(cut.encode_utf16().count(), 128);
    assert_eq!(cut.len(), 128);

    // 64 non-BMP characters are exactly 128 units: kept whole.
    let emoji = "😀".repeat(64);
    assert_eq!(tray_with_tooltip(&emoji).windows_tooltip().unwrap(), emoji);

    // 127 ASCII + one emoji is 129 units: the emoji is dropped whole, never
    // as a lone surrogate (which tray-icon's own 128-unit cut can leave).
    let mut mixed = "a".repeat(127);
    mixed.push('😀');
    let cut = tray_with_tooltip(&mixed).windows_tooltip().unwrap();
    assert_eq!(cut, "a".repeat(127));
    assert!(cut.is_char_boundary(cut.len()));

    // No tooltip: nothing to show, nothing to cut.
    let icon = alacer_platform::TrayIcon::from_rgba(vec![0; 2 * 2 * 4], 2, 2).unwrap();
    assert_eq!(
        TrayConfig::new(icon, TrayMenu::new()).windows_tooltip(),
        None
    );
}

#[test]
fn the_tray_model_answers_on_this_host_too() {
    // The same model compiles and answers on macOS: the Windows limit is a
    // fact of the model, not a Windows-only module.
    let config = tray_with_tooltip("Alacer").title("Alacer");
    assert_eq!(config.windows_tooltip().unwrap(), "Alacer");
    assert_eq!(config.tooltip_text(), Some("Alacer"));
    assert!(config.opens_menu_on_left_click());
}

// ----------------------------------------------------------------------
// 5. The record labels the live leg.
// ----------------------------------------------------------------------

#[test]
fn the_record_labels_the_live_windows_leg() {
    let record = read("docs/production/windows-dialogs-tray.md");

    for fact in [
        "IFileOpenDialog",
        "IFileDialog",
        "COMDLG_FILTERSPEC",
        "default extension",
        "HWND",
        "Shell_NotifyIcon",
        "HICON",
        "HMENU",
        "message-only",
        "szTip",
    ] {
        assert!(
            record.contains(fact),
            "the record documents the Windows fact `{fact}`"
        );
    }

    assert!(record.contains("UNVERIFIED"), "the live leg is labeled");
    assert!(record.contains("Windows host"), "the hardware leg is named");
    // The exact ask, verbatim enough to act on.
    assert!(record.contains("run the example on Windows"));
    assert!(record.contains("open each panel"));
    assert!(record.contains("click the tray menu"));
}

#[test]
fn the_scope_adr_names_the_windows_facts() {
    let adr = read("docs/adr/ADR-0253-m232-scope.md");
    for fact in [
        "M232",
        "IFileDialog",
        "Shell_NotifyIcon",
        "DialogOwner",
        "UNVERIFIED",
    ] {
        assert!(adr.contains(fact), "the ADR names `{fact}`");
    }
}
