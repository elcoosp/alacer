//! The platform seam (M186, architecture §12, ADR-0197): the thin trait the
//! frame loop needs from the OS, with stock winit as one implementation.
//!
//! Three traits divide the seam:
//!
//! - [`Platform`] — the loop's own operations: open the window, run the
//!   event loop with a driver callback, hand out the clipboard, attach the
//!   hot-reload wake channel.
//! - [`PlatformWindow`] — the window the loop drives: request a redraw,
//!   answer its extent and scale factor (the DPI query), apply the IME and
//!   cursor deltas, resize the present target, and present a frame.
//! - [`PlatformDriver`] — the app's side: normalized events in, frame work
//!   out. [`crate::AlacerApp`] implements it; a mock platform drives it
//!   headlessly, proving the loop is not winit-shaped.
//!
//! The winit implementation ([`crate::WinitPlatform`]) is the default, so
//! `AlacerApp::new(..).run()` keeps its old signature. Reaching the native
//! window/handle for embedding rides [`PlatformWindow::window_handle`] and
//! [`PlatformWindow::display_handle`] (the `raw-window-handle` escape
//! hatch, documented in ADR-0197).

use crate::{
    MenuAction, MenuModel, MonitorId, MonitorList, PatchChannel, PlatformError, PlatformEvent,
    WindowConfig,
};
use alacer_core::clipboard::ClipboardSeam;
use alacer_core::cursor::CursorStyle;
use alacer_core::events::{ImeEvent, KeyEvent, MouseButton};
use alacer_core::geom::{Point, Rect, Vector};
use alacer_core::passes::FrameReport;
use alacer_text::ThreadLocalGlyphSource;
use raw_window_handle::{HandleError, RawDisplayHandle, RawWindowHandle};
use std::rc::Rc;

/// The OS operations the frame loop needs (architecture §12).
///
/// The trait is object-safe: a consumer can hold a `Box<dyn Platform>` (or,
/// as [`crate::AlacerApp`] does, be generic over a concrete one with
/// [`crate::WinitPlatform`] as the default). Methods are deliberately few:
/// every one is an operation the current loop performs, not a guess at what
/// a future platform might want.
pub trait Platform {
    /// Opens (or reconfigures) the platform's window for `config`.
    ///
    /// winit can only create a window from inside the event loop's
    /// `resumed`, so [`crate::WinitPlatform`] records the config here and
    /// creates the window when the loop starts. A mock creates it eagerly.
    ///
    /// # Errors
    ///
    /// [`PlatformError`] when the window cannot be opened or its present
    /// target cannot be built.
    fn open_window(&mut self, config: &WindowConfig) -> Result<(), PlatformError>;

    /// Runs the event loop, driving `driver` until the loop exits.
    ///
    /// This is the whole callback contract: the platform owns when events
    /// arrive, the driver owns what they mean. winit runs its
    /// `ApplicationHandler`; a mock runs a scripted sequence.
    ///
    /// # Errors
    ///
    /// [`PlatformError`] when the loop fails to start or run.
    fn run(&mut self, driver: &mut dyn PlatformDriver) -> Result<(), PlatformError>;

    /// The clipboard engine this platform provides.
    ///
    /// The app installs it into the core clipboard seam at assembly
    /// (ADR-0020): widgets never depend on the platform, only on the seam.
    fn clipboard(&self) -> Rc<dyn ClipboardSeam>;

    /// Attaches the hot-reload patch channel (§13.2, ADR-0010).
    ///
    /// The default ignores it: a platform with no wake-up channel (a mock,
    /// a single-threaded embedder) simply never receives patch events.
    fn attach_patch_channel(&mut self, _channel: PatchChannel) {}

    /// Attaches the native menubar model (M220, M231; ADR-0241, ADR-0252).
    ///
    /// The default ignores it: only a platform with a native menubar
    /// consumes the tree. [`crate::WinitPlatform`] installs it on macOS and
    /// Windows when the `native-menu` feature rides; every other target
    /// keeps the model as the in-app vocabulary it already is.
    fn attach_menu(&mut self, _menu: MenuModel) {}
}

/// The window the loop drives: the OS-facing half of the seam.
///
/// [`PlatformWindow::window_handle`] and [`PlatformWindow::display_handle`]
/// are the escape hatch: a consumer that needs the native window (embedding,
/// a custom surface, a platform integration the trait does not name) reads
/// the `raw-window-handle` values rather than downcasting to winit.
pub trait PlatformWindow {
    /// Asks the OS to deliver a redraw.
    fn request_redraw(&self);

    /// The window's inner extent in physical pixels.
    fn inner_size(&self) -> (u32, u32);

    /// The windowing system's scale factor (the DPI query): logical pixels
    /// times this are physical.
    fn scale_factor(&self) -> f64;

    /// The OS's appearance fact for the window: `Some(true)` is dark,
    /// `Some(false)` light, `None` when the platform reports none.
    fn theme(&self) -> Option<bool>;

    /// Shows or hides the window.
    fn set_visible(&self, visible: bool);

    /// Enables or disables IME composition.
    fn set_ime_allowed(&self, allowed: bool);

    /// Anchors the IME candidate window at `caret`, in **logical** window
    /// coordinates (the pipeline's space, ADR-0225). The implementation
    /// converts to the window's physical pixels at this boundary (M247,
    /// ADR-0232).
    fn set_ime_cursor_area(&self, caret: Rect);

    /// Applies the resolved cursor shape.
    fn set_cursor(&self, style: CursorStyle);

    /// Resizes the present target (the surface / framebuffer).
    fn resize(&mut self, width: u32, height: u32);

    /// Presents one frame of `report` at `width` × `height`.
    ///
    /// The damage ladder (§9.3) lives behind this method: a NONE frame
    /// presents nothing, a FULL frame re-renders, a partial frame repaints
    /// the damage. `glyph_source` is the text seam's rasterizer side.
    fn present(
        &mut self,
        report: &FrameReport,
        width: u32,
        height: u32,
        glyph_source: &mut ThreadLocalGlyphSource,
    );

    /// The native window handle (the `raw-window-handle` escape hatch).
    ///
    /// # Errors
    ///
    /// [`HandleError`] when the platform has no handle to give.
    fn window_handle(&self) -> Result<RawWindowHandle, HandleError>;

    /// The native display handle (the `raw-window-handle` escape hatch).
    ///
    /// # Errors
    ///
    /// [`HandleError`] when the platform has no handle to give.
    fn display_handle(&self) -> Result<RawDisplayHandle, HandleError>;

    /// The native window as a dialog owner (M232): the parent handle
    /// `rfd` attaches its panels to on Windows (`IFileDialog::Show`'s
    /// `HWND`), macOS (the sheet's window) and the XDG portal.
    ///
    /// The default answers `None`: a platform with no native window (a
    /// mock, a headless host) has nothing to own a dialog.
    /// [`crate::WinitPlatform`] answers the live window, so a
    /// [`NativeDialogs`](crate::NativeDialogs) request made while a window
    /// exists rides it.
    fn dialog_owner(&self) -> Option<crate::dialogs::DialogOwner> {
        None
    }

    /// The monitors as the platform last saw them (M215, ADR-0266).
    ///
    /// `winit` 0.30 has no monitor-hotplug event, so this is a polled fact:
    /// the platform refreshes the list on resume, on every window move or
    /// resize, and through [`refresh_monitors`](Self::refresh_monitors). The
    /// default is the empty list: a platform with no monitor concept (a mock,
    /// a headless host) is honest about it.
    fn monitors(&self) -> MonitorList {
        MonitorList::default()
    }

    /// The monitor the window currently sits on, as of the last refresh.
    ///
    /// The default answers `None` (no monitor model).
    fn current_monitor(&self) -> Option<MonitorId> {
        None
    }

    /// Re-queries the OS for the monitor list and returns the reconciled
    /// model (M215, ADR-0266).
    ///
    /// The explicit refresh door: because hotplug has no event, a long-lived
    /// app polls here at its own cadence; the platform also refreshes on the
    /// move/resize events it already receives. [`monitors`](Self::monitors)
    /// reads the model without polling. The default returns the empty list.
    fn refresh_monitors(&mut self) -> MonitorList {
        self.monitors()
    }
}

/// The app's side of the seam for N windows (M213, ADR-0258): the platform
/// addresses one window's driver at a time and tells the app when one closes.
///
/// Each window keeps its own [`PlatformDriver`] (its pipeline, focus, a11y
/// sink, damage). The app behind this trait owns the windows and their
/// order; the platform owns the native windows and routes events.
pub trait MultiWindowDriver {
    /// The number of windows still open.
    fn window_count(&self) -> usize;

    /// The per-window driver at `index` (0-based, the opening order).
    ///
    /// # Panics
    ///
    /// A platform only asks for indexes it was told about by
    /// [`window_count`](Self::window_count); an out-of-range ask is the
    /// platform's bug.
    fn window_driver(&mut self, index: usize) -> &mut dyn PlatformDriver;

    /// The platform closed window `index`: the app drops its pipeline and
    /// view state. Answers `true` when it was the last window, so the loop
    /// knows to exit.
    fn window_closed(&mut self, index: usize) -> bool;
}

/// A platform that can run more than one window in one event loop (M213,
/// ADR-0258).
///
/// Kept beside [`Platform`] rather than folded into it so the single-window
/// contract (and every embedder implementing it) stays exactly the trait it
/// was: the multi-window door is opt-in, and `AppBuilder::run_windows_on`
/// names it.
pub trait MultiWindowPlatform {
    /// Runs the event loop for an app with N windows, routing each window's
    /// events to its own [`PlatformDriver`].
    ///
    /// # Errors
    ///
    /// [`PlatformError`] when the loop fails to start or run.
    fn run_windows(&mut self, driver: &mut dyn MultiWindowDriver) -> Result<(), PlatformError>;
}

/// The app's side of the seam: normalized events in, frame work out.
///
/// [`crate::AlacerApp`] is the one production implementation. The methods
/// carry only `alacer-core` vocabulary (no winit types), so a custom
/// platform never has to know the windowing library.
pub trait PlatformDriver {
    /// The window exists and is visible: install opening facts and ask for
    /// the first frame.
    fn resumed(&mut self, window: &mut dyn PlatformWindow);

    /// The window's extent changed (the present target is already resized).
    fn resized(&mut self, window: &mut dyn PlatformWindow, width: u32, height: u32);

    /// Render and present one frame.
    fn redraw(&mut self, window: &mut dyn PlatformWindow);

    /// The OS appearance flipped.
    fn theme_changed(&mut self, dark: bool);

    /// The pointer moved to `position` (physical pixels).
    fn cursor_moved(&mut self, position: Point);

    /// The pointer left the window.
    fn cursor_left(&mut self, window: &mut dyn PlatformWindow);

    /// A mouse button changed state.
    fn mouse_input(&mut self, pressed: bool, button: MouseButton);

    /// The wheel scrolled by `delta` pixels.
    fn wheel(&mut self, delta: Vector);

    /// A mapped key event.
    fn key(&mut self, event: KeyEvent);

    /// A mapped IME event.
    fn ime(&mut self, event: ImeEvent);

    /// A user event from the loop (the hot-reload patch today).
    fn user_event(&mut self, event: PlatformEvent);

    /// A native menu item was chosen (M220, ADR-0241).
    ///
    /// The provided default ignores it: an app with no menubar handler is a
    /// legitimate app. [`crate::AlacerApp`] forwards it to the installed
    /// [`crate::MenuDispatcher`], the same handler the keymap chords call.
    fn menu(&mut self, _action: MenuAction) {}

    /// The loop is idle: ask for a redraw if the app owes one.
    fn about_to_wait(&mut self, window: &mut dyn PlatformWindow);

    /// The full accessibility tree an assistive technology asked for.
    fn initial_tree(&mut self) -> Option<accesskit::TreeUpdate>;

    /// One accessibility action request.
    fn a11y_action(&mut self, request: &accesskit::ActionRequest);

    /// The accessibility updates produced since the last frame.
    fn a11y_updates(&mut self) -> Vec<accesskit::TreeUpdate>;
}
