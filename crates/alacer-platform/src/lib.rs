// The M167 panic policy (ADR-0172): `unwrap`/`expect`/`panic!` are denied in
// library code, and inline test modules keep them for test ergonomics.
#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]

//! Alacer's platform: stock winit behind a thin seam (ADR-1 — never forked),
//! presenting through wgpu or softbuffer.
//!
//! §10.2 coalescing keeps input storms at one frame of work; §14.5 keeps the
//! main thread owning the frame loop. Idle is `ControlFlow::Wait` — zero CPU
//! between interactions (A7).

pub mod clipboard;
pub mod dialogs;
pub mod keys;
pub mod menu;
// The monitor model (M215, ADR-0266): the OS's monitor list as a reconciled
// fact and the frame-boundary scale rule. Pure: no winit type in the model.
pub mod monitor;
// The macOS system menubar (M220, ADR-0241): the native adapter exists only
// where the menubar is the OS's and the feature is on. Every other OS keeps
// the toolkit-free model in `menu` and gates this module off.
#[cfg(all(
    feature = "native-menu",
    any(target_os = "macos", target_os = "windows")
))]
pub mod native_menu;
pub mod platform;
// The recovery taxonomy and decision machine (M210, ADR-0257): pure words
// and budgets, shared by the wgpu backend and the headless exit suite.
pub mod recovery;
// The tray seam (M221, ADR-0242): the status item's model is this crate's,
// the `tray-icon` engine rides the `tray` feature.
pub mod tray;
// The backend features are true (M34, ADR-0040): each present path's
// module compiles only when its feature rides — a single-backend build
// (no wgpu, no softbuffer, or either alone) is a supported shape, not a
// latent breakage. With no backend compiled the platform still builds:
// the pipeline, the window plumbing, and the typed refusal at startup
// are the crate's whole surface then.
#[cfg(feature = "backend-softbuffer")]
pub mod softbuffer;
#[cfg(feature = "backend-wgpu")]
pub mod wgpu_backend;
// The headless readback twin (§9.3, Q8): same shader, same packing, an
// offscreen target and a `DownloadBuffer` readback — the cross-backend
// equivalence fuzz's GPU side, runnable on adapter-carrying CI machines.
#[cfg(feature = "backend-wgpu")]
pub mod wgpu_headless;

pub use dialogs::{
    Confirm, DialogAnswer, DialogBackend, DialogError, DialogOutcome, DialogOwner, DialogOwnerSlot,
    DialogRequest, FileFilter, Message, MessageButtons, MessageLevel, NativeDialogs, OpenFile,
    PickFolder, SaveFile,
};
pub use keys::{ime_cursor_utf16, map_ime_event, map_key, map_logical_key};
pub use menu::{MenuAction, MenuDispatcher, MenuEntry, MenuItemModel, MenuModel, SubmenuModel};
pub use monitor::{Monitor, MonitorDelta, MonitorId, MonitorList, MonitorSpec, PendingScale};
pub use platform::{
    CloseRequest, MultiWindowDriver, MultiWindowPlatform, Platform, PlatformDriver, PlatformWindow,
    WindowCommand, WindowState,
};
pub use recovery::{
    DeviceAction, DeviceLoss, LossSignal, PendingFrame, PresentOutcome, RecoveryState,
    SurfaceAction, SurfaceFault,
};
#[cfg(feature = "backend-softbuffer")]
pub use softbuffer::{SoftbufferPresenter, pixmap_to_argb};
pub use tray::{
    TrayBackend, TrayConfig, TrayEntry, TrayError, TrayEvent, TrayHost, TrayIcon, TrayItemId,
    TrayMenu, WINDOWS_TOOLTIP_UTF16_LIMIT,
};
#[cfg(feature = "backend-wgpu")]
pub use wgpu_backend::{BackendError, WgpuRenderer};
#[cfg(feature = "backend-wgpu")]
pub use wgpu_headless::HeadlessRenderer;

use accesskit_winit::{Adapter, Event as AccessKitEvent, WindowEvent as AccessKitWindowEvent};
use alacer_a11y::AccessKitSink;
use alacer_core::events::{ImeEvent, KeyEvent, MouseButton, PointerEvent};
// The frame tier's fact rides every backend shape and the no-backend
// one: the note site lives in the shared `render_frame` (the layout
// refusal is the tick's, not a backend's), so the imports are not
// feature-gated — the no-backend matrix compiles the same record
// (ADR-0077).
use alacer_core::damage::Damage;
use alacer_core::frame_refusal::note_frame_refusal;
use alacer_core::geom::{Point, Rect, ScaleFactor, Size, Vector};
use alacer_core::inspect::{FrameRefusalRecord, FrameRefusalSpecies};
use alacer_core::passes::{FrameReport, ImeRequest, PassPipeline};
use alacer_core::scene::SceneSnapshot;
use alacer_core::widget::EventResponse;
use alacer_text::{ThreadLocalGlyphSource, ThreadLocalTextSeam};
use raw_window_handle::{
    HandleError, HasDisplayHandle, HasWindowHandle, RawDisplayHandle, RawWindowHandle,
};
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;
use winit::application::ApplicationHandler;
use winit::event::{ElementState, MouseScrollDelta, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop, EventLoopProxy};
use winit::window::{Theme, Window, WindowId, WindowLevel};

/// The window icon type [`WindowConfig::with_icon`] takes: winit's own,
/// re-exported so a consumer configures the window without depending on
/// winit directly.
pub use winit::window::Icon;

/// User events flowing through the loop: AccessKit's messages plus our own
/// redraw nudge (the adapter's activation handler uses the proxy).
#[derive(Debug)]
#[non_exhaustive]
pub enum PlatformEvent {
    /// An AccessKit platform message.
    AccessKit(AccessKitEvent),
    /// A hot patch landed; the app's patch hook re-renders the view scoped
    /// (§13.2, ADR-0010). The hook owns the how; the loop owns the when —
    /// exactly one regenerate per patch event.
    Patch,
    /// A native menu item was chosen (M220, ADR-0241): the action the
    /// menubar's id resolved to, routed into the app beside the keymap
    /// chords that name the same action.
    Menu(MenuAction),
}

impl From<AccessKitEvent> for PlatformEvent {
    fn from(event: AccessKitEvent) -> Self {
        Self::AccessKit(event)
    }
}

/// Which present path to open at startup.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum BackendPreference {
    /// wgpu (ADR-2 primary).
    #[default]
    Wgpu,
    /// tiny-skia + softbuffer (headless/low-end).
    Softbuffer,
}

impl BackendPreference {
    /// The preference's name, the build-refusal's vocabulary (the
    /// protocol's `snake_case` tag style, [`FocusRider::name`]'s rule).
    ///
    /// [`FocusRider::name`]: alacer_core::inspect::FocusRider::name
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Wgpu => "wgpu",
            Self::Softbuffer => "softbuffer",
        }
    }

    /// The env's own override: `ALACER_SOFTWARE=1` names the software
    /// path. The env the docs promised is now the platform's own — every
    /// consumer honors it, not only the examples' `choose_backend`
    /// helpers: a `Wgpu` preference the env overrides becomes
    /// `Softbuffer`, a `Softbuffer` preference is already the env's
    /// answer, and an env set to anything else is refused honestly — a
    /// `tracing::warn!` naming the value it saw and the one it accepts,
    /// never a guess the value did not make (the M11 rule at the
    /// platform seam).
    ///
    /// `env` is passed rather than read, so the parser stays pure —
    /// tests drive it without mutating process state, and the caller
    /// owns where the value comes from (`AlacerApp::new` reads
    /// `ALACER_SOFTWARE` itself).
    #[must_use]
    pub fn software_env(self, env: Option<&std::ffi::OsStr>) -> Self {
        match env {
            None => self,
            Some(value) if value == std::ffi::OsStr::new("1") => match self {
                Self::Wgpu => {
                    tracing::info!(
                        target: "alacer::platform",
                        backend = "softbuffer",
                        "ALACER_SOFTWARE=1 names the present path"
                    );
                    Self::Softbuffer
                }
                Self::Softbuffer => Self::Softbuffer,
            },
            Some(value) => {
                tracing::warn!(
                    target: "alacer::platform",
                    value = ?value,
                    "ALACER_SOFTWARE accepts only `1` — the env is ignored and the preference stands"
                );
                self
            }
        }
    }
}

/// How the app's window opens (M185): the attributes `run_window` used to
/// take as loose arguments, plus the ones the winit default carried.
///
/// A consuming builder: [`WindowConfig::default`] is the shape the old
/// `run_window` path produced (a resizable, decorated, opaque window with no
/// icon and no explicit position), and every `with_*` returns the config so
/// calls chain. Sizes and positions are **logical** pixels (winit scales
/// them by the monitor's factor), never physical.
///
/// ```no_run
/// use alacer_platform::WindowConfig;
///
/// let config = WindowConfig::default()
///     .with_title("Alacer")
///     .with_size((640.0, 480.0))
///     .with_min_size((320.0, 240.0))
///     .with_resizable(true);
/// assert_eq!(config.size(), (640.0, 480.0));
/// ```
#[derive(Clone, Debug)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "the window's attributes are genuinely independent platform flags (winit's own shape); packing them into bitflags would obscure every call site"
)]
pub struct WindowConfig {
    title: String,
    size: (f32, f32),
    min_size: Option<(f32, f32)>,
    max_size: Option<(f32, f32)>,
    resizable: bool,
    decorations: bool,
    transparent: bool,
    always_on_top: bool,
    icon: Option<Icon>,
    position: Option<(f32, f32)>,
    maximized: bool,
    fullscreen: bool,
    titlebar: TitlebarStyle,
    dark_titlebar: bool,
    rounded_corners: bool,
}

/// How the macOS titlebar is drawn (M223, ADR-0273).
///
/// On other platforms the style is carried but inert: the window manager
/// owns the chrome there (the Windows chrome is M235).
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TitlebarStyle {
    /// The standard titled window with its traffic lights.
    #[default]
    Visible,
    /// A transparent titlebar over full-size content.
    Transparent,
    /// No titlebar; the traffic lights stay visible.
    Hidden,
    /// A transparent titlebar, hidden buttons and full-size content.
    Overlay,
}

impl Default for WindowConfig {
    /// The defaults the old `run_window` path inherited: winit's own
    /// default attributes (`resizable`, `decorations`, no transparency or
    /// always-on-top, no icon, no position) plus the documented title and
    /// inner size. `run_window` took the title and size from its caller;
    /// the builder's are the constants below so a bare
    /// [`AppBuilder`] still opens a sane window.
    fn default() -> Self {
        Self {
            title: "Alacer".to_owned(),
            size: (800.0, 600.0),
            min_size: None,
            max_size: None,
            resizable: true,
            decorations: true,
            transparent: false,
            always_on_top: false,
            icon: None,
            position: None,
            maximized: false,
            fullscreen: false,
            titlebar: TitlebarStyle::Visible,
            dark_titlebar: false,
            rounded_corners: true,
        }
    }
}

impl WindowConfig {
    /// The default config, the same value [`WindowConfig::default`] gives.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Sets the title bar / taskbar text.
    ///
    /// Every platform shows it in its own chrome; a decorationless window
    /// may show it only in the task switcher.
    #[must_use]
    pub fn with_title(mut self, title: impl Into<String>) -> Self {
        self.title = title.into();
        self
    }

    /// Sets the initial inner size in logical pixels.
    ///
    /// The layout viewport follows the window's actual size once it opens
    /// (the app ticks at `window.inner_size`), so this is the opening size,
    /// not a clamp.
    #[must_use]
    pub const fn with_size(mut self, size: (f32, f32)) -> Self {
        self.size = size;
        self
    }

    /// Sets the minimum inner size in logical pixels.
    ///
    /// Honored by the windowing system on all three platforms; a window
    /// manager may still allow a smaller size programmatically.
    #[must_use]
    pub const fn with_min_size(mut self, size: (f32, f32)) -> Self {
        self.min_size = Some(size);
        self
    }

    /// Sets the maximum inner size in logical pixels.
    ///
    /// Honored by the windowing system on all three platforms; the maximum
    /// may be smaller than the initial size, in which case the platform
    /// clamps on show.
    #[must_use]
    pub const fn with_max_size(mut self, size: (f32, f32)) -> Self {
        self.max_size = Some(size);
        self
    }

    /// Sets whether the user may resize the window.
    ///
    /// On every platform this only removes the user's grip: a programmatic
    /// resize still lands.
    #[must_use]
    pub const fn with_resizable(mut self, resizable: bool) -> Self {
        self.resizable = resizable;
        self
    }

    /// Sets whether the window carries the platform's decorations (title
    /// bar, borders, close/minimize buttons).
    ///
    /// With decorations off the app owns dragging and closing; a window
    /// manager may still draw its own frame (some tiling setups do).
    #[must_use]
    pub const fn with_decorations(mut self, decorations: bool) -> Self {
        self.decorations = decorations;
        self
    }

    /// Sets whether the window's background is transparent.
    ///
    /// Transparency needs a compositing window manager on Linux and is
    /// subject to the OS's reduced-transparency preference
    /// ([`alacer_core::settings::SettingSeam`]); the default opaque path
    /// is the one every platform guarantees.
    #[must_use]
    pub const fn with_transparent(mut self, transparent: bool) -> Self {
        self.transparent = transparent;
        self
    }

    /// Keeps the window above the other windows.
    ///
    /// Maps to winit's [`WindowLevel::AlwaysOnTop`]. macOS and Windows
    /// honor it per-window; on Wayland it depends on the compositor's
    /// support for the layer-shell protocol, so a compositor may ignore it.
    #[must_use]
    pub const fn with_always_on_top(mut self, always_on_top: bool) -> Self {
        self.always_on_top = always_on_top;
        self
    }

    /// Sets the window icon (title bar / taskbar).
    ///
    /// `Icon::from_rgba` validates the bitmap. Linux window managers read
    /// it from the window property; macOS shows it in the Dock and the
    /// app switcher (a bundled `.icns` usually wins there).
    #[must_use]
    pub fn with_icon(mut self, icon: Icon) -> Self {
        self.icon = Some(icon);
        self
    }

    /// Sets the opening position in logical pixels, top-left of the window.
    ///
    /// The window manager may refuse or adjust it (most do on Wayland,
    /// where the client cannot place windows); the platform answers with
    /// the position it actually chose.
    #[must_use]
    pub const fn with_position(mut self, position: (f32, f32)) -> Self {
        self.position = Some(position);
        self
    }

    /// Opens the window maximized (M214).
    ///
    /// The window manager decides the maximized extent; the configured size
    /// is the restore size it returns to.
    #[must_use]
    pub const fn with_maximized(mut self, maximized: bool) -> Self {
        self.maximized = maximized;
        self
    }

    /// Opens the window fullscreen (M214), borderless on the current
    /// monitor.
    #[must_use]
    pub const fn with_fullscreen(mut self, fullscreen: bool) -> Self {
        self.fullscreen = fullscreen;
        self
    }

    /// Sets the titlebar style (M223, ADR-0273): macOS draws it; other
    /// platforms carry the setting and the window manager owns the chrome.
    #[must_use]
    pub const fn with_titlebar(mut self, titlebar: TitlebarStyle) -> Self {
        self.titlebar = titlebar;
        self
    }

    /// The titlebar style.
    #[must_use]
    pub const fn titlebar(&self) -> TitlebarStyle {
        self.titlebar
    }

    /// Paints the titlebar dark regardless of the system appearance
    /// (macOS only, M223).
    #[must_use]
    pub const fn with_dark_titlebar(mut self, dark: bool) -> Self {
        self.dark_titlebar = dark;
        self
    }

    /// Whether the titlebar is forced dark.
    #[must_use]
    pub const fn dark_titlebar(&self) -> bool {
        self.dark_titlebar
    }

    /// Sets the rounded-corner preference (Windows 11, M235).
    #[must_use]
    pub const fn with_rounded_corners(mut self, rounded: bool) -> Self {
        self.rounded_corners = rounded;
        self
    }

    /// Whether window corners are rounded (Windows 11 honors it).
    #[must_use]
    pub const fn rounded_corners(&self) -> bool {
        self.rounded_corners
    }

    /// Applies a persisted [`WindowState`] to this config (M214): the
    /// restore hook's landing. Position and size are taken when the state
    /// carries them; maximized and fullscreen always are. A minimized state
    /// is not restored (a window opening iconified is not an app's intent).
    #[must_use]
    pub fn with_state(mut self, state: &WindowState) -> Self {
        self.apply_state(state);
        self
    }

    /// Applies a persisted [`WindowState`] in place (M214): the restore
    /// hook's landing on a config the builder already owns.
    pub fn apply_state(&mut self, state: &WindowState) {
        if let Some(position) = state.position {
            self.position = Some(position);
        }
        if let Some(size) = state.size {
            self.size = size;
        }
        self.maximized = state.maximized;
        self.fullscreen = state.fullscreen;
    }

    /// The configured title.
    #[must_use]
    pub fn title(&self) -> &str {
        &self.title
    }

    /// The configured inner size, logical pixels.
    #[must_use]
    pub const fn size(&self) -> (f32, f32) {
        self.size
    }

    /// The configured minimum inner size, logical pixels.
    #[must_use]
    pub const fn min_size(&self) -> Option<(f32, f32)> {
        self.min_size
    }

    /// The configured maximum inner size, logical pixels.
    #[must_use]
    pub const fn max_size(&self) -> Option<(f32, f32)> {
        self.max_size
    }

    /// Whether the user may resize the window.
    #[must_use]
    pub const fn resizable(&self) -> bool {
        self.resizable
    }

    /// Whether the window carries platform decorations.
    #[must_use]
    pub const fn decorations(&self) -> bool {
        self.decorations
    }

    /// Whether the window background is transparent.
    #[must_use]
    pub const fn transparent(&self) -> bool {
        self.transparent
    }

    /// Whether the window stays above the other windows.
    #[must_use]
    pub const fn always_on_top(&self) -> bool {
        self.always_on_top
    }

    /// The configured icon, when one was set.
    #[must_use]
    pub const fn icon(&self) -> Option<&Icon> {
        self.icon.as_ref()
    }

    /// The configured opening position, logical pixels.
    #[must_use]
    pub const fn position(&self) -> Option<(f32, f32)> {
        self.position
    }

    /// Whether the window opens maximized.
    #[must_use]
    pub const fn maximized(&self) -> bool {
        self.maximized
    }

    /// Whether the window opens fullscreen.
    #[must_use]
    pub const fn fullscreen(&self) -> bool {
        self.fullscreen
    }

    /// The winit attributes this config describes: the one place the
    /// builder's logical values become the platform's request.
    fn attributes(&self) -> winit::window::WindowAttributes {
        let mut attributes = Window::default_attributes()
            .with_title(self.title.clone())
            .with_inner_size(winit::dpi::LogicalSize::new(self.size.0, self.size.1))
            .with_resizable(self.resizable)
            .with_decorations(self.decorations)
            .with_transparent(self.transparent)
            .with_window_level(if self.always_on_top {
                WindowLevel::AlwaysOnTop
            } else {
                WindowLevel::Normal
            })
            // The window is shown once the AccessKit adapter exists
            // (ADR-5): `resumed` flips it visible.
            .with_visible(false);
        if let Some((width, height)) = self.min_size {
            attributes =
                attributes.with_min_inner_size(winit::dpi::LogicalSize::new(width, height));
        }
        if let Some((width, height)) = self.max_size {
            attributes =
                attributes.with_max_inner_size(winit::dpi::LogicalSize::new(width, height));
        }
        if let Some(icon) = self.icon.clone() {
            attributes = attributes.with_window_icon(Some(icon));
        }
        if let Some((x, y)) = self.position {
            attributes = attributes.with_position(winit::dpi::LogicalPosition::new(x, y));
        }
        // M214: the lifecycle's opening state. Fullscreen is borderless on
        // the current monitor; the window manager owns the maximized extent.
        attributes = attributes.with_maximized(self.maximized);
        // M223 (ADR-0273): the macOS titlebar styles and the forced dark
        // chrome. Other platforms carry the setting; their window manager
        // owns the chrome (Windows: M235).
        #[cfg(target_os = "macos")]
        {
            use winit::platform::macos::WindowAttributesExtMacOS as _;
            attributes = match self.titlebar {
                TitlebarStyle::Visible => attributes,
                TitlebarStyle::Transparent => attributes
                    .with_titlebar_transparent(true)
                    .with_fullsize_content_view(true),
                TitlebarStyle::Hidden => attributes.with_titlebar_hidden(true),
                TitlebarStyle::Overlay => attributes
                    .with_titlebar_transparent(true)
                    .with_titlebar_buttons_hidden(true)
                    .with_fullsize_content_view(true),
            };
        }
        if self.dark_titlebar {
            attributes = attributes.with_theme(Some(winit::window::Theme::Dark));
        }
        // The Windows chrome (M235, ADR-0274): the rounded-corner preference
        // is the one the toolkit states; the DWM material (backdrop) stays
        // the OS's default, and the snap layouts are the caption buttons'
        // own behavior - nothing to set.
        #[cfg(target_os = "windows")]
        {
            use winit::platform::windows::{CornerPreference, WindowAttributesExtWindows as _};
            attributes = attributes.with_corner_preference(if self.rounded_corners {
                CornerPreference::Round
            } else {
                CornerPreference::DoNotRound
            });
        }
        if self.fullscreen {
            attributes =
                attributes.with_fullscreen(Some(winit::window::Fullscreen::Borderless(None)));
        }
        attributes
    }
}

/// One root to mount before the first frame: a widget the builder owns, or
/// a caller's mount step (the view tier's `ViewRoot::mount`, without the
/// platform depending on the view crate).
enum AppRoot {
    Widget(Box<dyn alacer_core::Widget>),
    Mount(Box<dyn FnOnce(&mut PassPipeline)>),
}

impl AppRoot {
    fn mount(self, pipeline: &mut PassPipeline) {
        match self {
            Self::Widget(widget) => {
                let _ = pipeline.mount_root(widget);
            }
            Self::Mount(mount) => mount(pipeline),
        }
    }
}

/// Assembles a running app (M185): a pipeline, a root to mount, and the
/// window configurations.
///
/// The builder is the one place an app is wired, so `run_window` could
/// become a shim over it. Since M213 the window list is real: the first
/// configured window opens on the builder's own pipeline, and
/// [`window_with`](Self::window_with) pairs an extra config with the
/// pipeline that window drives. Windows share signals when their pipelines
/// were assembled over forked flux ([`Flux::fork`](alacer_core::Flux::fork)).
///
/// ```no_run
/// use alacer_core::passes::PassPipeline;
/// use alacer_platform::{AppBuilder, WindowConfig};
/// # fn pipeline() -> PassPipeline { todo!() }
///
/// AppBuilder::new(pipeline())
///     .window(WindowConfig::default().with_title("Alacer").with_size((640.0, 480.0)))
///     .run();
/// ```
pub struct AppBuilder {
    pipeline: PassPipeline,
    root: Option<AppRoot>,
    windows: Vec<(WindowConfig, Option<PassPipeline>)>,
    backend: BackendPreference,
    patch_channel: Option<PatchChannel>,
    menu: Option<(MenuModel, MenuDispatcher)>,
    dialog_owner: Option<crate::dialogs::DialogOwnerSlot>,
    state_hook: Option<WindowStateHook>,
    restore_hook: Option<WindowRestoreHook>,
    close_hook: Option<CloseRequestHook>,
}

impl AppBuilder {
    /// Starts a builder around a fully-wired [`PassPipeline`] (seams
    /// installed by the caller, root mounted by [`widget`](Self::widget) /
    /// [`mount`](Self::mount) or already in place).
    #[must_use]
    pub fn new(pipeline: PassPipeline) -> Self {
        Self {
            pipeline,
            root: None,
            windows: Vec::new(),
            backend: BackendPreference::default(),
            patch_channel: None,
            menu: None,
            dialog_owner: None,
            state_hook: None,
            restore_hook: None,
            close_hook: None,
        }
    }

    /// Mounts a widget as the pipeline's root before the first frame.
    #[must_use]
    pub fn widget(mut self, widget: Box<dyn alacer_core::Widget>) -> Self {
        self.root = Some(AppRoot::Widget(widget));
        self
    }

    /// Mounts a caller-supplied root: the closure runs once against the
    /// pipeline before the first frame. This is the view door without a
    /// platform → view dependency (`|pipeline| {
    /// alacer_view::ViewRoot::mount(&view, pipeline, registry); }`).
    ///
    /// It mounts into the builder's own pipeline (window 0's); an extra
    /// window added with [`window_with`](Self::window_with) arrives fully
    /// wired, root included.
    #[must_use]
    pub fn mount<F>(mut self, mount: F) -> Self
    where
        F: FnOnce(&mut PassPipeline) + 'static,
    {
        self.root = Some(AppRoot::Mount(Box::new(mount)));
        self
    }

    /// Adds a window configuration. Window 0 (the first config) drives the
    /// builder's own pipeline; a later config with no pipeline of its own
    /// is warned about and skipped, because a window without its own view
    /// state cannot present.
    #[must_use]
    pub fn window(mut self, config: WindowConfig) -> Self {
        self.windows.push((config, None));
        self
    }

    /// Adds a window with the pipeline it drives (M213): the multi-window
    /// door. Each window keeps its own arena, focus, a11y sink and damage;
    /// pipelines assembled over forked flux share signals.
    #[must_use]
    pub fn window_with(mut self, config: WindowConfig, pipeline: PassPipeline) -> Self {
        self.windows.push((config, Some(pipeline)));
        self
    }

    /// Sets the present-path preference (`ALACER_SOFTWARE=1` still
    /// overrides it at startup, [`BackendPreference::software_env`]).
    #[must_use]
    pub const fn backend(mut self, backend: BackendPreference) -> Self {
        self.backend = backend;
        self
    }

    /// Attaches the hot-reload patch channel (§13.2, ADR-0010).
    #[must_use]
    pub fn patch_channel(mut self, channel: PatchChannel) -> Self {
        self.patch_channel = Some(channel);
        self
    }

    /// Attaches a native menubar (M220, ADR-0241): the documented model the
    /// platform builds its items from, and the one dispatcher both the
    /// native events and the keymap chords call.
    ///
    /// The model is always accepted; only a macOS or Windows build with the
    /// `native-menu` feature installs it, and every other target keeps it as
    /// the in-app vocabulary ([`Platform::attach_menu`]).
    #[must_use]
    pub fn menu(mut self, model: MenuModel, dispatcher: MenuDispatcher) -> Self {
        self.menu = Some((model, dispatcher));
        self
    }

    /// Shares the dialog owner slot with the app (M232): once the window
    /// exists, the loop writes the live window handle into `slot`, so the
    /// [`NativeDialogs`] handle that owns it attaches
    /// its panels to the window on the next request.
    ///
    /// The slot is [`NativeDialogs::owner_slot`]'s clone. On Windows it
    /// becomes the `HWND` `IFileDialog::Show` and the message box take;
    /// on macOS the sheet's parent window; on the XDG portal the window
    /// identifier. Window 0 owns it in a multi-window app (the per-window
    /// owner is ADR-0253's noted follow-up).
    #[must_use]
    pub fn dialog_owner(mut self, slot: crate::dialogs::DialogOwnerSlot) -> Self {
        self.dialog_owner = Some(slot);
        self
    }

    /// Installs the state-persistence hook (M214): each window's identity
    /// and lifecycle state reach `hook` when it closes, and for windows
    /// still open when the loop exits.
    ///
    /// The framework never picks a storage location: the app writes the
    /// state wherever it reads it back from.
    #[must_use]
    pub fn on_window_state(mut self, hook: impl FnMut(usize, WindowState) + 'static) -> Self {
        self.state_hook = Some(Box::new(hook));
        self
    }

    /// Installs the state-restore hook (M214): before a window opens, its
    /// identity is asked for a persisted [`WindowState`], which folds into
    /// the window's [`WindowConfig`] ([`WindowConfig::with_state`]).
    ///
    /// The same identity space as [`on_window_state`](Self::on_window_state)
    /// (the opening order), so a save and a load key the same window.
    #[must_use]
    pub fn restore_window_state(
        mut self,
        hook: impl Fn(usize) -> Option<WindowState> + 'static,
    ) -> Self {
        self.restore_hook = Some(Box::new(hook));
        self
    }

    /// Installs the close-request hook (M214): the OS's close of a window
    /// asks `hook` first, and [`CloseRequest::KeepOpen`] vetoes it.
    ///
    /// No hook (or [`CloseRequest::Close`]) closes, exactly as before the
    /// milestone; the last window's accepted close still ends the loop.
    #[must_use]
    pub fn on_close_request(mut self, hook: impl FnMut(usize) -> CloseRequest + 'static) -> Self {
        self.close_hook = Some(Box::new(hook));
        self
    }

    /// Runs the app on the default platform (stock winit) until its last
    /// window closes.
    ///
    /// # Errors
    ///
    /// [`PlatformError`] from the window, backend, or event loop.
    pub fn run(self) -> Result<(), PlatformError> {
        let first = self
            .windows
            .first()
            .map_or_else(WindowConfig::default, |(config, _)| config.clone());
        let platform = WinitPlatform::new(first, self.backend);
        if self.windows.len() > 1 {
            self.run_windows_on(platform)
        } else {
            self.run_on(platform)
        }
    }

    /// Runs the app on `platform` until the platform's loop exits (M186).
    ///
    /// The custom-platform door: a headless mock, an embedder's own loop, a
    /// future display-link-paced platform. The winit path is
    /// [`run`](Self::run); this one is what proves the loop is not
    /// winit-shaped.
    ///
    /// # Errors
    ///
    /// [`PlatformError`] from the window, backend, or event loop.
    pub fn run_on<P: Platform>(self, platform: P) -> Result<(), PlatformError> {
        self.assemble(platform).run()
    }

    /// Runs N windows on a platform that has the multi-window loop (M213,
    /// [`MultiWindowPlatform`]).
    ///
    /// The exit suite's door: its mock scripts two windows and proves the
    /// routing. [`run`](Self::run) picks this path for the winit platform
    /// when more than one window was configured.
    ///
    /// # Errors
    ///
    /// [`PlatformError`] from the window, backend, or event loop.
    pub fn run_windows_on<P: Platform + MultiWindowPlatform>(
        self,
        platform: P,
    ) -> Result<(), PlatformError> {
        self.assemble(platform).run_windows()
    }

    /// Mounts the root, pairs configs with pipelines, and builds the app.
    fn assemble<P: Platform>(mut self, platform: P) -> AlacerApp<P> {
        if let Some(root) = self.root.take() {
            root.mount(&mut self.pipeline);
        }
        let configs = std::mem::take(&mut self.windows);
        let mut base = Some(self.pipeline);
        let mut windows: Vec<(WindowConfig, PassPipeline)> = Vec::new();
        for (config, pipeline) in configs {
            let Some(pipeline) = pipeline.or_else(|| base.take()) else {
                tracing::warn!(
                    target: "alacer::platform",
                    title = config.title(),
                    "a window config had no pipeline of its own; skipped (use `window_with`)"
                );
                continue;
            };
            windows.push((config, pipeline));
        }
        if windows.is_empty()
            && let Some(pipeline) = base.take()
        {
            windows.push((WindowConfig::default(), pipeline));
        }
        // M214: the restore hook lands on the final window list, so its
        // identity is the same opening order the persistence hook reports.
        if let Some(load) = self.restore_hook.take() {
            for (index, (config, _)) in windows.iter_mut().enumerate() {
                if let Some(state) = load(index) {
                    config.apply_state(&state);
                }
            }
        }
        let mut app = AlacerApp::with_windows(windows, platform);
        app.state_hook = self.state_hook.take();
        app.close_hook = self.close_hook.take();
        if let Some(channel) = self.patch_channel {
            app = app.with_patch_channel(channel);
        }
        if let Some((model, dispatcher)) = self.menu {
            app.menu_model = Some(model);
            if let Some(slot) = app.windows.first() {
                *slot.menu_dispatcher.borrow_mut() = Some(dispatcher);
            }
        }
        if let Some(slot) = app.windows.first_mut() {
            slot.dialog_owner = self.dialog_owner;
        }
        app
    }

    /// Runs exactly one frame without opening a window, at the configured
    /// window's viewport size (the headless probe the M185 exit suite
    /// drives).
    ///
    /// Returns the frame's report beside the viewport it laid out at, so a
    /// caller can prove the configured size reached the layout.
    ///
    /// # Errors
    ///
    /// The layout error [`PassPipeline::tick`] answers (a non-finite or
    /// negative viewport, a failing layout engine).
    pub fn run_headless_once(
        mut self,
    ) -> Result<(FrameReport, Size), alacer_core::passes::LayoutError> {
        let window = self
            .windows
            .first()
            .map_or_else(WindowConfig::default, |(config, _)| config.clone());
        let (width, height) = window.size();
        let viewport = Size::new(width, height);
        if let Some(root) = self.root.take() {
            root.mount(&mut self.pipeline);
        }
        let report = self.pipeline.tick(viewport)?;
        Ok((report, viewport))
    }
}

/// Platform failures.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum PlatformError {
    /// The winit loop failed to start or run.
    #[error("event loop: {0}")]
    Loop(#[source] winit::error::EventLoopError),
    /// Window creation failed.
    #[error("window: {0}")]
    Window(#[source] winit::error::OsError),
    /// The present backend failed at startup.
    #[cfg(feature = "backend-wgpu")]
    #[error("backend: {0}")]
    Backend(#[source] BackendError),
    /// The softbuffer path failed at startup (M18, ADR-0024): the
    /// structured [`SoftBufferError`](::softbuffer::SoftBufferError) rides the chain — a
    /// consumer walks to the real cause instead of a formatted string.
    #[cfg(feature = "backend-softbuffer")]
    #[error("softbuffer present path: {0}")]
    Softbuffer(#[source] ::softbuffer::SoftBufferError),
    /// The requested present path is not part of this build (M34,
    /// ADR-0040): the backend features gate their own backends, so a
    /// preference the build compiled out refuses honestly at startup —
    /// a fact about the build, not a wrapped failure (the
    /// [`PlatformError::Loop`]-adjacent leaf rule, the chain staying
    /// walkable).
    #[error(
        "no present backend compiled: `{requested}` is gated off — enable backend-wgpu or backend-softbuffer"
    )]
    BackendUnavailable {
        /// The preference that has no compiled backend (`wgpu`,
        /// `softbuffer`).
        requested: &'static str,
    },
}

impl PlatformError {
    /// The platform seam's species (M168): the payload-free mirror the
    /// taxonomy documents, one per variant.
    #[must_use]
    pub fn refusal(&self) -> alacer_core::error::PlatformRefusal {
        match self {
            Self::Loop(_) => alacer_core::error::PlatformRefusal::Loop,
            Self::Window(_) => alacer_core::error::PlatformRefusal::Window,
            #[cfg(feature = "backend-wgpu")]
            Self::Backend(error) => alacer_core::error::PlatformRefusal::Backend(error.refusal()),
            #[cfg(feature = "backend-softbuffer")]
            Self::Softbuffer(_) => alacer_core::error::PlatformRefusal::Softbuffer,
            Self::BackendUnavailable { requested } => {
                alacer_core::error::PlatformRefusal::BackendUnavailable { requested }
            }
        }
    }

    /// The species' stable machine-readable name (M168).
    #[must_use]
    pub fn species(&self) -> &'static str {
        self.refusal().species()
    }
}

impl From<PlatformError> for alacer_core::error::Error {
    fn from(error: PlatformError) -> Self {
        Self::Platform(error.refusal())
    }
}

/// The cursor seam's platform half (M152, ADR-0156): the window icon one
/// [`alacer_core::cursor::CursorStyle`] applies as — the exhaustive,
/// one-to-one mapping the delta discipline rides. The vocabulary is the
/// honest CSS-parity subset of winit's own `CursorIcon` set, so every
/// style has a native word and none is invented; the single-edge resizes
/// (`EResize`, `NResize`, …) are the window chrome's own words (winit
/// maps them from `ResizeDirection`), never a widget's declaration.
#[must_use]
pub fn cursor_icon_of(style: alacer_core::cursor::CursorStyle) -> winit::window::CursorIcon {
    use alacer_core::cursor::CursorStyle;
    match style {
        CursorStyle::Default => winit::window::CursorIcon::Default,
        CursorStyle::Pointer => winit::window::CursorIcon::Pointer,
        CursorStyle::Text => winit::window::CursorIcon::Text,
        CursorStyle::Crosshair => winit::window::CursorIcon::Crosshair,
        CursorStyle::Grab => winit::window::CursorIcon::Grab,
        CursorStyle::Grabbing => winit::window::CursorIcon::Grabbing,
        CursorStyle::NotAllowed => winit::window::CursorIcon::NotAllowed,
        CursorStyle::Wait => winit::window::CursorIcon::Wait,
        CursorStyle::Progress => winit::window::CursorIcon::Progress,
        CursorStyle::Help => winit::window::CursorIcon::Help,
        CursorStyle::ContextMenu => winit::window::CursorIcon::ContextMenu,
        CursorStyle::Move => winit::window::CursorIcon::Move,
        CursorStyle::Copy => winit::window::CursorIcon::Copy,
        CursorStyle::Alias => winit::window::CursorIcon::Alias,
        CursorStyle::NoDrop => winit::window::CursorIcon::NoDrop,
        CursorStyle::Cell => winit::window::CursorIcon::Cell,
        CursorStyle::VerticalText => winit::window::CursorIcon::VerticalText,
        CursorStyle::AllScroll => winit::window::CursorIcon::AllScroll,
        CursorStyle::ZoomIn => winit::window::CursorIcon::ZoomIn,
        CursorStyle::ZoomOut => winit::window::CursorIcon::ZoomOut,
        CursorStyle::EwResize => winit::window::CursorIcon::EwResize,
        CursorStyle::NsResize => winit::window::CursorIcon::NsResize,
        CursorStyle::NeswResize => winit::window::CursorIcon::NeswResize,
        CursorStyle::NwseResize => winit::window::CursorIcon::NwseResize,
        CursorStyle::ColResize => winit::window::CursorIcon::ColResize,
        CursorStyle::RowResize => winit::window::CursorIcon::RowResize,
    }
}

// The present paths compile with their features (M34, ADR-0040): the
// enum's variants are the compiled backends — a single-backend build
// carries one, a no-backend build carries none and refuses at the
// preference resolution instead.
enum Backend {
    #[cfg(feature = "backend-wgpu")]
    Wgpu(Box<WgpuBackend>),
    #[cfg(feature = "backend-softbuffer")]
    Softbuffer(SoftbufferPresenter),
}

/// The wgpu present path, boxed to keep the enum small.
#[cfg(feature = "backend-wgpu")]
struct WgpuBackend {
    surface: wgpu::Surface<'static>,
    renderer: WgpuRenderer,
}

/// One window's app state (M213, ADR-0258): its own pipeline (arena, focus,
/// a11y sink, damage) and the input bookkeeping that belongs to that window.
///
/// The flux inside the pipeline may be shared with the other windows'
/// pipelines (a [`Flux::fork`](alacer_core::Flux::fork) of one root): signal
/// writes cross windows, mask queues do not. Focus, the IME/cursor deltas,
/// the click chain, and the a11y sink are this slot's own, so two windows
/// never move each other's focus.
struct WindowSlot {
    pipeline: PassPipeline,
    window_config: WindowConfig,
    /// The window's stable identity (M214): its opening order, unchanged by
    /// other windows closing. The state hooks key on it.
    identity: usize,
    /// The lifecycle state the platform has reported (M214): persisted on
    /// close, restored into the config on open.
    state: WindowState,
    cursor: Point,
    needs_present: bool,
    /// The frame's glyph source (the text seam's rasterizer side): the
    /// present paths' last rendering argument.
    glyph_source: ThreadLocalGlyphSource,
    /// The click chain behind every `Down`'s click count (ADR-0019): the
    /// platform owns the clock, the widget never does.
    clicks: ClickCounter,
    /// The last IME request applied to the window — the platform only acts
    /// on the delta frame over frame (§10.3).
    applied_ime: Option<ImeRequest>,
    /// The last cursor shape applied to the window — the platform only acts
    /// on the delta frame over frame (M152, ADR-0156, §10.3's own rule):
    /// the hover resolves per frame, the window hears only the moves.
    applied_cursor: Option<alacer_core::cursor::CursorStyle>,
    /// The hot-reload patch hook, shared by every window: a patch is a
    /// source change, so every window's view regenerates.
    patch_hook: Rc<RefCell<Option<PatchHook>>>,
    /// The one menu handler both sources call (M220, ADR-0241), shared:
    /// one action, one dispatch, whichever window delivered it.
    menu_dispatcher: Rc<RefCell<Option<MenuDispatcher>>>,
    /// The dialog owner slot (M232): the live window handle, filled on
    /// resume. Window 0 carries it (ADR-0253's per-window owner note is the
    /// follow-up); a headless or second window has none.
    dialog_owner: Option<crate::dialogs::DialogOwnerSlot>,
}

impl WindowSlot {
    fn new(
        identity: usize,
        window_config: WindowConfig,
        pipeline: PassPipeline,
        patch_hook: Rc<RefCell<Option<PatchHook>>>,
        menu_dispatcher: Rc<RefCell<Option<MenuDispatcher>>>,
    ) -> Self {
        let state = WindowState {
            position: window_config.position(),
            size: Some(window_config.size()),
            maximized: window_config.maximized(),
            fullscreen: window_config.fullscreen(),
            ..WindowState::default()
        };
        Self {
            pipeline,
            window_config,
            identity,
            state,
            cursor: Point::zero(),
            needs_present: true,
            glyph_source: ThreadLocalGlyphSource,
            clicks: ClickCounter::default(),
            applied_ime: None,
            applied_cursor: None,
            patch_hook,
            menu_dispatcher,
            dialog_owner: None,
        }
    }
}

/// The running app: one pipeline per window plus the platform that drives
/// them (M186, M213).
///
/// Generic over the platform, defaulting to [`WinitPlatform`] so the common
/// `AlacerApp::new(..).run()` keeps its signature and type. Each window owns
/// its pipeline and input state; the platform owns the windows, the present
/// targets, and the event loop. [`PlatformDriver`] is one window's side of
/// the seam and [`MultiWindowDriver`] the app's whole-window side.
pub struct AlacerApp<P: Platform = WinitPlatform> {
    /// The platform, taken out while its loop runs (the driver borrows the
    /// app, so the platform cannot stay inside it) and put back after.
    platform: Option<P>,
    /// The open windows, in the builder's order. Index 0 is the single-window
    /// path's window, byte for byte.
    windows: Vec<WindowSlot>,
    /// The hot-reload patch channel: `Patch` user events wake the loop for
    /// the patch hook (§13.2). `None` in every default path.
    patch_channel: Option<PatchChannel>,
    /// The native menubar tree (M220): handed to the platform on `run`.
    menu_model: Option<MenuModel>,
    /// The state-persistence hook (M214): each window's identity and state
    /// on close, and for windows still open at exit.
    state_hook: Option<WindowStateHook>,
    /// The close-request hook (M214): consulted before a window closes.
    close_hook: Option<CloseRequestHook>,
}

/// The patch hook type: one scoped re-render per patch event (§13.2).
pub type PatchHook = Box<dyn FnMut(&mut PassPipeline)>;

/// The state-persistence hook (M214): receives one window's stable identity
/// and its lifecycle state when it closes or the loop exits. The app writes
/// it wherever it likes (a file, a settings store); the framework never
/// chooses a location.
pub type WindowStateHook = Box<dyn FnMut(usize, WindowState)>;

/// The state-restore hook (M214): answers the persisted state for one
/// window identity before it opens. The framework folds it into the
/// window's [`WindowConfig`] through [`WindowConfig::with_state`].
pub type WindowRestoreHook = Box<dyn Fn(usize) -> Option<WindowState>>;

/// The close-request hook (M214): answers whether one window may close.
/// [`CloseRequest::Close`] is the default; [`CloseRequest::KeepOpen`] vetoes
/// this one request.
pub type CloseRequestHook = Box<dyn FnMut(usize) -> CloseRequest>;

/// A thread-safe wake-up channel for hot-reload patches (§13.2, ADR-0010).
///
/// The framework installs the loop's proxy into the channel when the app
/// starts; `fire` then wakes the loop from any thread — the subsecond patch
/// handler's thread, a watcher thread, or the app's own UI code. One `fire`
/// equals one `Patch` user event equals one hook call.
#[derive(Clone, Default)]
pub struct PatchChannel {
    proxy: Arc<std::sync::Mutex<Option<EventLoopProxy<PlatformEvent>>>>,
}

impl PatchChannel {
    /// A channel not yet attached to a loop (the app attaches it on start).
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Wakes the loop with one patch event. Safe to call from any thread;
    /// silently dropped before the loop attaches (nothing is running to
    /// wake — the flag loss is harmless, the next fire works).
    pub fn fire(&self) {
        if let Ok(guard) = self.proxy.lock()
            && let Some(proxy) = guard.as_ref()
            && proxy.send_event(PlatformEvent::Patch).is_err()
        {
            // The loop is gone (window closed); a patch arriving then is a
            // race the process is already exiting from.
        }
    }

    fn attach(&self, proxy: EventLoopProxy<PlatformEvent>) {
        if let Ok(mut guard) = self.proxy.lock() {
            *guard = Some(proxy);
        }
    }
}

impl AlacerApp<WinitPlatform> {
    /// Assembles the app around a fully-wired [`PassPipeline`] (root mounted,
    /// bindings installed by the caller before `run`).
    ///
    /// The platform layer is an assembly site: it installs this thread's
    /// text seam so widgets (core-only dependencies) can shape text (ADR-9).
    #[must_use]
    pub fn new(
        pipeline: PassPipeline,
        title: impl Into<String>,
        size: (f32, f32),
        backend: BackendPreference,
    ) -> Self {
        Self::with_window_config(
            pipeline,
            WindowConfig::default().with_title(title).with_size(size),
            backend,
        )
    }

    /// Assembles the app around a fully-wired [`PassPipeline`] and a
    /// [`WindowConfig`] (M185): the config carries every window attribute,
    /// so a caller never grows this signature again.
    ///
    /// The platform layer is an assembly site: it installs this thread's
    /// text seam so widgets (core-only dependencies) can shape text (ADR-9).
    #[must_use]
    pub fn with_window_config(
        pipeline: PassPipeline,
        window_config: WindowConfig,
        backend: BackendPreference,
    ) -> Self {
        let platform = WinitPlatform::new(window_config.clone(), backend);
        Self::with_windows([(window_config, pipeline)], platform)
    }
}

impl<P: Platform> AlacerApp<P> {
    /// Assembles the app around a fully-wired [`PassPipeline`] and any
    /// [`Platform`] (M186).
    ///
    /// Installs this thread's text seam and the platform's clipboard engine
    /// into the core seams (ADR-9/ADR-0020): the assembly site's job, not a
    /// widget's.
    #[must_use]
    pub fn with_platform(pipeline: PassPipeline, platform: P) -> Self {
        Self::with_windows([(WindowConfig::default(), pipeline)], platform)
    }

    /// Assembles the app around N windows and any [`Platform`] (M213): each
    /// pair is one window's config and its own pipeline. Windows share
    /// signals when their pipelines were assembled over forked flux
    /// ([`Flux::fork`](alacer_core::Flux::fork)); the app never re-wires a
    /// pipeline's flux behind the caller.
    ///
    /// The seams are installed once (they are thread-global): the text seam
    /// and the platform's clipboard engine ride the first window's assembly
    /// exactly as the single-window path's did.
    #[must_use]
    pub fn with_windows(
        windows: impl IntoIterator<Item = (WindowConfig, PassPipeline)>,
        platform: P,
    ) -> Self {
        alacer_core::text_seam::install(std::rc::Rc::new(ThreadLocalTextSeam));
        alacer_core::clipboard::install(platform.clipboard());
        let patch_hook = Rc::new(RefCell::new(None));
        let menu_dispatcher = Rc::new(RefCell::new(None));
        let windows: Vec<WindowSlot> = windows
            .into_iter()
            .enumerate()
            .map(|(identity, (config, pipeline))| {
                WindowSlot::new(
                    identity,
                    config,
                    pipeline,
                    Rc::clone(&patch_hook),
                    Rc::clone(&menu_dispatcher),
                )
            })
            .collect();
        Self {
            platform: Some(platform),
            windows,
            patch_channel: None,
            menu_model: None,
            state_hook: None,
            close_hook: None,
        }
    }

    /// Attaches a patch channel: the loop's proxy is installed into it on
    /// start, so `PatchChannel::fire` wakes this app (§13.2, ADR-0010).
    #[must_use]
    pub fn with_patch_channel(mut self, channel: PatchChannel) -> Self {
        self.patch_channel = Some(channel);
        self
    }

    /// Installs the patch hook — the closure that answers one `Patch` event
    /// with one scoped re-render (`HotView::regenerate` in the facade's hot
    /// runtime). Exactly one hook call per event, per window.
    pub fn set_patch_hook(&mut self, hook: PatchHook) {
        if let Some(slot) = self.windows.first() {
            *slot.patch_hook.borrow_mut() = Some(hook);
        }
    }

    /// The pipeline of window `index`, when it is open (the per-window view
    /// state: focus, arena, a11y sink, damage).
    #[must_use]
    pub fn pipeline(&self, index: usize) -> Option<&PassPipeline> {
        self.windows.get(index).map(|slot| &slot.pipeline)
    }

    /// The mutable pipeline of window `index`, when it is open.
    #[must_use]
    pub fn pipeline_mut(&mut self, index: usize) -> Option<&mut PassPipeline> {
        self.windows.get_mut(index).map(|slot| &mut slot.pipeline)
    }

    /// The number of windows still open.
    #[must_use]
    pub fn window_count(&self) -> usize {
        self.windows.len()
    }

    /// Window `index`'s lifecycle state word (M214), when it is open: the
    /// flags the platform reported, `word()` naming the most specific one.
    #[must_use]
    pub fn window_state(&self, index: usize) -> Option<WindowState> {
        self.windows.get(index).map(|slot| slot.state)
    }

    /// Hands one window's state to the persistence hook (M214).
    fn persist_window(&mut self, index: usize) {
        let Some(slot) = self.windows.get(index) else {
            return;
        };
        let (identity, state) = (slot.identity, slot.state);
        if let Some(hook) = self.state_hook.as_mut() {
            hook(identity, state);
        }
    }

    /// Persists every window still open when the loop exits (M214): a
    /// window closed earlier already reached the hook from
    /// [`window_closed`](MultiWindowDriver::window_closed).
    fn persist_open_windows(&mut self) {
        for index in 0..self.windows.len() {
            self.persist_window(index);
        }
    }

    /// The app's answer to closing window `index` (M214): the installed
    /// hook's, or the default close.
    fn close_request(&mut self, index: usize) -> CloseRequest {
        let Some(identity) = self.windows.get(index).map(|slot| slot.identity) else {
            return CloseRequest::Close;
        };
        match self.close_hook.as_mut() {
            Some(hook) => hook(identity),
            None => CloseRequest::Close,
        }
    }

    /// Runs on this app's platform until its loop exits.
    ///
    /// The platform is taken out for the loop's duration: the driver
    /// callback borrows the app, so the platform cannot remain inside it.
    /// It is put back when the loop returns.
    ///
    /// One window runs the single-window path unchanged; N windows run the
    /// multi-window loop ([`MultiWindowPlatform::run_windows`]).
    ///
    /// # Errors
    ///
    /// [`PlatformError`] for loop, window, or backend startup failures.
    pub fn run(mut self) -> Result<(), PlatformError> {
        if self.windows.is_empty() {
            return Ok(());
        }
        let Some(mut platform) = self.platform.take() else {
            return Ok(());
        };
        for slot in &self.windows {
            platform.open_window(&slot.window_config)?;
        }
        if let Some(channel) = self.patch_channel.take() {
            platform.attach_patch_channel(channel);
        }
        // M220: the native menubar is the platform's to install (macOS only,
        // feature-gated); the app hands it the documented tree once.
        if let Some(menu) = self.menu_model.take() {
            platform.attach_menu(menu);
        }
        let result = platform.run(&mut self);
        self.platform = Some(platform);
        self.persist_open_windows();
        result
    }

    /// Runs N windows on a platform that has the multi-window loop
    /// ([`MultiWindowPlatform`], M213).
    ///
    /// Each window's events route to its own slot; the app's windows keep
    /// their own pipelines and share signals through forked flux. The
    /// single-window [`run`](Self::run) is unchanged.
    ///
    /// # Errors
    ///
    /// [`PlatformError`] for loop, window, or backend startup failures.
    pub fn run_windows(mut self) -> Result<(), PlatformError>
    where
        P: MultiWindowPlatform,
    {
        if self.windows.is_empty() {
            return Ok(());
        }
        let Some(mut platform) = self.platform.take() else {
            return Ok(());
        };
        for slot in &self.windows {
            platform.open_window(&slot.window_config)?;
        }
        if let Some(channel) = self.patch_channel.take() {
            platform.attach_patch_channel(channel);
        }
        if let Some(menu) = self.menu_model.take() {
            platform.attach_menu(menu);
        }
        let result = platform.run_windows(&mut self);
        self.platform = Some(platform);
        self.persist_open_windows();
        result
    }
}

impl WindowSlot {
    /// Renders one frame through `window` and presents it: the redraw's
    /// whole body, shared by every platform.
    fn render_frame(&mut self, window: &mut dyn PlatformWindow) {
        // M214 (A7): an occluded or minimized window asks for no frames; a
        // redraw the OS delivers anyway is answered with nothing.
        if !self.state.wants_frames() {
            return;
        }
        let viewport = Self::viewport_size(window);
        let report = match self.pipeline.tick(viewport) {
            Ok(report) => report,
            Err(error) => {
                tracing::error!("layout failed: {error}");
                // The frame tier's fact (ADR-0077): the tick's layout
                // stage refused — the record beside the log line, the
                // failing node's id carried when the engine named one
                // (ADR-0023's vocabulary: a fact, not a message).
                note_frame_refusal(FrameRefusalRecord {
                    species: FrameRefusalSpecies::LayoutRefused,
                    node: error.node.map(alacer_core::arena::NodeId::raw),
                });
                return;
            }
        };
        // Apply this frame's IME request to the window (§10.3): attach or
        // detach the IME, move the candidate window to the caret. Only the
        // delta acts — platform calls are not free.
        self.apply_ime_request(window);
        // Apply this frame's cursor answer to the window (M152, ADR-0156):
        // the hover's declared shape, delta-only — the same discipline.
        self.apply_cursor_request(window);
        // The present target is the window's own: physical pixels (M205).
        // The scene and damage stay logical; the platform window converts.
        let (width, height) = window.inner_size();
        window.present(&report, width.max(1), height.max(1), &mut self.glyph_source);
        self.needs_present = false;
    }

    /// Applies the pipeline's IME request delta to the window (§10.3):
    /// `set_ime_allowed` when the purpose set changes, `set_ime_cursor_area`
    /// when the caret moves. The fcitx5/ibus seam.
    fn apply_ime_request(&mut self, window: &mut dyn PlatformWindow) {
        let request = self.pipeline.ime_request().cloned();
        if request == self.applied_ime {
            return;
        }
        match (&request, &self.applied_ime) {
            (Some(request), _) => {
                let enabled = request.purpose.enabled();
                let was_enabled = self
                    .applied_ime
                    .as_ref()
                    .is_some_and(|r| r.purpose.enabled());
                if enabled != was_enabled {
                    window.set_ime_allowed(enabled);
                }
                if let Some(caret) = request.caret {
                    window.set_ime_cursor_area(caret);
                }
            }
            (None, Some(_)) => {
                window.set_ime_allowed(false);
            }
            (None, None) => {}
        }
        self.applied_ime = request;
    }

    /// Applies this frame's cursor answer to the window (M152, ADR-0156):
    /// the hover resolves through [`PassPipeline::cursor_at`] — the
    /// deepest accepting hit's declared
    /// [`alacer_core::widget::Widget::cursor_style`] word — and the
    /// platform applies the delta, the IME request's own discipline
    /// (§10.3): the window call is not free, and a still pointer over a
    /// still tree owes the OS nothing. The resolved fact traces at debug
    /// — the observability idiom's target — so a stuck shape names the
    /// style it is stuck on.
    fn apply_cursor_request(&mut self, window: &mut dyn PlatformWindow) {
        let style = self.pipeline.cursor_at(self.cursor);
        if Some(style) == self.applied_cursor {
            return;
        }
        tracing::debug!(
            target: "alacer::platform",
            style = style.name(),
            "the pointer hover's cursor applied to the window"
        );
        window.set_cursor(style);
        self.applied_cursor = Some(style);
    }

    /// Queues one raw pointer event into the pipeline's frame-batched input
    /// queue (§10.2, ADR-0014) and asks for the frame that routes it. The
    /// platform pushes and never drains — the tick owns the batch.
    fn queue_pointer(&mut self, event: PointerEvent) {
        self.pipeline.queue_pointer(event);
        self.needs_present = true;
    }

    /// Routes one mapped key event; handling dirties the frame.
    fn route_key(&mut self, event: &KeyEvent) {
        if self.pipeline.dispatch_key(event) == EventResponse::Handled {
            self.needs_present = true;
        }
    }

    /// Routes one mapped IME event; handling dirties the frame.
    fn route_ime(&mut self, event: &ImeEvent) {
        if self.pipeline.dispatch_ime(event) == EventResponse::Handled {
            self.needs_present = true;
        }
    }

    /// The layout viewport, in **logical** pixels (M205, ADR-0225): the
    /// window's physical extent divided by its scale factor. This is the one
    /// place physical window size becomes app coordinates; every pass
    /// (layout, paint, hit-testing, a11y) then works in logical space.
    fn viewport_size(window: &dyn PlatformWindow) -> Size {
        let (width, height) = window.inner_size();
        let physical = Size::new(
            f32::from(u16::try_from(width).unwrap_or(u16::MAX)),
            f32::from(u16::try_from(height).unwrap_or(u16::MAX)),
        );
        ScaleFactor::new(window.scale_factor()).size_to_logical(physical)
    }

    /// Re-reads the facts the window owns into this slot's state (M214):
    /// the logical inner size and the outer position, converted at this one
    /// boundary (ADR-0225's rule).
    fn sync_state(&mut self, window: &dyn PlatformWindow) {
        let scale = ScaleFactor::new(window.scale_factor());
        let size = Self::viewport_size(window);
        self.state.size = Some((size.width, size.height));
        self.state.position = window.outer_position().map(|(x, y)| {
            let physical = Point::new(
                alacer_core::num::i32_to_f32(x),
                alacer_core::num::i32_to_f32(y),
            );
            let logical = scale.point_to_logical(physical);
            (logical.x, logical.y)
        });
    }

    /// Applies one lifecycle command to `window` and records the new state
    /// (M214). An occluded or minimized window stops requesting frames, so
    /// the pending present follows the state's own answer (A7).
    fn apply_window_command(&mut self, window: &mut dyn PlatformWindow, command: WindowCommand) {
        match command {
            WindowCommand::Minimize => {
                window.set_minimized(true);
                self.state.minimized = true;
            }
            WindowCommand::Maximize => {
                window.set_minimized(false);
                window.set_maximized(true);
                self.state.minimized = false;
                self.state.maximized = true;
            }
            WindowCommand::Restore => {
                window.set_minimized(false);
                window.set_maximized(false);
                window.set_fullscreen(false);
                self.state.minimized = false;
                self.state.maximized = false;
                self.state.fullscreen = false;
            }
            WindowCommand::Fullscreen(fullscreen) => {
                window.set_fullscreen(fullscreen);
                self.state.fullscreen = fullscreen;
            }
        }
        self.needs_present = self.state.wants_frames();
    }
}

/// One window's side of the platform seam (M186, M213): normalized events
/// in, that window's pipeline work out. The winit path and the mock both
/// drive this, one `WindowSlot` per window.
impl PlatformDriver for WindowSlot {
    fn resumed(&mut self, window: &mut dyn PlatformWindow) {
        // M232: the window exists now, so the dialogs' owner slot can hold
        // it. The app fills the slot before any request reads it.
        if let Some(slot) = &self.dialog_owner
            && let Some(owner) = window.dialog_owner()
        {
            slot.replace(Some(owner));
        }
        // ADR-0080: the OS's opening fact rides the setting seam. A
        // platform that reports no fact installs nothing: the canon light
        // resolves, the corpus's own.
        if let Some(dark) = window.theme() {
            self.pipeline.set_settings(Box::new(WinitSettings { dark }));
        }
        // M214: the opening extent is the platform's fact, not the config's
        // guess (a window manager may have clamped or maximized it).
        self.sync_state(window);
        window.request_redraw();
    }

    fn resized(&mut self, window: &mut dyn PlatformWindow, _width: u32, _height: u32) {
        // M214: the extent is a state fact (persisted on close), and a
        // resize owes a frame.
        self.sync_state(window);
        self.needs_present = true;
    }

    fn redraw(&mut self, window: &mut dyn PlatformWindow) {
        self.render_frame(window);
    }

    fn theme_changed(&mut self, dark: bool) {
        // ADR-0080: the OS moved the fact — the adapter pushes it through
        // the door, the broadcast repaints the tree, the record streams the
        // tick after the door answered.
        let landed = self.pipeline.set_settings(Box::new(WinitSettings { dark }));
        tracing::debug!(
            target: "alacer::settings",
            dark,
            landed,
            "the OS's theme change routed through the setting door"
        );
    }

    fn cursor_moved(&mut self, position: Point) {
        self.cursor = position;
        self.queue_pointer(PointerEvent::Move { position });
    }

    fn cursor_left(&mut self, window: &mut dyn PlatformWindow) {
        self.queue_pointer(PointerEvent::Leave);
        // The pointer left the window (M152, ADR-0156): the default stands
        // again — the hover the frame resolves rides the stale position, so
        // the leave resets the applied shape itself, the delta discipline's
        // own bookkeeping.
        if self.applied_cursor != Some(alacer_core::cursor::CursorStyle::Default) {
            window.set_cursor(alacer_core::cursor::CursorStyle::Default);
            self.applied_cursor = Some(alacer_core::cursor::CursorStyle::Default);
        }
    }

    fn mouse_input(&mut self, pressed: bool, button: MouseButton) {
        let event = match (pressed, button) {
            (true, MouseButton::Left) => PointerEvent::Down {
                position: self.cursor,
                button: MouseButton::Left,
                click_count: self.clicks.on_down(self.cursor),
            },
            (false, MouseButton::Left) => PointerEvent::Up {
                position: self.cursor,
                button: MouseButton::Left,
            },
            (true, MouseButton::Right) => PointerEvent::Down {
                position: self.cursor,
                button: MouseButton::Right,
                click_count: self.clicks.on_down(self.cursor),
            },
            (false, MouseButton::Right) => PointerEvent::Up {
                position: self.cursor,
                button: MouseButton::Right,
            },
            (true, MouseButton::Middle) => PointerEvent::Down {
                position: self.cursor,
                button: MouseButton::Middle,
                click_count: self.clicks.on_down(self.cursor),
            },
            (false, MouseButton::Middle) => PointerEvent::Up {
                position: self.cursor,
                button: MouseButton::Middle,
            },
        };
        self.queue_pointer(event);
    }

    fn wheel(&mut self, delta: Vector) {
        self.queue_pointer(PointerEvent::Wheel {
            delta,
            position: self.cursor,
        });
    }

    fn key(&mut self, event: KeyEvent) {
        self.route_key(&event);
    }

    fn ime(&mut self, event: ImeEvent) {
        self.route_ime(&event);
    }

    fn user_event(&mut self, event: PlatformEvent) {
        // §13.2: the patch lands, the hook re-renders scoped — one
        // regenerate per patch event, then one layout+paint cycle.
        if let PlatformEvent::Patch = event {
            if let Some(hook) = self.patch_hook.borrow_mut().as_mut() {
                hook(&mut self.pipeline);
            }
            self.needs_present = true;
        }
    }

    fn menu(&mut self, action: MenuAction) {
        // One vocabulary, two sources (M220, ADR-0241): the native item's
        // click reaches the same dispatcher the keymap chord runs.
        if let Some(dispatcher) = self.menu_dispatcher.borrow().as_ref() {
            dispatcher.dispatch(action);
            self.needs_present = true;
        }
    }

    fn about_to_wait(&mut self, window: &mut dyn PlatformWindow) {
        // M214 (A7): an occluded or minimized window stops requesting
        // frames; becoming visible again flips `needs_present` and the next
        // wait resumes the loop.
        if self.needs_present && self.state.wants_frames() {
            window.request_redraw();
        }
    }

    fn window_state(&self) -> WindowState {
        self.state
    }

    fn set_window_state(&mut self, window: &mut dyn PlatformWindow, command: WindowCommand) {
        self.apply_window_command(window, command);
    }

    fn occluded(&mut self, occluded: bool) {
        self.state.occluded = occluded;
        // Visible again: a frame is owed. Occluded: nothing is (A7).
        self.needs_present = !occluded;
    }

    fn focused(&mut self, focused: bool) {
        self.state.focused = focused;
    }

    fn moved(&mut self, position: Point) {
        self.state.position = Some((position.x, position.y));
    }

    fn initial_tree(&mut self) -> Option<accesskit::TreeUpdate> {
        // The adapter-activation response (ADR-0015): one full-tree
        // `TreeUpdate` built by the sink, so an AT that connects sees the
        // whole resolved tree. Before the first tick there is no resolved
        // tree; the first frame's init delta covers the gap.
        a11y_sink_of(&mut self.pipeline).and_then(|sink| sink.full_tree_update())
    }

    fn a11y_action(&mut self, request: &accesskit::ActionRequest) {
        // M10 (ADR-0016): the request's own action is the contract — map it
        // faithfully onto the core vocabulary and let the widget refuse what
        // it does not implement.
        if let Some(action) = map_action_request(request)
            && self
                .pipeline
                .dispatch_a11y_action(request.target_node.0, action)
        {
            self.needs_present = true;
        }
    }

    fn a11y_updates(&mut self) -> Vec<accesskit::TreeUpdate> {
        drain_a11y_updates(&mut self.pipeline)
    }
}

/// The single-window door (M186): the app drives its first window, so
/// `AppBuilder::run` and the one-window examples are unchanged by M213.
impl<P: Platform> PlatformDriver for AlacerApp<P> {
    fn resumed(&mut self, window: &mut dyn PlatformWindow) {
        if let Some(slot) = self.windows.first_mut() {
            slot.resumed(window);
        }
    }

    fn resized(&mut self, window: &mut dyn PlatformWindow, width: u32, height: u32) {
        if let Some(slot) = self.windows.first_mut() {
            slot.resized(window, width, height);
        }
    }

    fn redraw(&mut self, window: &mut dyn PlatformWindow) {
        if let Some(slot) = self.windows.first_mut() {
            slot.redraw(window);
        }
    }

    fn theme_changed(&mut self, dark: bool) {
        if let Some(slot) = self.windows.first_mut() {
            slot.theme_changed(dark);
        }
    }

    fn cursor_moved(&mut self, position: Point) {
        if let Some(slot) = self.windows.first_mut() {
            slot.cursor_moved(position);
        }
    }

    fn cursor_left(&mut self, window: &mut dyn PlatformWindow) {
        if let Some(slot) = self.windows.first_mut() {
            slot.cursor_left(window);
        }
    }

    fn mouse_input(&mut self, pressed: bool, button: MouseButton) {
        if let Some(slot) = self.windows.first_mut() {
            slot.mouse_input(pressed, button);
        }
    }

    fn wheel(&mut self, delta: Vector) {
        if let Some(slot) = self.windows.first_mut() {
            slot.wheel(delta);
        }
    }

    fn key(&mut self, event: KeyEvent) {
        if let Some(slot) = self.windows.first_mut() {
            slot.key(event);
        }
    }

    fn ime(&mut self, event: ImeEvent) {
        if let Some(slot) = self.windows.first_mut() {
            slot.ime(event);
        }
    }

    fn user_event(&mut self, event: PlatformEvent) {
        if let Some(slot) = self.windows.first_mut() {
            slot.user_event(event);
        }
    }

    fn menu(&mut self, action: MenuAction) {
        if let Some(slot) = self.windows.first_mut() {
            slot.menu(action);
        }
    }

    fn about_to_wait(&mut self, window: &mut dyn PlatformWindow) {
        if let Some(slot) = self.windows.first_mut() {
            slot.about_to_wait(window);
        }
    }

    fn window_state(&self) -> WindowState {
        self.windows
            .first()
            .map_or_else(WindowState::default, |slot| slot.state)
    }

    fn set_window_state(&mut self, window: &mut dyn PlatformWindow, command: WindowCommand) {
        if let Some(slot) = self.windows.first_mut() {
            slot.apply_window_command(window, command);
        }
    }

    fn close_requested(&mut self) -> CloseRequest {
        self.close_request(0)
    }

    fn occluded(&mut self, occluded: bool) {
        if let Some(slot) = self.windows.first_mut() {
            slot.occluded(occluded);
        }
    }

    fn focused(&mut self, focused: bool) {
        if let Some(slot) = self.windows.first_mut() {
            slot.focused(focused);
        }
    }

    fn moved(&mut self, position: Point) {
        if let Some(slot) = self.windows.first_mut() {
            slot.moved(position);
        }
    }

    fn initial_tree(&mut self) -> Option<accesskit::TreeUpdate> {
        self.windows.first_mut().and_then(WindowSlot::initial_tree)
    }

    fn a11y_action(&mut self, request: &accesskit::ActionRequest) {
        if let Some(slot) = self.windows.first_mut() {
            slot.a11y_action(request);
        }
    }

    fn a11y_updates(&mut self) -> Vec<accesskit::TreeUpdate> {
        self.windows
            .first_mut()
            .map(WindowSlot::a11y_updates)
            .unwrap_or_default()
    }
}

/// The whole-window door (M213): the platform routes each window's events to
/// its slot and drops a closed window's state.
impl<P: Platform> MultiWindowDriver for AlacerApp<P> {
    fn window_count(&self) -> usize {
        self.windows.len()
    }

    fn window_driver(&mut self, index: usize) -> &mut dyn PlatformDriver {
        &mut self.windows[index]
    }

    fn window_closed(&mut self, index: usize) -> bool {
        if index < self.windows.len() {
            // M214: the window's state reaches the persistence hook before
            // its slot (and pipeline) is dropped.
            self.persist_window(index);
            self.windows.remove(index);
        }
        self.windows.is_empty()
    }

    fn close_requested(&mut self, index: usize) -> CloseRequest {
        self.close_request(index)
    }
}

/// The pipeline's installed sink, as the concrete AccessKit sink — the
/// downcast every a11y push goes through (ADR-0015). `None` when an
/// embedder installed a foreign sink: their updates are their business.
fn a11y_sink_of(pipeline: &mut PassPipeline) -> Option<&mut AccessKitSink> {
    pipeline
        .a11y_sink_mut()
        .as_any_mut()?
        .downcast_mut::<AccessKitSink>()
}

/// Drains the pipeline sink's pending updates (empty for a foreign sink).
fn drain_a11y_updates(pipeline: &mut PassPipeline) -> Vec<accesskit::TreeUpdate> {
    a11y_sink_of(pipeline)
        .map(AccessKitSink::drain_updates)
        .unwrap_or_default()
}

/// The AccessKit action's own tag (M57, ADR-0063): the wire
/// vocabulary's `snake_case` name for what arrived at the boundary —
/// the route-drop trail's record carries it beside the drop's species,
/// the platform vocabulary's own name for the ask, never a munge onto
/// the core action it did not become ([`alacer_core::widget::A11yAction`]
/// answers the same tags for the actions the two vocabularies share).
fn action_tag(action: accesskit::Action) -> &'static str {
    use accesskit::Action;

    match action {
        Action::Click => "click",
        Action::Focus => "focus",
        Action::Blur => "blur",
        Action::Collapse => "collapse",
        Action::Expand => "expand",
        Action::CustomAction => "custom_action",
        Action::Decrement => "decrement",
        Action::Increment => "increment",
        Action::HideTooltip => "hide_tooltip",
        Action::ShowTooltip => "show_tooltip",
        Action::ReplaceSelectedText => "replace_selected_text",
        Action::ScrollDown => "scroll_down",
        Action::ScrollLeft => "scroll_left",
        Action::ScrollRight => "scroll_right",
        Action::ScrollUp => "scroll_up",
        Action::ScrollIntoView => "scroll_into_view",
        Action::ScrollToPoint => "scroll_to_point",
        Action::SetScrollOffset => "set_scroll_offset",
        Action::SetTextSelection => "set_text_selection",
        Action::SetSequentialFocusNavigationStartingPoint => {
            "set_sequential_focus_navigation_starting_point"
        }
        Action::SetValue => "set_value",
        Action::ShowContextMenu => "show_context_menu",
    }
}

/// Notes one boundary drop on the causal log (M57, ADR-0063): the
/// platform's defensive refusals stream the route's own fact — the
/// action's tag beside the species and the aimed id, verbatim — the
/// trail's own one-branch idle contract (a no-op while nobody
/// listens). A drop never rides a widget-door record: no door ever
/// answered, and a munged one would be the lie the kill rule refuses.
/// Since M65 (ADR-0071) the record names its rider — the boundary
/// declared where it stands, the funnel's and the IME route's drops
/// tellable apart from the mapping arms' on one log.
fn note_drop(request: &accesskit::ActionRequest, species: alacer_core::RouteDropSpecies) {
    alacer_core::route_drop::note_route_drop(alacer_core::RouteDropRecord {
        action: action_tag(request.action),
        species,
        rider: alacer_core::RouteDropRider::Boundary,
        target: Some(request.target_node.0),
    });
}

/// Maps an AccessKit `ActionRequest` onto the core action vocabulary
/// (ADR-0016): one variant per AccessKit action the framework has a widget
/// contract for, the request's `ScrollUnit` data carried through. Actions
/// with no consumer in the vocabulary map to `None` — they are dropped at
/// the boundary (traced, once, with the action name, and — since M57,
/// ADR-0063 — streamed as the route-drop trail's own fact) instead of
/// being munged into a press: a `Focus` request that clicked something
/// would be a correctness bug, not a fallback.
///
/// Public since the action tier's integration cut because the mapping is
/// the boundary's own contract, the exact inverse of the sink's
/// `advertised_actions` table (ADR-0161): a headless AT simulation — the
/// loop a live screen reader runs, the word the wire says read off the
/// `TreeUpdate`, the ask sent as the `ActionRequest` it invites — crosses
/// this door exactly where the window loop does. An embedding consumer
/// that drives the pipeline without a window rides the same inverse
/// table, so the two halves of the action tier's vocabulary cannot drift:
/// a kind the sink advertises but the boundary refuses to map fails the
/// ask-for-ask suite (`alacer-testing/tests/at_action_loop.rs`) instead of
/// compiling silently apart.
#[must_use = "a dropped ask is a fact — the `None` names the refusal, never a munge onto the press"]
pub fn map_action_request(
    request: &accesskit::ActionRequest,
) -> Option<alacer_core::widget::A11yAction> {
    use accesskit::{Action, ActionData, ScrollUnit as PlatformUnit};
    use alacer_core::widget::{A11yAction as Core, ScrollUnit, TextSelection};

    // Carries the request's scroll unit through, defaulting to one item —
    // the granularity an AT means when it sends no unit at all.
    let unit = |data: Option<&ActionData>| -> ScrollUnit {
        match data {
            Some(ActionData::ScrollUnit(PlatformUnit::Page)) => ScrollUnit::Page,
            _ => ScrollUnit::Item,
        }
    };

    // The value tier (M11, ADR-0017): the payload rides the request, so a
    // mapping without it is a munge — a SetValue with no `Value` data is
    // dropped at the boundary, traced, exactly like an unknown action —
    // and the drop streams its own fact (M57, ADR-0063), the species
    // naming the payload the ask never carried.
    let value = |request: &accesskit::ActionRequest, data: Option<&ActionData>| -> Option<String> {
        match data {
            Some(ActionData::Value(text)) => Some(text.to_string()),
            other => {
                tracing::trace!(?other, "accesskit value action dropped: no payload");
                note_drop(request, alacer_core::RouteDropSpecies::NoPayload);
                None
            }
        }
    };

    match request.action {
        Action::Click => Some(Core::DefaultPress),
        Action::Increment => Some(Core::Increment),
        Action::Decrement => Some(Core::Decrement),
        Action::ScrollUp => Some(Core::ScrollUp(unit(request.data.as_ref()))),
        Action::ScrollDown => Some(Core::ScrollDown(unit(request.data.as_ref()))),
        // The AT's horizontal vocabulary (M91, ADR-0095): the pair
        // maps like its vertical siblings — the request's unit carried
        // through, the consuming widget the same scroll area the
        // vertical pair rides.
        Action::ScrollLeft => Some(Core::ScrollLeft(unit(request.data.as_ref()))),
        Action::ScrollRight => Some(Core::ScrollRight(unit(request.data.as_ref()))),
        Action::SetValue => value(request, request.data.as_ref()).map(Core::SetValue),
        Action::ReplaceSelectedText => {
            value(request, request.data.as_ref()).map(Core::ReplaceSelectedText)
        }
        Action::SetTextSelection => match request.data.as_ref() {
            Some(ActionData::SetTextSelection(selection)) => {
                // The single-node selection contract (ADR-0017): Alacer's
                // editable nodes carry their own value, so the AT's
                // character indexes map straight through. A position aimed
                // at another node cannot be honored here and is dropped —
                // the drop streaming its own fact (M57, ADR-0063), the
                // aim riding verbatim.
                if selection.anchor.node != request.target_node
                    || selection.focus.node != request.target_node
                {
                    tracing::trace!(
                        ?selection,
                        "accesskit SetTextSelection dropped: positions off target"
                    );
                    note_drop(request, alacer_core::RouteDropSpecies::OffTargetSelection);
                    None
                } else {
                    Some(Core::SetTextSelection(TextSelection::new(
                        selection.anchor.character_index,
                        selection.focus.character_index,
                    )))
                }
            }
            other => {
                tracing::trace!(?other, "accesskit value action dropped: no payload");
                note_drop(request, alacer_core::RouteDropSpecies::NoPayload);
                None
            }
        },
        other => {
            tracing::trace!(?other, "accesskit action dropped: no widget contract yet");
            note_drop(request, alacer_core::RouteDropSpecies::UnknownAction);
            None
        }
    }
}

/// The OS setting adapter (§7.2 pass 8, ADR-0080): the platform's own
/// [`alacer_core::settings::SettingSeam`] — the dark-mode fact winit
/// reports for the window, the adapter the platform owns (ADR-0009,
/// the clipboard engine's precedent). The app installs an OS palette
/// itself when it wants palette-following; the adapter's job is the
/// fact alone: the window's opening `theme()` and every
/// `ThemeChanged` event push the fact through
/// [`alacer_core::passes::PassPipeline::set_settings`], the door
/// broadcasts `Change::PAINT` and streams the record — the vocabulary
/// never polls.
#[derive(Debug, Clone, Copy)]
pub struct WinitSettings {
    /// The OS's dark-mode fact, captured where the platform knows it —
    /// never re-read per frame, never polled.
    dark: bool,
}

impl WinitSettings {
    /// The adapter for the window's reported fact — `None` when the
    /// platform reports no fact (the honest absence: nothing is
    /// installed, the canon light resolves, and a flip can never
    /// silently re-paint an app on a platform that cannot answer).
    #[must_use]
    pub fn from_theme(theme: Option<Theme>) -> Option<Self> {
        theme.map(|theme| Self {
            dark: theme == Theme::Dark,
        })
    }
}

impl alacer_core::settings::SettingSeam for WinitSettings {
    fn dark_mode(&self) -> bool {
        self.dark
    }

    /// winit reports no reduced-motion fact — the OS's motion
    /// preference lives below the windowing layer's vocabulary — so the
    /// adapter answers the honest absence (ADR-0083's adapter rule: a
    /// platform that reports no fact answers the absence, never a
    /// guess). An app that reads the fact through its own channels
    /// installs its own seam through the same door.
    fn reduced_motion(&self) -> bool {
        false
    }

    /// winit reports no high-contrast fact — the OS's contrast
    /// preference lives below the windowing layer's vocabulary, the
    /// same below-the-vocabulary position the motion fact holds — so
    /// the adapter answers the honest absence (ADR-0085 rides ADR-0083's
    /// adapter rule: a platform that reports no fact answers the
    /// absence, never a guess). An app that reads the fact through its
    /// own channels installs its own seam through the same door.
    fn high_contrast(&self) -> bool {
        false
    }

    /// winit reports no accent-color fact — the OS's accent lives
    /// below the windowing layer's vocabulary, the same
    /// below-the-vocabulary position the motion and contrast facts
    /// hold — so the adapter answers the honest absence (ADR-0087
    /// rides ADR-0083's adapter rule: a platform that reports no fact
    /// answers the absence, never a guess; `None` is the fact riding
    /// its presence, never a guessed color). An app that reads the
    /// accent through its own channels installs its own seam through
    /// the same door.
    fn accent_color(&self) -> Option<alacer_core::color::Color> {
        None
    }

    /// winit reports no reduced-transparency fact — the OS's
    /// transparency preference lives below the windowing layer's
    /// vocabulary, the same below-the-vocabulary position the motion,
    /// contrast, and accent facts hold — so the adapter answers the
    /// honest absence (ADR-0158 rides ADR-0083's adapter rule: a
    /// platform that reports no fact answers the absence, never a
    /// guess; `false` is effects allowed, never a guessed ask). An app
    /// that reads the fact through its own channels installs its own
    /// seam through the same door.
    fn reduced_transparency(&self) -> bool {
        false
    }

    /// winit reports no text-scale fact — the OS's preferred text size
    /// lives below the windowing layer's vocabulary, the same
    /// below-the-vocabulary position the motion, contrast, accent, and
    /// transparency facts hold — so the adapter answers the honest
    /// absence (ADR-0159 rides ADR-0083's adapter rule: a platform that
    /// reports no fact answers the absence, never a guess; `None` is
    /// the fact riding its presence, never a guessed multiplier). An
    /// app that reads the fact through its own channels installs its
    /// own seam through the same door.
    fn text_scale(&self) -> Option<f32> {
        None
    }
}

/// The winit platform (M186): stock winit behind the [`Platform`] seam.
///
/// The default platform every `AlacerApp` gets. It owns the event loop, the
/// window (with its present target), the AccessKit adapter, and the hot-reload
/// proxy; the app owns what the events mean.
pub struct WinitPlatform {
    /// The config `new` was given: the fallback when the loop is started
    /// without a per-window [`open_window`](Platform::open_window) call.
    config: WindowConfig,
    /// The configs the app opened, in window order (M213). Drained by the
    /// first `resumed`, which creates one winit window per config.
    configs: Vec<WindowConfig>,
    backend_preference: BackendPreference,
    /// The live windows, in the same order as the app's drivers.
    windows: Vec<WinitWindowEntry>,
    proxy: Option<EventLoopProxy<PlatformEvent>>,
    patch_channel: Option<PatchChannel>,
    /// The menubar tree waiting for the loop (M220 macOS, M231 Windows):
    /// installed in `resumed`, where the `ActiveEventLoop` (and its proxy)
    /// exists.
    #[cfg(all(
        feature = "native-menu",
        any(target_os = "macos", target_os = "windows")
    ))]
    menu_model: Option<MenuModel>,
    /// The installed native menubar, kept alive for the app's lifetime.
    #[cfg(all(
        feature = "native-menu",
        any(target_os = "macos", target_os = "windows")
    ))]
    native_menu: Option<crate::native_menu::NativeMenu>,
}

/// One winit window and the state that belongs to it (M213): its present
/// target, its AccessKit adapter, and its keyboard modifiers. The app's
/// matching slot owns the pipeline and focus; this owns the native window.
struct WinitWindowEntry {
    id: WindowId,
    window: WinitWindow,
    adapter: Adapter,
    modifiers: alacer_core::events::Modifiers,
}

/// The single-window adapter (M186): presents one [`PlatformDriver`] as the
/// whole window set, so `Platform::run` stays the one-window door.
struct SingleWindowDriver<'a>(&'a mut dyn PlatformDriver);

impl MultiWindowDriver for SingleWindowDriver<'_> {
    fn window_count(&self) -> usize {
        1
    }

    fn window_driver(&mut self, _index: usize) -> &mut dyn PlatformDriver {
        self.0
    }

    fn window_closed(&mut self, _index: usize) -> bool {
        true
    }

    fn close_requested(&mut self, _index: usize) -> CloseRequest {
        self.0.close_requested()
    }
}

impl WinitPlatform {
    /// A platform that will open `config`'s window with `backend`'s present
    /// path (the env override still applies, [`BackendPreference::software_env`]).
    #[must_use]
    pub fn new(config: WindowConfig, backend: BackendPreference) -> Self {
        Self {
            config,
            configs: Vec::new(),
            // The env's own override (the docs' `ALACER_SOFTWARE=1`, now
            // the platform's own): the caller's preference stands unless
            // the env names the software path.
            backend_preference: backend
                .software_env(std::env::var_os("ALACER_SOFTWARE").as_deref()),
            windows: Vec::new(),
            proxy: None,
            patch_channel: None,
            #[cfg(all(
                feature = "native-menu",
                any(target_os = "macos", target_os = "windows")
            ))]
            menu_model: None,
            #[cfg(all(
                feature = "native-menu",
                any(target_os = "macos", target_os = "windows")
            ))]
            native_menu: None,
        }
    }

    /// Runs the one winit loop over every window, routing by `WindowId`.
    fn run_loop(&mut self, driver: &mut dyn MultiWindowDriver) -> Result<(), PlatformError> {
        // Windows DPI awareness (M234, ADR-0244): these are the default
        // event-loop attributes, and winit's Windows default is
        // `dpi_aware: true`. Building the loop therefore calls winit's
        // `become_dpi_aware()`, which requests per-monitor-v2
        // (`SetProcessDpiAwarenessContext(PER_MONITOR_AWARE_V2)`) and falls
        // back by OS version. Alacer never calls `with_dpi_aware(false)`:
        // the process must be per-monitor aware before the first window, or
        // `WM_DPICHANGED` is never delivered.
        let event_loop = EventLoop::with_user_event()
            .build()
            .map_err(PlatformError::Loop)?;
        event_loop.set_control_flow(ControlFlow::Wait);
        let proxy = event_loop.create_proxy();
        if let Some(channel) = self.patch_channel.take() {
            channel.attach(proxy.clone());
        }
        self.proxy = Some(proxy);
        let mut handler = WinitHandler {
            platform: self,
            driver,
        };
        event_loop
            .run_app(&mut handler)
            .map_err(PlatformError::Loop)
    }
}

impl Platform for WinitPlatform {
    fn open_window(&mut self, config: &WindowConfig) -> Result<(), PlatformError> {
        // winit creates the window in `resumed`, where the ActiveEventLoop
        // exists; recording the config is the whole pre-loop step. One call
        // per window (M213).
        self.config = config.clone();
        self.configs.push(config.clone());
        Ok(())
    }

    fn run(&mut self, driver: &mut dyn PlatformDriver) -> Result<(), PlatformError> {
        self.run_loop(&mut SingleWindowDriver(driver))
    }

    fn clipboard(&self) -> std::rc::Rc<dyn alacer_core::clipboard::ClipboardSeam> {
        std::rc::Rc::new(crate::clipboard::ArboardClipboard::new())
    }

    fn attach_patch_channel(&mut self, channel: PatchChannel) {
        self.patch_channel = Some(channel);
    }

    fn attach_menu(&mut self, menu: MenuModel) {
        #[cfg(all(
            feature = "native-menu",
            any(target_os = "macos", target_os = "windows")
        ))]
        {
            self.menu_model = Some(menu);
        }
        #[cfg(not(all(
            feature = "native-menu",
            any(target_os = "macos", target_os = "windows")
        )))]
        {
            // Documented no-op (ADR-0241): the model is the in-app
            // vocabulary everywhere else; only macOS and Windows own a
            // native menubar.
            let _ = menu;
            tracing::debug!(
                target: "alacer::platform",
                "native menus are macOS/Windows-only (M220/M231); the model is accepted and not shown"
            );
        }
    }
}

impl MultiWindowPlatform for WinitPlatform {
    fn run_windows(&mut self, driver: &mut dyn MultiWindowDriver) -> Result<(), PlatformError> {
        self.run_loop(driver)
    }
}

/// The winit event-loop adapter (M186, M213): translates winit's events into
/// the seam's normalized [`PlatformDriver`] calls, one window at a time.
struct WinitHandler<'a> {
    platform: &'a mut WinitPlatform,
    driver: &'a mut dyn MultiWindowDriver,
}

impl ApplicationHandler<PlatformEvent> for WinitHandler<'_> {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        let Self { platform, driver } = self;
        let configs = if platform.configs.is_empty() {
            vec![platform.config.clone()]
        } else {
            std::mem::take(&mut platform.configs)
        };
        // M220/M231: the native menubar, once the loop (and its proxy)
        // exists. The model was handed over by the app before `run`; a native
        // failure is logged and the windows still open (the menubar is
        // platform chrome, never a reason to lose the frame). On Windows the
        // adapter builds the `HMENU` menu and routes its ids; the platform
        // loop's `unsafe` attach is the documented live leg
        // (`docs/production/windows-menus.md`).
        #[cfg(all(
            feature = "native-menu",
            any(target_os = "macos", target_os = "windows")
        ))]
        if let Some(model) = platform.menu_model.take()
            && let Some(proxy) = platform.proxy.clone()
        {
            match crate::native_menu::NativeMenu::install(&model, proxy) {
                Ok(menu) => platform.native_menu = Some(menu),
                Err(error) => tracing::error!(
                    target: "alacer::platform",
                    "native menu install failed: {error}"
                ),
            }
        }
        for config in configs
            .into_iter()
            .take(driver.window_count().saturating_sub(platform.windows.len()))
        {
            let attrs = config.attributes();
            let window = match event_loop.create_window(attrs) {
                Ok(window) => Arc::new(window),
                Err(error) => {
                    tracing::error!("window creation failed: {error}");
                    continue;
                }
            };
            let id = window.id();
            // ADR-5 + accesskit contract: the adapter must exist before the
            // window is shown for the first time.
            let Some(proxy) = platform.proxy.clone() else {
                tracing::error!("no event-loop proxy: the window cannot be shown");
                continue;
            };
            let adapter =
                Adapter::with_event_loop_proxy::<PlatformEvent>(event_loop, &window, proxy);
            window.set_visible(true);
            // The present target is the window's physical extent (M205):
            // the config's size is logical, winit already scaled it by the
            // monitor's factor when it created the window. A window the OS
            // has not mapped yet may report a zero extent; the configured
            // logical size, scaled, is the honest fallback.
            let scale = ScaleFactor::new(window.scale_factor());
            let size = window.inner_size();
            let (width, height) = if size.width == 0 || size.height == 0 {
                let (configured_width, configured_height) = config.size();
                (
                    scale.physical_px(configured_width).max(1),
                    scale.physical_px(configured_height).max(1),
                )
            } else {
                (size.width, size.height)
            };
            let mut winit_window = WinitWindow {
                scale,
                pending_scale: PendingScale::new(),
                monitors: MonitorList::default(),
                current_monitor: None,
                window,
                backend: None,
                #[cfg(feature = "backend-softbuffer")]
                framebuffer: None,
                pending: PendingFrame::new(),
                recovery: RecoveryState::new(),
            };
            winit_window.refresh_monitor_list();
            if let Err(error) =
                winit_window.ensure_backend(platform.backend_preference, (width, height))
            {
                tracing::error!("backend startup failed: {error}");
                continue;
            }
            let index = platform.windows.len();
            platform.windows.push(WinitWindowEntry {
                id,
                window: winit_window,
                adapter,
                modifiers: alacer_core::events::Modifiers::default(),
            });
            driver
                .window_driver(index)
                .resumed(&mut platform.windows[index].window);
        }
    }

    #[expect(
        clippy::too_many_lines,
        reason = "the winit event dispatcher is one match over the platform's vocabulary; splitting it would scatter the per-window routing order the loop depends on"
    )]
    fn window_event(
        &mut self,
        event_loop: &ActiveEventLoop,
        window_id: WindowId,
        event: WindowEvent,
    ) {
        let Self { platform, driver } = self;
        let Some(index) = platform
            .windows
            .iter()
            .position(|entry| entry.id == window_id)
        else {
            return;
        };
        if matches!(event, WindowEvent::CloseRequested) {
            // M214: the app may veto this close; the default is close.
            if driver.close_requested(index).keeps_open() {
                tracing::debug!(
                    target: "alacer::platform",
                    window = index,
                    "close request vetoed: the window stays open"
                );
                return;
            }
            // One window closed: drop its state, keep the rest. The loop
            // ends only when the last one is gone (M213).
            platform.windows.remove(index);
            if driver.window_closed(index) {
                event_loop.exit();
            }
            return;
        }
        let WinitWindowEntry {
            window,
            adapter,
            modifiers,
            ..
        } = &mut platform.windows[index];
        // AccessKit observes every platform event, per window.
        adapter.process_event(&window.window, &event);
        let driver = driver.window_driver(index);
        // M214: the lifecycle facts the OS owns route first; a handled
        // event never falls through to the input arms.
        if route_lifecycle(driver, window, &event) {
            return;
        }

        match event {
            WindowEvent::Resized(size) => {
                // Per-monitor DPI (M205): the window's scale is the
                // monitor's, and winit keeps it current across a move.
                // Re-read it here so a resize racing the scale event
                // never lays out against a stale factor. M215: a resize is
                // also a documented monitor-refresh point, since winit 0.30
                // reports no hotplug event.
                window.sync_scale();
                window.refresh_monitor_list();
                let width = size.width.max(1);
                let height = size.height.max(1);
                window.resize(width, height);
                driver.resized(window, width, height);
            }
            // A move can cross monitors (and the monitor arrangement can
            // change while the window is there). winit 0.30 has no hotplug
            // event, so this is a documented refresh point (M215): re-read
            // the monitor list and the window's current monitor. The scale
            // adoption itself is `ScaleFactorChanged`, which winit emits when
            // the destination monitor's DPI differs.
            WindowEvent::Moved(_position) => {
                window.refresh_monitor_list();
            }
            // A scale change is a resize in physical space (M205,
            // ADR-0225): the same logical layout maps onto a different
            // pixel grid. On Windows this event is `WM_DPICHANGED` (M234,
            // ADR-0244): the OS hands winit a suggested window rect for the
            // monitor's new DPI, and winit turns it into the physical inner
            // size that preserves the logical extent, offering it through
            // `inner_size_writer`. The suggested rect is honored: the
            // writer is dropped, so winit applies its default (and leaves
            // fullscreen/maximized windows at their old physical size); the
            // `Resized` event that follows carries the size to the present
            // target. Applying the scale now, re-sizing the target and
            // driving the resize path (which marks the frame dirty) means
            // the next redraw re-renders at the new scale with no lost
            // damage.
            WindowEvent::ScaleFactorChanged {
                scale_factor,
                inner_size_writer,
            } => {
                drop(inner_size_writer);
                // M215 (ADR-0266): stage the monitor's factor instead of
                // applying it mid-frame. Input reads the staged fact
                // (`WinitWindow::scale`), and the present applies it once at
                // the frame boundary, so a frame laid out at one factor is
                // never painted at another. The present target still resizes
                // now to the OS's physical extent (the M205 conversion).
                window.stage_scale(ScaleFactor::new(scale_factor));
                window.refresh_monitor_list();
                let (width, height) = window.inner_size();
                let width = width.max(1);
                let height = height.max(1);
                window.resize(width, height);
                driver.resized(window, width, height);
                window.request_redraw();
            }
            WindowEvent::RedrawRequested => {
                driver.redraw(window);
                // The a11y frame boundary (ADR-0015): the tick produced this
                // frame's delta and the sink holds its `TreeUpdate`; drain it
                // now, while the pass that built it is still this frame. Each
                // window drains its own sink into its own adapter.
                let updates = driver.a11y_updates();
                for update in updates {
                    adapter.update_if_active(|| update);
                }
            }
            WindowEvent::ThemeChanged(theme) => {
                driver.theme_changed(theme == Theme::Dark);
            }
            WindowEvent::CursorMoved { position, .. } => {
                // The pointer arrives in physical pixels; the app hit-tests
                // in logical ones (M205, ADR-0225). Quantize the physical
                // coordinate exactly as before, then divide at this one
                // boundary point.
                let physical = Point::new(
                    alacer_core::num::i32_to_f32(f64_to_i32(position.x)),
                    alacer_core::num::i32_to_f32(f64_to_i32(position.y)),
                );
                driver.cursor_moved(window.scale().point_to_logical(physical));
            }
            WindowEvent::CursorLeft { .. } => {
                driver.cursor_left(window);
            }
            WindowEvent::MouseInput { state, button, .. } => {
                if let Some(button) = mouse_button(button) {
                    driver.mouse_input(state == ElementState::Pressed, button);
                }
            }
            WindowEvent::MouseWheel { delta, .. } => {
                // Pixel deltas are physical; line deltas are already
                // logical lines (M205, ADR-0225).
                driver.wheel(wheel_delta(delta, window.scale()));
            }
            WindowEvent::ModifiersChanged(changed) => {
                let state = changed.state();
                modifiers.shift = state.shift_key();
                modifiers.control = state.control_key();
                modifiers.alt = state.alt_key();
                modifiers.meta = state.super_key();
            }
            // Keyboard routes to the focused widget (§10.3) — focus-routed,
            // never hit-tested. Editing acts on presses; releases pass too
            // (widgets decide).
            WindowEvent::KeyboardInput { event, .. } => {
                let mapped = keys::map_key(
                    &event.logical_key,
                    event.text.as_deref(),
                    event.state,
                    *modifiers,
                );
                driver.key(mapped);
            }
            // IME composition (§10.3): preedit is composing input; commit is
            // final text. Enabled/Disabled carry no widget-level meaning —
            // the pipeline's ImeRequest owns the attachment decision.
            WindowEvent::Ime(ime) => {
                if let Some(mapped) = keys::map_ime_event(&ime) {
                    driver.ime(mapped);
                }
            }
            _ => {}
        }
    }

    fn user_event(&mut self, _event_loop: &ActiveEventLoop, event: PlatformEvent) {
        let Self { platform, driver } = self;
        match event {
            PlatformEvent::AccessKit(access) => {
                let Some(index) = platform
                    .windows
                    .iter()
                    .position(|entry| entry.id == access.window_id)
                else {
                    return;
                };
                match access.window_event {
                    AccessKitWindowEvent::InitialTreeRequested => {
                        if let Some(update) = driver.window_driver(index).initial_tree() {
                            platform.windows[index].adapter.update_if_active(|| update);
                        }
                    }
                    AccessKitWindowEvent::ActionRequested(request) => {
                        driver.window_driver(index).a11y_action(&request);
                    }
                    AccessKitWindowEvent::AccessibilityDeactivated => {}
                }
            }
            // A patch is a source change, not a window's: every window
            // regenerates its view, each against its own pipeline.
            PlatformEvent::Patch => {
                for index in 0..driver.window_count() {
                    driver.window_driver(index).user_event(PlatformEvent::Patch);
                }
            }
            // The menubar is app-global: one dispatch, through window 0's
            // shared dispatcher.
            PlatformEvent::Menu(action) => {
                if driver.window_count() > 0 {
                    driver.window_driver(0).menu(action);
                }
            }
        }
    }

    fn about_to_wait(&mut self, _event_loop: &ActiveEventLoop) {
        let Self { platform, driver } = self;
        for index in 0..platform.windows.len() {
            let window = &mut platform.windows[index].window;
            driver.window_driver(index).about_to_wait(window);
        }
    }
}

/// Routes the lifecycle events the OS owns (M214): occlusion (the A7 idle
/// contract's input), focus, and position. Answers whether the event was
/// one of them, so the input arms never see it.
fn route_lifecycle(
    driver: &mut dyn PlatformDriver,
    window: &WinitWindow,
    event: &WindowEvent,
) -> bool {
    match event {
        WindowEvent::Occluded(occluded) => driver.occluded(*occluded),
        WindowEvent::Focused(focused) => driver.focused(*focused),
        WindowEvent::Moved(position) => {
            let physical = Point::new(
                alacer_core::num::i32_to_f32(position.x),
                alacer_core::num::i32_to_f32(position.y),
            );
            driver.moved(window.scale().point_to_logical(physical));
        }
        _ => return false,
    }
    true
}

/// The winit window and its present target (M186): the [`PlatformWindow`]
/// implementation the driver drives.
struct WinitWindow {
    window: Arc<Window>,
    /// The window's current DPI factor (M205): the monitor's, carried on the
    /// window so a frame converts with the factor it was laid out under and
    /// [`WindowEvent::ScaleFactorChanged`] is one field write, not a
    /// re-query through every seam.
    scale: ScaleFactor,
    /// A scale the OS reported between passes (M215, ADR-0266): applied once at
    /// the next frame boundary so one frame converts with one factor.
    pending_scale: PendingScale,
    /// The monitors as the OS last reported them (M215): refreshed on resume,
    /// on every move and resize, and through the explicit door. `winit` 0.30
    /// has no hotplug event, so this is a polled fact.
    monitors: MonitorList,
    /// The monitor the window sits on, as of the last refresh.
    current_monitor: Option<MonitorId>,
    backend: Option<Backend>,
    /// The softbuffer path's persistent framebuffer: partial paint repaints
    /// damage regions onto this instead of re-rasterizing everything (§9.3).
    #[cfg(feature = "backend-softbuffer")]
    framebuffer: Option<tiny_skia::Pixmap>,
    /// The damage-retention rule (M210): a frame the present path skipped
    /// stays owed and the next attempt repaints in full.
    pending: PendingFrame,
    /// The device-loss recovery budgets (M210).
    recovery: RecoveryState,
}

impl WinitWindow {
    /// The window's DPI factor for a conversion *now* (M205, M215): the
    /// staged monitor fact if the OS already reported it, else the carried
    /// one. Input never waits for the frame boundary; paint does.
    fn scale(&self) -> ScaleFactor {
        self.pending_scale.effective(self.scale)
    }

    /// Records a scale at the frame boundary (M215): the one place the
    /// carried factor moves.
    fn set_scale(&mut self, scale: ScaleFactor) {
        if self.scale != scale {
            tracing::debug!(
                target: "alacer::platform",
                from = self.scale.get(),
                to = scale.get(),
                "the window's DPI factor moved (per-monitor scale)"
            );
            self.scale = scale;
        }
    }

    /// Stages a scale the OS reported between passes (M215, ADR-0266).
    fn stage_scale(&mut self, scale: ScaleFactor) {
        self.pending_scale.stage(scale);
    }

    /// Applies a staged scale at the frame boundary: the top of the present,
    /// before any geometry converts.
    fn apply_pending_scale(&mut self) {
        if let Some(scale) = self.pending_scale.take() {
            self.set_scale(scale);
        }
    }

    /// Re-reads the scale winit reports (the monitor's): the per-monitor DPI
    /// query, staged so the next frame boundary applies it.
    fn sync_scale(&mut self) {
        self.stage_scale(ScaleFactor::new(self.window.scale_factor()));
    }

    /// Reconciles the monitor model with the OS's current view (M215,
    /// ADR-0266) and follows the window's current monitor.
    ///
    /// `winit` 0.30 has no `MonitorAdded`/`MonitorRemoved` event, so this is
    /// called at the documented refresh points: resume (the first query),
    /// every `Moved` and `Resized` (the OS's own hints that the arrangement
    /// may have changed), and the explicit [`PlatformWindow::refresh_monitors`]
    /// door. A monitor that stayed keeps its id through a scale change; a
    /// plugged or unplugged one appears in the returned delta.
    fn refresh_monitor_list(&mut self) -> MonitorList {
        let handles: Vec<winit::monitor::MonitorHandle> =
            self.window.available_monitors().collect();
        let specs: Vec<MonitorSpec> = handles
            .iter()
            .map(|handle| {
                let position = handle.position();
                let size = handle.size();
                MonitorSpec::new(
                    handle.name(),
                    Point::new(
                        alacer_core::num::i32_to_f32(position.x),
                        alacer_core::num::i32_to_f32(position.y),
                    ),
                    Size::new(
                        alacer_core::num::u32_to_f32(size.width),
                        alacer_core::num::u32_to_f32(size.height),
                    ),
                    ScaleFactor::new(handle.scale_factor()),
                )
            })
            .collect();
        let primary = self
            .window
            .primary_monitor()
            .and_then(|primary| handles.iter().position(|handle| *handle == primary));
        let current = self
            .window
            .current_monitor()
            .and_then(|current| handles.iter().position(|handle| *handle == current));
        let delta = self.monitors.refresh(&specs, primary);
        if delta.has_hotplug() {
            tracing::debug!(
                target: "alacer::platform",
                added = delta.added().len(),
                removed = delta.removed().len(),
                "the monitor set changed (polled: winit 0.30 has no hotplug event)"
            );
        }
        self.current_monitor = current
            .and_then(|index| self.monitors.monitors().get(index))
            .map(Monitor::id);
        self.monitors.clone()
    }

    /// Builds the present target at `size`, in **physical** pixels (M205:
    /// the window's extent, never the logical config size).
    fn ensure_backend(
        &mut self,
        preference: BackendPreference,
        size: (u32, u32),
    ) -> Result<(), PlatformError> {
        #[cfg(not(any(feature = "backend-wgpu", feature = "backend-softbuffer")))]
        let _ = size;
        if self.backend.is_some() {
            return Ok(());
        }
        match preference {
            #[cfg(feature = "backend-wgpu")]
            BackendPreference::Wgpu => self.build_wgpu_backend(size),
            #[cfg(feature = "backend-softbuffer")]
            BackendPreference::Softbuffer => self.build_softbuffer_backend(size),
            // The build compiled this preference's backend out (M34,
            // ADR-0040): the refusal is typed and names the preference.
            #[cfg(not(all(feature = "backend-wgpu", feature = "backend-softbuffer")))]
            other => Err(PlatformError::BackendUnavailable {
                requested: other.name(),
            }),
        }
    }

    /// Builds the wgpu present path (the window's surface + the renderer).
    #[cfg(feature = "backend-wgpu")]
    fn build_wgpu_backend(&mut self, size: (u32, u32)) -> Result<(), PlatformError> {
        let surface = wgpu::Instance::new(instance_descriptor())
            .create_surface(self.window.clone())
            .map_err(BackendError::SurfaceCreation)
            .map_err(PlatformError::Backend)?;
        let (renderer, _config) =
            WgpuRenderer::new(&surface, size).map_err(PlatformError::Backend)?;
        self.backend = Some(Backend::Wgpu(Box::new(WgpuBackend { surface, renderer })));
        Ok(())
    }

    /// Builds the softbuffer present path (the presenter over the window's
    /// raw handles).
    #[cfg(feature = "backend-softbuffer")]
    fn build_softbuffer_backend(&mut self, size: (u32, u32)) -> Result<(), PlatformError> {
        let display: Arc<dyn HasDisplayHandle> = Arc::new(self.window.clone());
        let window_handle: Arc<dyn HasWindowHandle> = Arc::new(self.window.clone());
        let mut presenter =
            SoftbufferPresenter::new(display, window_handle).map_err(PlatformError::Softbuffer)?;
        presenter
            .resize(size.0, size.1)
            .map_err(PlatformError::Softbuffer)?;
        self.backend = Some(Backend::Softbuffer(presenter));
        Ok(())
    }

    /// The wgpu ladder: a NONE frame skips, a FULL frame re-renders, a
    /// partial frame re-renders the damage regions on the GPU path. A
    /// skipped or failed frame stays owed (M210); a device loss
    /// re-establishes the present path and repaints the same frame in full.
    #[cfg(feature = "backend-wgpu")]
    fn present_wgpu(
        &mut self,
        scene: &SceneSnapshot,
        damage: &Damage,
        glyph_source: &mut ThreadLocalGlyphSource,
    ) {
        let Some(Backend::Wgpu(backend)) = &mut self.backend else {
            return;
        };
        let outcome = if damage.is_empty() {
            Ok(PresentOutcome::Presented) // nothing changed; the last presented frame stands
        } else if damage.is_full() {
            backend
                .renderer
                .render(scene, glyph_source, &backend.surface)
        } else {
            backend
                .renderer
                .render_partial(scene, damage, glyph_source, &backend.surface)
        };
        match outcome {
            Ok(PresentOutcome::Presented) => {
                self.pending.presented();
                self.recovery.on_presented();
            }
            Ok(PresentOutcome::Skipped) => {
                // The surface was unavailable: keep the damage owed and
                // ask for the frame that will repaint it in full.
                self.pending.defer();
                self.window.request_redraw();
            }
            Err(BackendError::DeviceLost(loss)) => {
                self.pending.defer();
                self.recover_device(loss, scene, glyph_source);
            }
            Err(BackendError::SurfaceLost) => {
                self.pending.defer();
                self.rebuild_present_path(scene, glyph_source);
            }
            Err(BackendError::OutOfMemory) => {
                self.pending.defer();
                self.window.request_redraw();
                tracing::error!("wgpu out of memory; the frame stays owed");
                note_frame_refusal(FrameRefusalRecord {
                    species: FrameRefusalSpecies::RenderFailed,
                    node: None,
                });
            }
            Err(error) => {
                self.pending.defer();
                self.window.request_redraw();
                tracing::error!("wgpu render failed: {error}");
                // The frame tier's fact (ADR-0077): the stage that refused
                // names itself — the full path's draw or the partial repaint.
                let species = if damage.is_full() {
                    FrameRefusalSpecies::RenderFailed
                } else {
                    FrameRefusalSpecies::PartialRepaintFailed
                };
                note_frame_refusal(FrameRefusalRecord {
                    species,
                    node: None,
                });
            }
        }
    }

    /// The window's physical extent, at least 1×1.
    #[cfg(feature = "backend-wgpu")]
    fn physical_extent(&self) -> (u32, u32) {
        let size = self.window.inner_size();
        (size.width.max(1), size.height.max(1))
    }

    /// Re-establishes the present path after a device loss (M210): the
    /// documented choice is the software presenter when this build has one
    /// (no device to lose, the same scene through the same pixel contract),
    /// else one fresh wgpu device. The app state is upstream in the pipeline;
    /// only the present target is rebuilt, and the owed frame repaints in
    /// full through the new path.
    #[cfg(feature = "backend-wgpu")]
    fn recover_device(
        &mut self,
        loss: DeviceLoss,
        scene: &SceneSnapshot,
        glyph_source: &mut ThreadLocalGlyphSource,
    ) {
        let action = self
            .recovery
            .on_device_lost(loss, cfg!(feature = "backend-softbuffer"));
        tracing::warn!(?loss, ?action, "recovering from device loss");
        match action {
            DeviceAction::Ignore => {}
            DeviceAction::FallBackToSoftware => {
                self.backend = None;
                #[cfg(feature = "backend-softbuffer")]
                {
                    self.framebuffer = None;
                    let (width, height) = self.physical_extent();
                    if let Err(error) = self.build_softbuffer_backend((width, height)) {
                        tracing::error!("software fallback after device loss failed: {error}");
                    } else {
                        self.present_softbuffer(scene, &Damage::FULL, width, height, glyph_source);
                    }
                }
            }
            DeviceAction::Recreate => {
                self.backend = None;
                let (width, height) = self.physical_extent();
                if let Err(error) = self.build_wgpu_backend((width, height)) {
                    tracing::error!("wgpu device recreate failed: {error}");
                } else {
                    self.present_wgpu(scene, &Damage::FULL, glyph_source);
                }
            }
            DeviceAction::Degraded => {
                self.backend = None;
                tracing::error!(
                    "device lost and no recovery path is left; keeping the app alive without a present target"
                );
            }
        }
    }

    /// Rebuilds the present path after the surface stayed lost through the
    /// reconfigure budget (M210): software when available, else wgpu.
    #[cfg(feature = "backend-wgpu")]
    fn rebuild_present_path(
        &mut self,
        scene: &SceneSnapshot,
        glyph_source: &mut ThreadLocalGlyphSource,
    ) {
        self.backend = None;
        let (width, height) = self.physical_extent();
        #[cfg(feature = "backend-softbuffer")]
        {
            self.framebuffer = None;
            if let Err(error) = self.build_softbuffer_backend((width, height)) {
                tracing::error!("software fallback after surface loss failed: {error}");
            } else {
                self.present_softbuffer(scene, &Damage::FULL, width, height, glyph_source);
            }
        }
        #[cfg(not(feature = "backend-softbuffer"))]
        {
            if let Err(error) = self.build_wgpu_backend((width, height)) {
                tracing::error!("wgpu surface rebuild failed: {error}");
            } else {
                self.present_wgpu(scene, &Damage::FULL, glyph_source);
            }
        }
    }

    /// The softbuffer ladder: a NONE frame skips, a FULL frame
    /// re-rasterizes, a partial frame repaints only the damage regions
    /// onto the persistent framebuffer (§9.3). A failed or skipped frame
    /// stays owed (M210).
    #[cfg(feature = "backend-softbuffer")]
    fn present_softbuffer(
        &mut self,
        scene: &SceneSnapshot,
        damage: &Damage,
        width: u32,
        height: u32,
        glyph_source: &mut ThreadLocalGlyphSource,
    ) {
        let Some(Backend::Softbuffer(presenter)) = &mut self.backend else {
            return;
        };
        if damage.is_empty() {
            return;
        }
        let size_changed = self
            .framebuffer
            .as_ref()
            .is_none_or(|frame| frame.width() != width || frame.height() != height);
        if size_changed {
            self.framebuffer = None;
        }
        let surface_color = alacer_core::theme::Palette::CANON.surface;
        let mut renderer = alacer_render::SoftwareRenderer::new();
        // The frame to show, and whether the presenter accepted it. The
        // framebuffer borrow ends before the bookkeeping below.
        let shown = if let Some(frame) = self.framebuffer.as_mut() {
            let failed = if damage.is_full() {
                match renderer.render(scene, width, height, surface_color, glyph_source) {
                    Some(fresh) => {
                        *frame = fresh;
                        None
                    }
                    None => Some(FrameRefusalSpecies::RenderFailed),
                }
            } else if renderer
                .render_partial(scene, frame, damage, surface_color, glyph_source)
                .is_none()
            {
                Some(FrameRefusalSpecies::PartialRepaintFailed)
            } else {
                None
            };
            if let Some(species) = failed {
                // The frame tier's fact (ADR-0077): the stale
                // framebuffer stands, the refused draw named.
                tracing::error!(?species, "software repaint failed");
                note_frame_refusal(FrameRefusalRecord {
                    species,
                    node: None,
                });
                false
            } else {
                present_or_note(presenter, frame)
            }
        } else if let Some(pixmap) =
            renderer.render(scene, width, height, surface_color, glyph_source)
        {
            let ok = present_or_note(presenter, &pixmap);
            self.framebuffer = Some(pixmap);
            ok
        } else {
            tracing::error!("framebuffer allocation failed");
            // The frame tier's fact (ADR-0077): no backing store,
            // no frame — the ladder's own stage names the loss.
            note_frame_refusal(FrameRefusalRecord {
                species: FrameRefusalSpecies::FramebufferLost,
                node: None,
            });
            false
        };
        if shown {
            self.pending.presented();
            self.recovery.on_presented();
        } else {
            self.pending.defer();
            self.window.request_redraw();
        }
    }
}

/// Presents one software frame, naming a refusal instead of swallowing it.
/// Returns whether the frame reached the surface.
#[cfg(feature = "backend-softbuffer")]
fn present_or_note(presenter: &mut SoftbufferPresenter, pixmap: &tiny_skia::Pixmap) -> bool {
    match presenter.present(pixmap) {
        Ok(()) => true,
        Err(error) => {
            tracing::error!("present failed: {error}");
            note_frame_refusal(FrameRefusalRecord {
                species: FrameRefusalSpecies::PresentFailed,
                node: None,
            });
            false
        }
    }
}

impl PlatformWindow for WinitWindow {
    fn request_redraw(&self) {
        self.window.request_redraw();
    }

    fn inner_size(&self) -> (u32, u32) {
        let size = self.window.inner_size();
        (size.width, size.height)
    }

    fn scale_factor(&self) -> f64 {
        self.window.scale_factor()
    }

    fn theme(&self) -> Option<bool> {
        self.window.theme().map(|theme| theme == Theme::Dark)
    }

    fn set_visible(&self, visible: bool) {
        self.window.set_visible(visible);
    }

    fn set_ime_allowed(&self, allowed: bool) {
        self.window.set_ime_allowed(allowed);
    }

    fn set_ime_cursor_area(&self, caret: Rect) {
        // The pipeline's caret is logical (M205's contract); the window's
        // candidate area is physical, so the one conversion point converts
        // here, exactly as it does for the pointer and the damage.
        let (position, size) = ime_cursor_area(caret, self.scale);
        self.window.set_ime_cursor_area(
            winit::dpi::Position::Physical(position),
            winit::dpi::Size::Physical(size),
        );
    }

    fn set_cursor(&self, style: alacer_core::cursor::CursorStyle) {
        self.window.set_cursor(cursor_icon_of(style));
    }

    fn resize(&mut self, width: u32, height: u32) {
        #[cfg(feature = "backend-wgpu")]
        if let Some(Backend::Wgpu(backend)) = &mut self.backend {
            backend.renderer.resize(width, height, &backend.surface);
        }
        #[cfg(feature = "backend-softbuffer")]
        if let Some(Backend::Softbuffer(presenter)) = &mut self.backend
            && let Err(error) = presenter.resize(width, height)
        {
            tracing::error!("softbuffer resize failed: {error}");
        }
        #[cfg(not(any(feature = "backend-wgpu", feature = "backend-softbuffer")))]
        let _ = (width, height);
    }

    fn present(
        &mut self,
        report: &FrameReport,
        width: u32,
        height: u32,
        glyph_source: &mut ThreadLocalGlyphSource,
    ) {
        // The frame boundary (M215, ADR-0266): a scale the OS reported
        // between passes is applied here, once, before any geometry
        // converts. One frame therefore lays out and paints at one factor.
        self.apply_pending_scale();
        // The one logical-to-physical conversion on the paint side (M205,
        // ADR-0225): the scene and its damage leave the pipeline logical
        // and reach the renderer in the window's physical pixels. At 1.0
        // both borrows are the exact baseline values, byte for byte.
        let scene = if self.scale.is_one() {
            std::borrow::Cow::Borrowed(report.scene.as_ref())
        } else {
            std::borrow::Cow::Owned(alacer_core::scene::scale_scene(&report.scene, self.scale))
        };
        let damage = if self.scale.is_one() {
            std::borrow::Cow::Borrowed(&report.damage)
        } else {
            let logical = self.scale.size_to_logical(Size::new(
                alacer_core::num::u32_to_f32(width),
                alacer_core::num::u32_to_f32(height),
            ));
            std::borrow::Cow::Owned(report.damage.scaled(self.scale, logical))
        };
        // A frame an earlier attempt could not show is owed: repaint in
        // full now, because the pipeline has already forgotten its damage
        // (M210, ADR-0257).
        let damage = if self.pending.is_owed() {
            std::borrow::Cow::Owned(Damage::FULL)
        } else {
            damage
        };
        #[cfg(feature = "backend-wgpu")]
        self.present_wgpu(scene.as_ref(), damage.as_ref(), glyph_source);
        #[cfg(feature = "backend-softbuffer")]
        self.present_softbuffer(scene.as_ref(), damage.as_ref(), width, height, glyph_source);
        #[cfg(not(feature = "backend-softbuffer"))]
        let _ = (width, height);
        #[cfg(not(feature = "backend-wgpu"))]
        let _ = (scene, damage, glyph_source);
    }

    fn window_handle(&self) -> Result<RawWindowHandle, HandleError> {
        self.window.window_handle().map(|handle| handle.as_raw())
    }

    fn display_handle(&self) -> Result<RawDisplayHandle, HandleError> {
        self.window.display_handle().map(|handle| handle.as_raw())
    }

    fn dialog_owner(&self) -> Option<crate::dialogs::DialogOwner> {
        // The Arc is cloneable and implements both handle traits, so the
        // owner outlives this borrow (M232).
        Some(crate::dialogs::DialogOwner::new(self.window.clone()))
    }

    fn monitors(&self) -> MonitorList {
        self.monitors.clone()
    }

    fn current_monitor(&self) -> Option<MonitorId> {
        self.current_monitor
    }

    fn refresh_monitors(&mut self) -> MonitorList {
        self.refresh_monitor_list()
    }

    fn set_minimized(&self, minimized: bool) {
        self.window.set_minimized(minimized);
    }

    fn set_maximized(&self, maximized: bool) {
        self.window.set_maximized(maximized);
    }

    fn set_fullscreen(&self, fullscreen: bool) {
        self.window
            .set_fullscreen(fullscreen.then(|| winit::window::Fullscreen::Borderless(None)));
    }

    fn outer_position(&self) -> Option<(i32, i32)> {
        self.window
            .outer_position()
            .ok()
            .map(|position| (position.x, position.y))
    }
}

/// The seam's mouse-button vocabulary from winit's: the three buttons the
/// pointer contract names; the extra buttons answer `None` (no widget
/// contract).
fn mouse_button(button: winit::event::MouseButton) -> Option<MouseButton> {
    match button {
        winit::event::MouseButton::Left => Some(MouseButton::Left),
        winit::event::MouseButton::Right => Some(MouseButton::Right),
        winit::event::MouseButton::Middle => Some(MouseButton::Middle),
        _ => None,
    }
}

/// The double-click window (GTK's default press-chain interval): two
/// presses within 400 ms of each other and within
/// `DOUBLE_CLICK_SLOP` form one chain. Since M103 (ADR-0107) the
/// bound rides the time seam's own unit — the nanos the
/// [`alacer_core::time::TimeSeam`] reads answer — one constant, never
/// a second clock-shaped fact.
const DOUBLE_CLICK_NANOS: u64 = 400_000_000;

/// The press-chain slop: a second press farther than this many pixels
/// from the previous one starts a fresh chain (GTK's double-click
/// distance).
const DOUBLE_CLICK_SLOP: f32 = 4.0;

/// Tracks the platform's click chain: presses within
/// `DOUBLE_CLICK_NANOS` of the previous one and within
/// `DOUBLE_CLICK_SLOP` of it count up (1, 2, 3 — the single click, the
/// double-click, the triple), a press outside either bound starts a fresh
/// chain at 1. The count rides every [`PointerEvent::Down`] so widgets see
/// which gesture the user's hand made (§10.3, ADR-0019) — the platform
/// owns the clock, the widget never does. Since M103 (ADR-0107) the
/// clock it owns rides the time seam
/// ([`alacer_core::time::TimeSeam`]) — the M13 block's pre-registered
/// gap ("the time bound rides `Instant` and is not sleep-tested")
/// cashed: the window is priced by whatever clock the counter holds,
/// the canon [`alacer_core::time::MonotonicClock`] in the default
/// build, a deterministic [`alacer_core::time::ManualClock`] in the
/// tests that now assert the window exactly.
pub struct ClickCounter {
    /// The clock the chain's window is priced by (the time seam,
    /// ADR-0107): reads answer monotonic nanoseconds, deltas compared
    /// against `DOUBLE_CLICK_NANOS`.
    clock: Box<dyn alacer_core::time::TimeSeam>,
    /// The previous press: when it landed (the seam's own nanos) and
    /// where.
    last: Option<(u64, Point)>,
    /// The chain's running count.
    count: u8,
}

impl Default for ClickCounter {
    fn default() -> Self {
        Self {
            clock: Box::new(alacer_core::time::MonotonicClock::new()),
            last: None,
            count: 0,
        }
    }
}

impl ClickCounter {
    /// A chain priced by an injected clock — the seam's own door (the
    /// tests' deterministic shape; the default build rides the canon).
    #[must_use]
    pub fn with_clock(clock: Box<dyn alacer_core::time::TimeSeam>) -> Self {
        Self {
            clock,
            last: None,
            count: 0,
        }
    }

    /// Records a press at `at` and returns its click count.
    pub fn on_down(&mut self, at: Point) -> u8 {
        let now = self.clock.now_nanos();
        let chained = self.last.take().is_some_and(|(then, before)| {
            now.saturating_sub(then) <= DOUBLE_CLICK_NANOS
                && (at - before).length() <= DOUBLE_CLICK_SLOP
        });
        self.count = if chained {
            self.count.saturating_add(1)
        } else {
            1
        };
        self.last = Some((now, at));
        self.count
    }
}

/// Maps a winit wheel delta to the pipeline's logical pixel vector — both
/// axes, no dropped component (the pre-M8 mapping dropped `x`, ADR-0014).
///
/// Line deltas are already logical (40 logical px per line); a pixel delta is
/// physical and divides by the window's scale (M205, ADR-0225). At 1.0 the
/// mapping is the old one exactly.
fn wheel_delta(delta: MouseScrollDelta, scale: ScaleFactor) -> alacer_core::geom::Vector {
    match delta {
        MouseScrollDelta::LineDelta(x, y) => alacer_core::geom::Vector::new(x * 40.0, y * 40.0),
        MouseScrollDelta::PixelDelta(position) => {
            scale.vector_to_logical(alacer_core::geom::Vector::new(
                alacer_core::num::f64_to_f32(position.x),
                alacer_core::num::f64_to_f32(position.y),
            ))
        }
    }
}

/// The IME candidate anchor in physical pixels (M247, ADR-0232): the
/// logical caret rect converted at the platform boundary (M205's one
/// conversion point), shaped for winit's `set_ime_cursor_area`.
fn ime_cursor_area(
    caret: Rect,
    scale: ScaleFactor,
) -> (
    winit::dpi::PhysicalPosition<i32>,
    winit::dpi::PhysicalSize<u32>,
) {
    let physical = scale.rect_to_physical(caret);
    (
        winit::dpi::PhysicalPosition::new(
            alacer_core::num::f32_to_i32(physical.origin.x),
            alacer_core::num::f32_to_i32(physical.origin.y),
        ),
        winit::dpi::PhysicalSize::new(
            alacer_core::num::f32_to_u32(physical.size.width),
            alacer_core::num::f32_to_u32(physical.size.height),
        ),
    )
}

fn f64_to_i32(v: f64) -> i32 {
    #[expect(
        clippy::cast_possible_truncation,
        reason = "winit hands out f64 device pixels; the saturating clamp bounds the result"
    )]
    {
        v.round().clamp(-2_147_483_647.0, 2_147_483_647.0) as i32
    }
}

/// The wgpu instance descriptor (the GPU path's own; M34, ADR-0040 —
/// the descriptor compiles with the feature that uses it).
#[cfg(feature = "backend-wgpu")]
fn instance_descriptor() -> wgpu::InstanceDescriptor {
    wgpu::InstanceDescriptor {
        backends: wgpu::Backends::all(),
        flags: wgpu::InstanceFlags::default(),
        memory_budget_thresholds: wgpu::MemoryBudgetThresholds::default(),
        backend_options: wgpu::BackendOptions::default(),
        display: None,
    }
}

#[cfg(test)]
mod tests {
    use super::WinitSettings;
    use super::cursor_icon_of;
    use super::ime_cursor_area;
    use super::wheel_delta;
    use alacer_a11y::AccessKitSink;
    use alacer_core::Flux;
    use alacer_core::cursor::CursorStyle;
    use alacer_core::geom::{Point, Rect, ScaleFactor, Size, Vector};
    use alacer_core::passes::{A11yDelta, A11ySink, PassPipeline};
    use alacer_core::settings::SettingSeam as _;
    use winit::event::MouseScrollDelta;
    use winit::window::{CursorIcon, Theme};

    // ------------------------------------------------------------------
    // M152 (ADR-0156): the cursor seam's mapping — the vocabulary's
    // every style names its own native icon, the exhaustive match the
    // delta applies through.
    #[test]
    fn the_cursor_styles_map_one_to_one_onto_the_window_icons() {
        let styles = [
            (CursorStyle::Default, CursorIcon::Default),
            (CursorStyle::Pointer, CursorIcon::Pointer),
            (CursorStyle::Text, CursorIcon::Text),
            (CursorStyle::Crosshair, CursorIcon::Crosshair),
            (CursorStyle::Grab, CursorIcon::Grab),
            (CursorStyle::Grabbing, CursorIcon::Grabbing),
            (CursorStyle::NotAllowed, CursorIcon::NotAllowed),
            (CursorStyle::Wait, CursorIcon::Wait),
            (CursorStyle::Progress, CursorIcon::Progress),
            (CursorStyle::Help, CursorIcon::Help),
            (CursorStyle::ContextMenu, CursorIcon::ContextMenu),
            (CursorStyle::Move, CursorIcon::Move),
            (CursorStyle::Copy, CursorIcon::Copy),
            (CursorStyle::Alias, CursorIcon::Alias),
            (CursorStyle::NoDrop, CursorIcon::NoDrop),
            (CursorStyle::Cell, CursorIcon::Cell),
            (CursorStyle::VerticalText, CursorIcon::VerticalText),
            (CursorStyle::AllScroll, CursorIcon::AllScroll),
            (CursorStyle::ZoomIn, CursorIcon::ZoomIn),
            (CursorStyle::ZoomOut, CursorIcon::ZoomOut),
            (CursorStyle::EwResize, CursorIcon::EwResize),
            (CursorStyle::NsResize, CursorIcon::NsResize),
            (CursorStyle::NeswResize, CursorIcon::NeswResize),
            (CursorStyle::NwseResize, CursorIcon::NwseResize),
            (CursorStyle::ColResize, CursorIcon::ColResize),
            (CursorStyle::RowResize, CursorIcon::RowResize),
        ];
        for (style, icon) in styles {
            assert_eq!(
                cursor_icon_of(style),
                icon,
                "{style:?} maps onto its own icon"
            );
        }
    }

    // ------------------------------------------------------------------
    // M74 (ADR-0080): the OS setting adapter — the window's `Theme`
    // mapped onto the seam's fact, the honest absence when the platform
    // reports none.
    #[test]
    fn the_os_setting_adapter_maps_the_window_theme() {
        let dark = WinitSettings::from_theme(Some(Theme::Dark)).expect("dark answers");
        assert!(dark.dark_mode(), "the dark fact rides the adapter");
        let light = WinitSettings::from_theme(Some(Theme::Light)).expect("light answers");
        assert!(!light.dark_mode(), "the light fact rides the adapter");
        assert!(
            WinitSettings::from_theme(None).is_none(),
            "no fact installs nothing — the canon light resolves"
        );
    }

    // ------------------------------------------------------------------
    // M247 (ADR-0232): the IME caret crosses the boundary as physical
    // pixels, the same conversion the pointer and damage ride.
    #[test]
    fn the_ime_caret_converts_to_physical_at_the_boundary() {
        let caret = Rect::new(Point::new(10.0, 20.0), Size::new(2.0, 14.0));
        let (position, size) = ime_cursor_area(caret, ScaleFactor::ONE);
        assert_eq!(position, winit::dpi::PhysicalPosition::new(10, 20));
        assert_eq!(size, winit::dpi::PhysicalSize::new(2, 14));
        let (position, size) = ime_cursor_area(caret, ScaleFactor::new(2.0));
        assert_eq!(
            position,
            winit::dpi::PhysicalPosition::new(20, 40),
            "the origin is logical times the factor"
        );
        assert_eq!(
            size,
            winit::dpi::PhysicalSize::new(4, 28),
            "the extent is logical times the factor"
        );
    }

    #[test]
    fn line_deltas_map_both_axes_with_the_line_height() {
        let delta = wheel_delta(MouseScrollDelta::LineDelta(2.0, -3.0), ScaleFactor::ONE);
        assert_eq!(
            delta,
            Vector::new(80.0, -120.0),
            "x rides along, y keeps the 40 px/line"
        );
    }

    #[test]
    fn pixel_deltas_map_both_axes_unscaled() {
        let delta = wheel_delta(
            MouseScrollDelta::PixelDelta(winit::dpi::PhysicalPosition::new(12.0, -9.0)),
            ScaleFactor::ONE,
        );
        assert_eq!(delta, Vector::new(12.0, -9.0));
        let hidpi = wheel_delta(
            MouseScrollDelta::PixelDelta(winit::dpi::PhysicalPosition::new(12.0, -9.0)),
            ScaleFactor::new(2.0),
        );
        assert_eq!(
            hidpi,
            Vector::new(6.0, -4.5),
            "physical pixel deltas become logical ones at the boundary"
        );
    }

    // ------------------------------------------------------------------
    // M13 (ADR-0019): the platform's click chain — consecutive presses
    // within the slop count up, a press outside it resets. The time bound
    // rides `Instant` and is not sleep-tested; the distance bound is.
    // ------------------------------------------------------------------

    #[test]
    fn a_press_chain_counts_up_within_the_slop() {
        let mut clicks = super::ClickCounter::default();
        assert_eq!(clicks.on_down(Point::new(10.0, 10.0)), 1, "a fresh click");
        assert_eq!(
            clicks.on_down(Point::new(12.0, 10.0)),
            2,
            "2 px away: the double-click"
        );
        assert_eq!(
            clicks.on_down(Point::new(13.0, 11.0)),
            3,
            "the chain keeps counting (the triple)"
        );
    }

    #[test]
    fn a_far_press_starts_a_fresh_chain() {
        let mut clicks = super::ClickCounter::default();
        assert_eq!(clicks.on_down(Point::new(10.0, 10.0)), 1);
        assert_eq!(
            clicks.on_down(Point::new(100.0, 10.0)),
            1,
            "outside the slop: a fresh click, not a chain step"
        );
        assert_eq!(clicks.on_down(Point::new(100.0, 10.0)), 2);
    }

    // ------------------------------------------------------------------
    // M103 (ADR-0107): the chain's clock rides the time seam — the M13
    // block's pre-registered gap ("the time bound rides `Instant` and is
    // not sleep-tested") cashed. A manual clock prices the window
    // deterministically: no sleeps, no hoping the scheduler agrees.
    // ------------------------------------------------------------------

    #[test]
    fn a_press_within_the_window_chains() {
        let clock = alacer_core::time::ManualClock::new();
        let mut clicks = super::ClickCounter::with_clock(Box::new(clock.clone()));
        assert_eq!(clicks.on_down(Point::new(10.0, 10.0)), 1, "a fresh click");
        clock.advance(std::time::Duration::from_millis(200));
        assert_eq!(
            clicks.on_down(Point::new(11.0, 10.0)),
            2,
            "200 ms inside the 400 ms window: the double-click"
        );
    }

    #[test]
    fn a_press_outside_the_window_starts_a_fresh_chain() {
        let clock = alacer_core::time::ManualClock::new();
        let mut clicks = super::ClickCounter::with_clock(Box::new(clock.clone()));
        assert_eq!(clicks.on_down(Point::new(10.0, 10.0)), 1);
        clock.advance(std::time::Duration::from_millis(500));
        assert_eq!(
            clicks.on_down(Point::new(10.0, 10.0)),
            1,
            "500 ms after the first press: past the window, a fresh click even at the same spot"
        );
    }

    #[test]
    fn the_window_bound_is_inclusive() {
        let clock = alacer_core::time::ManualClock::new();
        let mut clicks = super::ClickCounter::with_clock(Box::new(clock.clone()));
        assert_eq!(clicks.on_down(Point::new(10.0, 10.0)), 1);
        clock.advance(std::time::Duration::from_millis(400));
        assert_eq!(
            clicks.on_down(Point::new(10.0, 10.0)),
            2,
            "exactly the window's own width: the chain holds (the ≤ bound)"
        );
    }

    #[test]
    fn the_triple_rides_the_seam_clock() {
        let clock = alacer_core::time::ManualClock::new();
        let mut clicks = super::ClickCounter::with_clock(Box::new(clock.clone()));
        assert_eq!(clicks.on_down(Point::new(10.0, 10.0)), 1);
        clock.advance(std::time::Duration::from_millis(150));
        assert_eq!(clicks.on_down(Point::new(10.5, 10.0)), 2);
        clock.advance(std::time::Duration::from_millis(150));
        assert_eq!(
            clicks.on_down(Point::new(11.0, 10.0)),
            3,
            "two chained presses inside the window: the triple"
        );
        clock.advance(std::time::Duration::from_millis(450));
        assert_eq!(
            clicks.on_down(Point::new(11.0, 10.0)),
            1,
            "the stale chain resets once the window passes"
        );
    }

    // ------------------------------------------------------------------
    // M16 (ADR-0022): the error boundary carries its chain. source()
    // walks the winit/wgpu errors the variants hold instead of dropping
    // them, and the messages that know an escape hatch name it.
    // ------------------------------------------------------------------

    #[cfg(feature = "backend-wgpu")]
    use super::BackendError;
    use super::PlatformError;

    #[test]
    fn platform_error_sources_the_underlying_failure() {
        let error = PlatformError::Loop(winit::error::EventLoopError::ExitFailure(3));
        let source =
            std::error::Error::source(&error).expect("the loop's own error rides the chain");
        assert!(
            source
                .downcast_ref::<winit::error::EventLoopError>()
                .is_some(),
            "the chain keeps the loop error's type"
        );
    }

    #[cfg(feature = "backend-wgpu")]
    #[test]
    fn an_error_without_an_inner_error_sources_none() {
        // NoAdapter is a fact about the host, not a wrapped failure: the
        // PlatformError→BackendError hop is real, and the chain ends there.
        let error = PlatformError::Backend(BackendError::NoAdapter);
        let backend = std::error::Error::source(&error).expect("the backend error rides the chain");
        assert!(
            std::error::Error::source(backend).is_none(),
            "NoAdapter is a leaf: the chain ends at the platform's own fact"
        );
    }

    #[cfg(feature = "backend-softbuffer")]
    #[test]
    fn the_softbuffer_path_sources_the_present_path_error() {
        // M18 (ADR-0024): the last String leaf grew its chain — the
        // structured `SoftBufferError` rides `source()`, and a consumer
        // walks from the platform error to the present path's cause.
        let error = PlatformError::Softbuffer(::softbuffer::SoftBufferError::Unimplemented);
        let source =
            std::error::Error::source(&error).expect("the present-path error rides the chain");
        assert!(
            source
                .downcast_ref::<::softbuffer::SoftBufferError>()
                .is_some(),
            "the chain keeps the softbuffer error's type"
        );
        assert!(
            error.to_string().contains("softbuffer present path"),
            "the stage is still named for a human: {error}"
        );
    }

    #[cfg(feature = "backend-wgpu")]
    #[test]
    fn a_failed_surface_creation_carries_the_wgpu_cause() {
        // M18 (ADR-0024): the surface-creation String flattened the
        // `CreateSurfaceError`; the structured error rides the variant now.
        // wgpu's type is opaque (its inner kind is private), so the contract
        // is pinned at the type level — the payload a consumer downcasts
        // through `source()` implements `Error + 'static`.
        fn require_chainable<E: std::error::Error + 'static>() {}
        require_chainable::<wgpu::CreateSurfaceError>();
        let error: BackendError = BackendError::NoAdapter;
        assert!(
            error.to_string().contains("ALACER_SOFTWARE=1"),
            "the leaf keeps its escape-hatch help text: {error}"
        );
    }

    #[cfg(feature = "backend-wgpu")]
    #[test]
    fn the_no_adapter_message_names_the_software_escape_hatch() {
        let error = PlatformError::Backend(BackendError::NoAdapter);
        let message = error.to_string();
        assert!(
            message.contains("ALACER_SOFTWARE"),
            "the dead-end message names the softbuffer path: {message}"
        );
    }

    // ------------------------------------------------------------------
    // M9 (ADR-0015): the windowed path reads the pipeline's own sink —
    // the platform builds no `TreeUpdate` of its own, ever. These tests
    // exercise the exact drain helper the loop calls at frame boundaries.
    // ------------------------------------------------------------------

    /// The windowed composition, headless: real layout, journal, and the
    /// `AccessKitSink` the facade's `pipeline_default` installs.
    fn headless_pipeline() -> PassPipeline {
        alacer_core::text_seam::install(std::rc::Rc::new(alacer_text::ThreadLocalTextSeam));
        PassPipeline::new(
            Flux::new(),
            Box::new(alacer_layout::LayoutHost::new(std::sync::Arc::new(
                alacer_text::ThreadLocalMeasurer,
            ))),
            Box::new(alacer_render::SceneJournalImpl::new()),
            Box::new(AccessKitSink::new()),
        )
    }

    #[test]
    fn the_pipeline_sink_downcasts_to_the_accesskit_sink() {
        let mut pipeline = headless_pipeline();
        assert!(
            super::a11y_sink_of(&mut pipeline).is_some(),
            "the facade composition exposes the AccessKit sink through the erased trait"
        );
    }

    #[test]
    fn a_foreign_sink_downcasts_to_none() {
        let mut pipeline = PassPipeline::new(
            Flux::new(),
            Box::new(alacer_layout::LayoutHost::new(std::sync::Arc::new(
                alacer_text::ThreadLocalMeasurer,
            ))),
            Box::new(alacer_render::SceneJournalImpl::new()),
            Box::new(NullA11y),
        );
        alacer_core::text_seam::install(std::rc::Rc::new(alacer_text::ThreadLocalTextSeam));
        assert!(
            super::a11y_sink_of(&mut pipeline).is_none(),
            "an embedder's custom sink is untouched — no forced AccessKit"
        );
        assert_eq!(
            super::drain_a11y_updates(&mut pipeline),
            Vec::new(),
            "an embedder's custom sink has nothing to drain"
        );
    }

    #[test]
    fn pending_a11y_updates_drain_exactly_once() {
        alacer_core::text_seam::install(std::rc::Rc::new(alacer_text::ThreadLocalTextSeam));
        let mut pipeline = headless_pipeline();
        let sink = super::a11y_sink_of(&mut pipeline).expect("AccessKit sink");
        let snapshot = std::sync::Arc::new(alacer_core::passes::TreeSnapshot {
            root: Some(1),
            nodes: vec![alacer_core::passes::TreeNode {
                id: 1,
                role: alacer_core::Role::Container,
                label: "app".into(),
                bounds: None,
                children: Vec::new(),
                value: None,
                toggled: None,
                table_slot: None,
                selection: None,
                live: None,
                enabled: true,
                description: None,
                placeholder: None,
                value_range: None,
                scroll_orientation: None,
                scroll_position: None,
                numeric_value: None,
                secure_entry: false,
                secure_revealed: false,
                read_only: false,
                required: false,
                invalid: None,
                selected: None,
                multiselectable: false,
                busy: false,
                expanded: None,
                auto_complete: None,
                sort_direction: None,
                level: None,
                current: None,
                has_popup: None,
                role_description: None,
                position_in_set: None,
                size_of_set: None,
                keyboard_shortcut: None,
                multiline: false,
                language: None,
                search_field: false,
                actions: alacer_core::widget::A11yActions::empty(),
            }],
        });
        sink.apply(
            std::sync::Arc::clone(&snapshot),
            &A11yDelta {
                initializes: true,
                ..A11yDelta::empty()
            },
        );

        let updates = super::drain_a11y_updates(&mut pipeline);
        assert_eq!(updates.len(), 1, "the init update drains once");
        assert!(updates[0].tree.is_some());
        assert_eq!(
            super::drain_a11y_updates(&mut pipeline),
            Vec::new(),
            "the second drain sees a quiet frame — no rebuild, no noise"
        );
    }

    /// An embedder sink: the downcast must refuse it, not panic.
    struct NullA11y;

    impl A11ySink for NullA11y {
        fn apply(
            &mut self,
            _snapshot: std::sync::Arc<alacer_core::passes::TreeSnapshot>,
            _delta: &A11yDelta,
        ) {
        }
    }

    // ------------------------------------------------------------------
    // M34 (ADR-0040): the backend features are true. The refusal the
    // build itself makes is typed at the platform boundary — a fact
    // about the build, never a panic, never a munged fallback — and it
    // names the preference it cannot honor, the leaf rule the chain's
    // doc comment carries (nothing wrapped rides it).
    // ------------------------------------------------------------------

    #[test]
    fn the_build_refusal_names_its_preference_and_is_its_own_leaf() {
        let error = PlatformError::BackendUnavailable { requested: "wgpu" };
        assert_eq!(
            error.to_string(),
            "no present backend compiled: `wgpu` is gated off — enable backend-wgpu or backend-softbuffer",
            "the refusal names the gate that answers it"
        );
        assert!(
            std::error::Error::source(&error).is_none(),
            "a build fact is its own leaf — nothing wrapped rides the chain"
        );
    }

    #[test]
    fn preferences_name_themselves_for_the_refusal() {
        assert_eq!(super::BackendPreference::Wgpu.name(), "wgpu");
        assert_eq!(super::BackendPreference::Softbuffer.name(), "softbuffer");
    }

    // ------------------------------------------------------------------
    // The env's own override: `ALACER_SOFTWARE=1` is the platform's —
    // the parser is pure (the env is passed, never read), so the tests
    // drive every shape without mutating process state.
    // ------------------------------------------------------------------

    #[test]
    fn the_software_env_names_the_present_path() {
        use std::ffi::OsStr;
        // No env: the preference stands.
        assert_eq!(
            super::BackendPreference::Wgpu.software_env(None),
            super::BackendPreference::Wgpu,
            "an unset env overrides nothing"
        );
        // The env's answer: a wgpu preference becomes the software path.
        assert_eq!(
            super::BackendPreference::Wgpu.software_env(Some(OsStr::new("1"))),
            super::BackendPreference::Softbuffer,
            "ALACER_SOFTWARE=1 names the software path"
        );
        // Idempotent: a softbuffer preference is already the env's answer.
        assert_eq!(
            super::BackendPreference::Softbuffer.software_env(Some(OsStr::new("1"))),
            super::BackendPreference::Softbuffer,
            "the env never un-names the software path"
        );
    }

    #[test]
    fn a_junk_software_env_is_refused_and_the_preference_stands() {
        use std::ffi::OsStr;
        for junk in ["0", "yes", "true", "software", ""] {
            assert_eq!(
                super::BackendPreference::Wgpu.software_env(Some(OsStr::new(junk))),
                super::BackendPreference::Wgpu,
                "the value {junk:?} is nobody's answer — the preference stands, the warn names it"
            );
        }
    }

    // ------------------------------------------------------------------
    // M57 (ADR-0063): the boundary's defensive drops stream their facts.
    // The mapping's refusals are the route's own vocabulary — the action
    // named by its stable tag, the species naming why the boundary
    // refused, the aim riding verbatim — never a munged widget-door
    // fact (no door ever answered). The tests ride the real pipeline
    // (A4): the observer installs, the mapping refuses, the tick's
    // start drain streams the fact — the production path a window runs.
    // ------------------------------------------------------------------

    /// One AT ask at the boundary, aimed at node `0xAB_CD`.
    fn an_ask(
        action: accesskit::Action,
        data: Option<accesskit::ActionData>,
    ) -> accesskit::ActionRequest {
        accesskit::ActionRequest {
            action,
            target_tree: accesskit::TreeId::ROOT,
            target_node: accesskit::NodeId(0xAB_CD),
            data,
        }
    }

    /// The observer the tests share: the route-drop facts the tick's
    /// start drain streams, collected the way the exit suites collect
    /// them (the m-suite's bounded-ring shape).
    #[derive(Default)]
    struct DropRing {
        drops: std::collections::VecDeque<alacer_core::RouteDropRecord>,
    }

    impl DropRing {
        fn drops(&self) -> Vec<alacer_core::RouteDropRecord> {
            self.drops.iter().copied().collect()
        }
    }

    impl alacer_core::inspect::InspectObserver for DropRing {
        fn observe(&mut self, event: alacer_core::inspect::InspectEvent) {
            if let alacer_core::inspect::InspectEvent::RouteDrop(record) = event {
                self.drops.push_back(record);
            }
        }
    }

    /// The shared-ring wrapper the pipeline owns (`Rc<RefCell>`, the
    /// m-suite's shape).
    #[derive(Clone)]
    struct Ring(std::rc::Rc<std::cell::RefCell<DropRing>>);

    impl alacer_core::inspect::InspectObserver for Ring {
        fn observe(&mut self, event: alacer_core::inspect::InspectEvent) {
            self.0.borrow_mut().observe(event);
        }
    }

    /// A real pipeline with the observer installed — the drop facts
    /// stream through the tick's start drain, one frame after the ask.
    fn a_pipeline(ring: &Ring) -> PassPipeline {
        alacer_core::text_seam::install(std::rc::Rc::new(alacer_text::ThreadLocalTextSeam));
        let mut pipeline = PassPipeline::new(
            alacer_core::Flux::new(),
            Box::new(alacer_layout::LayoutHost::new(std::sync::Arc::new(
                alacer_text::ThreadLocalMeasurer,
            ))),
            Box::new(alacer_render::SceneJournalImpl::new()),
            Box::new(alacer_a11y::AccessKitSink::new()),
        );
        pipeline.set_observer(Box::new(ring.clone()));
        pipeline
    }

    #[test]
    fn a_payloadless_value_write_drops_at_the_boundary() {
        let ring = Ring(std::rc::Rc::new(std::cell::RefCell::new(
            DropRing::default(),
        )));
        let mut pipeline = a_pipeline(&ring);
        let ask = an_ask(accesskit::Action::SetValue, None);
        assert!(
            super::map_action_request(&ask).is_none(),
            "no payload, no munge — the boundary refuses"
        );
        pipeline
            .tick(alacer_core::Size::new(400.0, 200.0))
            .expect("the drop drains at the tick's start");
        let drops = ring.0.borrow().drops();
        assert_eq!(drops.len(), 1, "the drop is a fact the log carries");
        assert_eq!(drops[0].action, "set_value", "the ask's own tag");
        assert_eq!(
            drops[0].species,
            alacer_core::RouteDropSpecies::NoPayload,
            "the payload the ask never carried is the species"
        );
        assert_eq!(
            drops[0].rider,
            alacer_core::RouteDropRider::Boundary,
            "the mapping arms name the boundary (M65, ADR-0071)"
        );
        assert_eq!(
            drops[0].target,
            Some(0xAB_CD),
            "the aim the boundary refused, verbatim"
        );
    }

    #[test]
    fn a_delivered_value_write_names_no_drop() {
        let ring = Ring(std::rc::Rc::new(std::cell::RefCell::new(
            DropRing::default(),
        )));
        let mut pipeline = a_pipeline(&ring);
        let ask = an_ask(
            accesskit::Action::SetValue,
            Some(accesskit::ActionData::Value("carried".into())),
        );
        assert!(
            super::map_action_request(&ask).is_some(),
            "the payload rides, the mapping lands"
        );
        pipeline
            .tick(alacer_core::Size::new(400.0, 200.0))
            .expect("the drain runs");
        assert!(
            ring.0.borrow().drops().is_empty(),
            "a delivered ask is not a drop — the honest absence"
        );
    }

    #[test]
    fn a_selection_aimed_at_another_node_drops_at_the_boundary() {
        let ring = Ring(std::rc::Rc::new(std::cell::RefCell::new(
            DropRing::default(),
        )));
        let mut pipeline = a_pipeline(&ring);
        let off_target = accesskit::TextSelection {
            anchor: accesskit::TextPosition {
                node: accesskit::NodeId(0x99),
                character_index: 0,
            },
            focus: accesskit::TextPosition {
                node: accesskit::NodeId(0x99),
                character_index: 4,
            },
        };
        let ask = an_ask(
            accesskit::Action::SetTextSelection,
            Some(accesskit::ActionData::SetTextSelection(off_target)),
        );
        assert!(
            super::map_action_request(&ask).is_none(),
            "the single-node contract refuses the off-target aim"
        );
        pipeline
            .tick(alacer_core::Size::new(400.0, 200.0))
            .expect("the drop drains");
        let drops = ring.0.borrow().drops();
        assert_eq!(drops.len(), 1, "the drop streams");
        assert_eq!(drops[0].action, "set_text_selection");
        assert_eq!(
            drops[0].species,
            alacer_core::RouteDropSpecies::OffTargetSelection,
            "the aim the contract cannot honor is the species"
        );
    }

    #[test]
    fn an_action_without_a_widget_contract_drops_at_the_boundary() {
        let ring = Ring(std::rc::Rc::new(std::cell::RefCell::new(
            DropRing::default(),
        )));
        let mut pipeline = a_pipeline(&ring);
        // `ShowContextMenu` has no consumer in the core vocabulary: a
        // munge onto a press would be the correctness bug ADR-0016
        // refuses, so the boundary drops — and the drop names its fact.
        let ask = an_ask(accesskit::Action::ShowContextMenu, None);
        assert!(super::map_action_request(&ask).is_none());
        pipeline
            .tick(alacer_core::Size::new(400.0, 200.0))
            .expect("the drop drains");
        let drops = ring.0.borrow().drops();
        assert_eq!(drops.len(), 1);
        assert_eq!(drops[0].action, "show_context_menu");
        assert_eq!(
            drops[0].species,
            alacer_core::RouteDropSpecies::UnknownAction
        );
    }

    #[test]
    fn every_word_the_sink_says_the_boundary_carries_back() {
        // M156, ADR-0161: the sink's action word is the exact inverse of
        // the request mapping. Forwards: each kind the tree can say is one
        // ask, and the boundary maps that ask back onto the same kind — no
        // word ever lands in the `UnknownAction` drop. Backwards: every
        // ask the boundary can carry is a word the tree says, so the AT is
        // never left without the advertisement for a door that answers.
        // The payload is the AT's to give; the word names the kind, so the
        // round trip compares `advertises()`.
        const EVERY_ASK: [accesskit::Action; 22] = [
            accesskit::Action::Click,
            accesskit::Action::Focus,
            accesskit::Action::Blur,
            accesskit::Action::Collapse,
            accesskit::Action::Expand,
            accesskit::Action::CustomAction,
            accesskit::Action::Decrement,
            accesskit::Action::Increment,
            accesskit::Action::HideTooltip,
            accesskit::Action::ShowTooltip,
            accesskit::Action::ReplaceSelectedText,
            accesskit::Action::ScrollDown,
            accesskit::Action::ScrollLeft,
            accesskit::Action::ScrollRight,
            accesskit::Action::ScrollUp,
            accesskit::Action::ScrollIntoView,
            accesskit::Action::ScrollToPoint,
            accesskit::Action::SetScrollOffset,
            accesskit::Action::SetTextSelection,
            accesskit::Action::SetSequentialFocusNavigationStartingPoint,
            accesskit::Action::SetValue,
            accesskit::Action::ShowContextMenu,
        ];
        let data_for = |ask: accesskit::Action| -> Option<accesskit::ActionData> {
            match ask {
                accesskit::Action::SetValue | accesskit::Action::ReplaceSelectedText => {
                    Some(accesskit::ActionData::Value("x".into()))
                }
                accesskit::Action::SetTextSelection => Some(
                    accesskit::ActionData::SetTextSelection(accesskit::TextSelection {
                        anchor: accesskit::TextPosition {
                            node: accesskit::NodeId(0xAB_CD),
                            character_index: 0,
                        },
                        focus: accesskit::TextPosition {
                            node: accesskit::NodeId(0xAB_CD),
                            character_index: 0,
                        },
                    }),
                ),
                _ => None,
            }
        };
        let mut said: Vec<accesskit::Action> =
            alacer_a11y::advertised_actions(alacer_core::widget::A11yActions::all()).collect();
        said.sort_by_key(|ask| *ask as u8);
        let mut carried: Vec<accesskit::Action> = EVERY_ASK
            .into_iter()
            .filter(|ask| super::map_action_request(&an_ask(*ask, data_for(*ask))).is_some())
            .collect();
        carried.sort_by_key(|ask| *ask as u8);
        assert_eq!(
            carried, said,
            "the asks the boundary carries are exactly the asks the tree says"
        );
        for word in alacer_core::widget::A11yActions::all().iter() {
            let asks: Vec<accesskit::Action> = alacer_a11y::advertised_actions(word).collect();
            assert_eq!(asks.len(), 1, "one kind says one ask");
            let mapped = super::map_action_request(&an_ask(asks[0], data_for(asks[0])))
                .expect("a word the sink says is an ask the boundary maps");
            assert_eq!(
                alacer_core::widget::A11yAction::advertises(&mapped),
                word,
                "{} maps back onto the kind that said it",
                super::action_tag(asks[0])
            );
        }
    }

    #[test]
    fn a_funnel_without_an_observer_notes_the_drop_nowhere() {
        // The A7 idle contract at the boundary tier: no observer, no
        // trail — the disabled path costs one branch per drop, the
        // ask refusing exactly as before (the verdict byte-for-byte).
        let mut pipeline = PassPipeline::new(
            alacer_core::Flux::new(),
            Box::new(alacer_layout::LayoutHost::new(std::sync::Arc::new(
                alacer_text::ThreadLocalMeasurer,
            ))),
            Box::new(alacer_render::SceneJournalImpl::new()),
            Box::new(alacer_a11y::AccessKitSink::new()),
        );
        let ask = an_ask(accesskit::Action::SetValue, None);
        assert!(super::map_action_request(&ask).is_none());
        pipeline
            .tick(alacer_core::Size::new(400.0, 200.0))
            .expect("the drain runs, and answers nothing");
        // The assertion is the absence: no panic, no fact, the verdict
        // `false` the funnel always answered (the m10 contract).
    }
}
