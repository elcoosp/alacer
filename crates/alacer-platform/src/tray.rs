//! The tray seam (M221, ADR-0242): a status-item icon with a menu, its
//! show/hide state, and the events it routes back into the app.
//!
//! The adopted core is `tray-icon` behind the `tray` feature (an
//! `NSStatusItem` on macOS, a `Shell_NotifyIcon` icon on Windows, an
//! AppIndicator/StatusNotifier item on Linux), with its menu built from the
//! minimal model below. M220 adopts `muda` for the app's native menu bar;
//! the tray menu here is deliberately its own small model, so the tray does
//! not wait on the menu-bar milestone and does not need the full menu
//! vocabulary (submenus, accelerators, roles).
//!
//! # The model
//!
//! A [`TrayMenu`] is an ordered list of [`TrayEntry`]s, each item named by a
//! [`TrayItemId`] the app chose. A [`TrayConfig`] pairs the menu with an
//! icon and the tray's text facts. A [`TrayBackend`] shows it, hides it, and
//! polls the OS's events as [`TrayEvent`]s; [`TrayHost`] is the app-facing
//! handle.
//!
//! # Threading
//!
//! The tray must be created and polled on the thread that owns the event
//! loop (the main thread): `tray-icon` and its menu are main-thread objects
//! on every platform, and the event handlers it installs are global. This
//! seam therefore supports **one tray host per process**, and
//! [`TrayHost::show`] refuses a second one rather than silently stealing the
//! first one's events.

use std::fmt;

/// The app's name for one tray menu item.
///
/// Ids are the app's own: the tray model never invents them, and a menu with
/// two entries sharing one id is refused ([`TrayError::DuplicateItem`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct TrayItemId(u32);

impl TrayItemId {
    /// Names an item `id`.
    #[must_use]
    pub const fn new(id: u32) -> Self {
        Self(id)
    }

    /// The number the app chose.
    #[must_use]
    pub const fn get(self) -> u32 {
        self.0
    }
}

impl fmt::Display for TrayItemId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "tray item {}", self.0)
    }
}

/// One entry of a [`TrayMenu`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TrayEntry {
    /// A plain, pressable item.
    Item {
        /// The app's id for it.
        id: TrayItemId,
        /// The label the menu shows.
        label: String,
        /// Whether it can be pressed.
        enabled: bool,
    },
    /// A checkable item carrying its checked state.
    Check {
        /// The app's id for it.
        id: TrayItemId,
        /// The label the menu shows.
        label: String,
        /// Whether the check mark is on.
        checked: bool,
        /// Whether it can be toggled.
        enabled: bool,
    },
    /// A horizontal rule between groups.
    Separator,
}

impl TrayEntry {
    /// The entry's id, `None` for a separator.
    #[must_use]
    pub const fn id(&self) -> Option<TrayItemId> {
        match self {
            Self::Item { id, .. } | Self::Check { id, .. } => Some(*id),
            Self::Separator => None,
        }
    }

    /// The entry's label, `None` for a separator.
    #[must_use]
    pub fn label(&self) -> Option<&str> {
        match self {
            Self::Item { label, .. } | Self::Check { label, .. } => Some(label),
            Self::Separator => None,
        }
    }
}

/// The tray's menu: an ordered list of entries.
///
/// ```rust
/// use alacer_platform::tray::{TrayItemId, TrayMenu};
///
/// let menu = TrayMenu::new()
///     .item(TrayItemId::new(1), "Open")
///     .check(TrayItemId::new(2), "Enabled", true)
///     .separator()
///     .item(TrayItemId::new(3), "Quit");
/// assert_eq!(menu.len(), 4);
/// assert!(menu.find(TrayItemId::new(2)).is_some());
/// ```
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TrayMenu {
    entries: Vec<TrayEntry>,
}

impl TrayMenu {
    /// An empty menu.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            entries: Vec::new(),
        }
    }

    /// Appends a plain item.
    #[must_use]
    pub fn item(mut self, id: TrayItemId, label: impl Into<String>) -> Self {
        self.entries.push(TrayEntry::Item {
            id,
            label: label.into(),
            enabled: true,
        });
        self
    }

    /// Appends a checkable item in state `checked`.
    #[must_use]
    pub fn check(mut self, id: TrayItemId, label: impl Into<String>, checked: bool) -> Self {
        self.entries.push(TrayEntry::Check {
            id,
            label: label.into(),
            checked,
            enabled: true,
        });
        self
    }

    /// Appends a separator.
    #[must_use]
    pub fn separator(mut self) -> Self {
        self.entries.push(TrayEntry::Separator);
        self
    }

    /// The entries in menu order.
    #[must_use]
    pub fn entries(&self) -> &[TrayEntry] {
        &self.entries
    }

    /// How many entries the menu has (separators included).
    #[must_use]
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Whether the menu has no entries.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// The entry named `id`, when the menu has one.
    #[must_use]
    pub fn find(&self, id: TrayItemId) -> Option<&TrayEntry> {
        self.entries.iter().find(|entry| entry.id() == Some(id))
    }

    /// Every id in menu order (separators skipped).
    pub fn ids(&self) -> impl Iterator<Item = TrayItemId> + '_ {
        self.entries.iter().filter_map(TrayEntry::id)
    }

    /// The first id that appears twice, if any.
    #[must_use]
    pub fn duplicate_id(&self) -> Option<TrayItemId> {
        let mut seen = Vec::new();
        for id in self.ids() {
            if seen.contains(&id) {
                return Some(id);
            }
            seen.push(id);
        }
        None
    }

    /// Validates the model before a backend shows it: ids are unique and
    /// no item is unnamed.
    ///
    /// # Errors
    ///
    /// [`TrayError::DuplicateItem`] for a repeated id,
    /// [`TrayError::EmptyLabel`] for an item with a blank label.
    pub fn validate(&self) -> Result<(), TrayError> {
        if let Some(id) = self.duplicate_id() {
            return Err(TrayError::DuplicateItem(id));
        }
        for entry in &self.entries {
            if let Some(label) = entry.label()
                && label.trim().is_empty()
            {
                return Err(TrayError::EmptyLabel {
                    id: entry.id().unwrap_or(TrayItemId::new(0)),
                });
            }
        }
        Ok(())
    }
}

/// The tray's icon: RGBA pixels the OS draws in the status area.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrayIcon {
    rgba: Vec<u8>,
    width: u32,
    height: u32,
}

impl TrayIcon {
    /// A `width` × `height` icon from 8-bit RGBA pixels.
    ///
    /// # Errors
    ///
    /// [`TrayError::InvalidIcon`] when the byte count is not
    /// `width * height * 4`.
    pub fn from_rgba(rgba: Vec<u8>, width: u32, height: u32) -> Result<Self, TrayError> {
        let expected = width as usize * height as usize * 4;
        if rgba.len() != expected {
            return Err(TrayError::InvalidIcon {
                expected,
                actual: rgba.len(),
            });
        }
        Ok(Self {
            rgba,
            width,
            height,
        })
    }

    /// The RGBA pixels, row-major from the top-left.
    #[must_use]
    pub fn rgba(&self) -> &[u8] {
        &self.rgba
    }

    /// The icon's width in pixels.
    #[must_use]
    pub const fn width(&self) -> u32 {
        self.width
    }

    /// The icon's height in pixels.
    #[must_use]
    pub const fn height(&self) -> u32 {
        self.height
    }
}

/// What a tray shows: an icon, a menu, and the tray's text facts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrayConfig {
    icon: TrayIcon,
    menu: TrayMenu,
    tooltip: Option<String>,
    title: Option<String>,
    menu_on_left_click: bool,
}

impl TrayConfig {
    /// A tray with `icon` and `menu`, no tooltip or title, the menu opening
    /// on left click (the macOS status-item convention).
    #[must_use]
    pub const fn new(icon: TrayIcon, menu: TrayMenu) -> Self {
        Self {
            icon,
            menu,
            tooltip: None,
            title: None,
            menu_on_left_click: true,
        }
    }

    /// The hover tooltip.
    #[must_use]
    pub fn tooltip(mut self, tooltip: impl Into<String>) -> Self {
        self.tooltip = Some(tooltip.into());
        self
    }

    /// The text drawn beside the icon (macOS shows it in the status bar).
    #[must_use]
    pub fn title(mut self, title: impl Into<String>) -> Self {
        self.title = Some(title.into());
        self
    }

    /// Whether a left click opens the menu (right click always does).
    #[must_use]
    pub const fn menu_on_left_click(mut self, enable: bool) -> Self {
        self.menu_on_left_click = enable;
        self
    }

    /// The icon.
    #[must_use]
    pub const fn icon(&self) -> &TrayIcon {
        &self.icon
    }

    /// The menu.
    #[must_use]
    pub const fn menu(&self) -> &TrayMenu {
        &self.menu
    }

    /// The tooltip, when set.
    #[must_use]
    pub fn tooltip_text(&self) -> Option<&str> {
        self.tooltip.as_deref()
    }

    /// The title, when set.
    #[must_use]
    pub fn title_text(&self) -> Option<&str> {
        self.title.as_deref()
    }

    /// Whether a left click opens the menu.
    #[must_use]
    pub const fn opens_menu_on_left_click(&self) -> bool {
        self.menu_on_left_click
    }

    /// The tooltip as Windows shows it (M232): at most
    /// [`WINDOWS_TOOLTIP_UTF16_LIMIT`] UTF-16 code units, cut at a `char`
    /// boundary.
    ///
    /// `tray-icon`'s Windows path copies the encoded tip into
    /// `NOTIFYICONDATAW::szTip` (128 units) and truncates there, which can
    /// split a surrogate pair; this helper cuts earlier, never inside a
    /// character, so a non-BMP tooltip stays valid text. Other platforms
    /// show the tooltip whole, so only the Windows path applies it.
    #[must_use]
    pub fn windows_tooltip(&self) -> Option<String> {
        let tooltip = self.tooltip.as_deref()?;
        let mut units = 0;
        let mut end = 0;
        for (index, character) in tooltip.char_indices() {
            let width = character.len_utf16();
            if units + width > WINDOWS_TOOLTIP_UTF16_LIMIT {
                break;
            }
            units += width;
            end = index + character.len_utf8();
        }
        Some(tooltip[..end].to_owned())
    }
}

/// The Windows notification-area tooltip limit, in UTF-16 code units
/// (M232): `NOTIFYICONDATAW::szTip` is 128 units, and `tray-icon` copies at
/// most that many into it.
pub const WINDOWS_TOOLTIP_UTF16_LIMIT: usize = 128;

/// What the tray routed back: a menu choice or a click on the icon.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TrayEvent {
    /// A menu entry was chosen.
    Menu(TrayItemId),
    /// The icon was clicked.
    Click,
    /// The icon was double-clicked.
    DoubleClick,
}

impl TrayEvent {
    /// The event's stable name (`tray.menu`, `tray.click`, …).
    #[must_use]
    pub const fn species(&self) -> &'static str {
        match self {
            Self::Menu(_) => "tray.menu",
            Self::Click => "tray.click",
            Self::DoubleClick => "tray.double_click",
        }
    }
}

/// A tray failure.
#[derive(Debug, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum TrayError {
    /// No native backend is compiled into this build.
    #[error("no native tray backend is compiled: enable the `tray` feature")]
    Unavailable,
    /// The icon's pixel buffer does not match its declared size.
    #[error("invalid tray icon: expected {expected} RGBA bytes, got {actual}")]
    InvalidIcon {
        /// `width * height * 4`.
        expected: usize,
        /// The buffer's length.
        actual: usize,
    },
    /// Two menu entries share an id.
    #[error("duplicate tray menu id: {0}")]
    DuplicateItem(TrayItemId),
    /// A menu item has a blank label.
    #[error("tray menu item {id} has an empty label")]
    EmptyLabel {
        /// The unnamed item.
        id: TrayItemId,
    },
    /// The process's tray event handler is already owned by another host.
    #[error("a tray host already owns this process's tray events")]
    AlreadyOwned,
    /// The OS backend failed.
    #[error("the native tray backend failed: {message}")]
    Backend {
        /// The backend's own message.
        message: String,
    },
}

impl TrayError {
    /// The error's stable name (the M168 taxonomy's shape).
    #[must_use]
    pub const fn species(&self) -> &'static str {
        match self {
            Self::Unavailable => "platform.tray.unavailable",
            Self::InvalidIcon { .. } => "platform.tray.invalid_icon",
            Self::DuplicateItem(_) => "platform.tray.duplicate_item",
            Self::EmptyLabel { .. } => "platform.tray.empty_label",
            Self::AlreadyOwned => "platform.tray.already_owned",
            Self::Backend { .. } => "platform.tray.backend",
        }
    }
}

/// The engine that shows a tray and routes its events.
pub trait TrayBackend {
    /// Shows the tray described by `config` (or updates the shown one).
    ///
    /// # Errors
    ///
    /// [`TrayError`] when the model is invalid, the backend is unavailable,
    /// or the OS failed.
    fn show(&mut self, config: &TrayConfig) -> Result<(), TrayError>;

    /// Hides the tray (idempotent: hiding a hidden tray is not a failure).
    ///
    /// # Errors
    ///
    /// [`TrayError`] when the OS failed.
    fn hide(&mut self) -> Result<(), TrayError>;

    /// Whether the tray is currently shown.
    fn is_visible(&self) -> bool;

    /// Replaces the shown tray's menu.
    ///
    /// # Errors
    ///
    /// [`TrayError`] when the model is invalid or the OS failed.
    fn set_menu(&mut self, menu: &TrayMenu) -> Result<(), TrayError>;

    /// The next routed event, if one is waiting.
    fn poll_event(&mut self) -> Option<TrayEvent>;

    /// The backend's name for diagnostics.
    fn name(&self) -> &'static str {
        "custom"
    }
}

/// The app-facing tray handle: one backend behind the seam.
pub struct TrayHost {
    backend: Box<dyn TrayBackend>,
}

impl TrayHost {
    /// The build's native backend, or the refusing one when the `tray`
    /// feature is off.
    #[must_use]
    pub fn new() -> Self {
        Self {
            backend: default_backend(),
        }
    }

    /// Installs a caller-supplied backend (a fake in a test, a recording
    /// wrapper).
    #[must_use]
    pub fn with_backend(backend: impl TrayBackend + 'static) -> Self {
        Self {
            backend: Box::new(backend),
        }
    }

    /// Shows `config`, validating the menu first so every backend refuses
    /// the same models.
    ///
    /// # Errors
    ///
    /// [`TrayError`] when the menu is invalid, the backend is unavailable,
    /// or the OS failed.
    pub fn show(&mut self, config: &TrayConfig) -> Result<(), TrayError> {
        config.menu().validate()?;
        self.backend.show(config)
    }

    /// Hides the tray.
    ///
    /// # Errors
    ///
    /// [`TrayError`] when the OS failed.
    pub fn hide(&mut self) -> Result<(), TrayError> {
        self.backend.hide()
    }

    /// Shows the tray when hidden and hides it when shown, returning the
    /// new visibility.
    ///
    /// # Errors
    ///
    /// [`TrayError`] when the OS failed.
    pub fn toggle(&mut self, config: &TrayConfig) -> Result<bool, TrayError> {
        if self.backend.is_visible() {
            self.backend.hide()?;
            Ok(false)
        } else {
            self.show(config)?;
            Ok(true)
        }
    }

    /// Whether the tray is shown.
    #[must_use]
    pub fn is_visible(&self) -> bool {
        self.backend.is_visible()
    }

    /// Replaces the menu.
    ///
    /// # Errors
    ///
    /// [`TrayError`] when the menu is invalid or the OS failed.
    pub fn set_menu(&mut self, menu: &TrayMenu) -> Result<(), TrayError> {
        menu.validate()?;
        self.backend.set_menu(menu)
    }

    /// The next routed event, if one is waiting.
    pub fn poll_event(&mut self) -> Option<TrayEvent> {
        self.backend.poll_event()
    }

    /// The installed backend's name.
    #[must_use]
    pub fn backend_name(&self) -> &'static str {
        self.backend.name()
    }
}

impl Default for TrayHost {
    fn default() -> Self {
        Self::new()
    }
}

impl fmt::Debug for TrayHost {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("TrayHost")
            .field("backend", &self.backend.name())
            .field("visible", &self.backend.is_visible())
            .finish()
    }
}

/// The backend a feature-less build gets: every show is refused with
/// [`TrayError::Unavailable`].
#[cfg(not(feature = "tray"))]
struct UnavailableTray;

#[cfg(not(feature = "tray"))]
impl TrayBackend for UnavailableTray {
    fn show(&mut self, _config: &TrayConfig) -> Result<(), TrayError> {
        Err(TrayError::Unavailable)
    }

    fn hide(&mut self) -> Result<(), TrayError> {
        Ok(())
    }

    fn is_visible(&self) -> bool {
        false
    }

    fn set_menu(&mut self, _menu: &TrayMenu) -> Result<(), TrayError> {
        Err(TrayError::Unavailable)
    }

    fn poll_event(&mut self) -> Option<TrayEvent> {
        None
    }

    fn name(&self) -> &'static str {
        "unavailable"
    }
}

#[cfg(feature = "tray")]
fn default_backend() -> Box<dyn TrayBackend> {
    Box::new(native::TrayIconBackend::new())
}

#[cfg(not(feature = "tray"))]
fn default_backend() -> Box<dyn TrayBackend> {
    Box::new(UnavailableTray)
}

/// The adopted core's adapter: `tray-icon` 0.27 (the `muda` menu it
/// re-exports, the status item the OS draws).
#[cfg(feature = "tray")]
mod native {
    use super::{TrayBackend, TrayConfig, TrayEntry, TrayError, TrayEvent, TrayItemId, TrayMenu};
    use std::sync::OnceLock;
    use std::sync::mpsc::{Receiver, Sender, channel};
    use tray_icon::menu::{CheckMenuItem, Menu, MenuEvent, MenuItem, PredefinedMenuItem};
    use tray_icon::{TrayIcon, TrayIconBuilder, TrayIconEvent};

    /// The one process-wide event sender the global handlers write to.
    static EVENTS: OnceLock<Sender<TrayEvent>> = OnceLock::new();

    /// The menu id prefix that marks an entry as ours.
    const ID_PREFIX: &str = "alacer-tray-";

    /// The `muda` menu id for an app id.
    fn menu_id(id: TrayItemId) -> String {
        format!("{ID_PREFIX}{}", id.get())
    }

    /// The app id back out of a `muda` menu id, `None` for foreign ids
    /// (another library's menu item).
    fn app_id(id: &str) -> Option<TrayItemId> {
        id.strip_prefix(ID_PREFIX)?
            .parse::<u32>()
            .ok()
            .map(TrayItemId::new)
    }

    /// Installs the global tray event handlers once and returns their
    /// receiver; a second tray host is refused.
    fn install_handlers() -> Result<Receiver<TrayEvent>, TrayError> {
        let (sender, receiver) = channel();
        if EVENTS.set(sender).is_err() {
            return Err(TrayError::AlreadyOwned);
        }
        MenuEvent::set_event_handler(Some(std::sync::Arc::new(|event: MenuEvent| {
            if let Some(sender) = EVENTS.get()
                && let Some(id) = app_id(event.id.as_ref())
            {
                let _ = sender.send(TrayEvent::Menu(id));
            }
        })));
        TrayIconEvent::set_event_handler(Some(|event: TrayIconEvent| {
            let Some(sender) = EVENTS.get() else {
                return;
            };
            let routed = match event {
                TrayIconEvent::Click {
                    button: tray_icon::MouseButton::Left,
                    button_state: tray_icon::MouseButtonState::Up,
                    ..
                } => Some(TrayEvent::Click),
                TrayIconEvent::DoubleClick { .. } => Some(TrayEvent::DoubleClick),
                _ => None,
            };
            if let Some(event) = routed {
                let _ = sender.send(event);
            }
        }));
        Ok(receiver)
    }

    /// Builds the `muda` menu the tray shows.
    fn build_menu(model: &TrayMenu) -> Menu {
        let menu = Menu::new();
        for entry in model.entries() {
            match entry {
                TrayEntry::Item { id, label, enabled } => {
                    let item = MenuItem::with_id(menu_id(*id), label, *enabled, None);
                    let _ = menu.append(&item);
                }
                TrayEntry::Check {
                    id,
                    label,
                    checked,
                    enabled,
                } => {
                    let item =
                        CheckMenuItem::with_id(menu_id(*id), label, *enabled, *checked, None);
                    let _ = menu.append(&item);
                }
                TrayEntry::Separator => {
                    let _ = menu.append(&PredefinedMenuItem::separator());
                }
            }
        }
        menu
    }

    /// The `tray-icon`-backed backend.
    pub(super) struct TrayIconBackend {
        tray: Option<TrayIcon>,
        events: Option<Receiver<TrayEvent>>,
        visible: bool,
    }

    impl TrayIconBackend {
        pub(super) const fn new() -> Self {
            Self {
                tray: None,
                events: None,
                visible: false,
            }
        }

        fn update(&mut self, config: &TrayConfig) -> Result<(), TrayError> {
            let menu = build_menu(config.menu());
            let icon = tray_icon::Icon::from_rgba(
                config.icon().rgba().to_vec(),
                config.icon().width(),
                config.icon().height(),
            )
            .map_err(|error| TrayError::Backend {
                message: error.to_string(),
            })?;
            if let Some(tray) = &self.tray {
                tray.set_menu(Some(Box::new(menu.clone())));
                tray.set_icon(Some(icon))
                    .map_err(|error| TrayError::Backend {
                        message: error.to_string(),
                    })?;
                return Ok(());
            }
            let events = install_handlers()?;
            // Windows copies the tip into a 128-unit field; cut at a char
            // boundary first so a surrogate pair is never split (M232).
            #[cfg(target_os = "windows")]
            let tooltip = config.windows_tooltip().unwrap_or_default();
            #[cfg(not(target_os = "windows"))]
            let tooltip = config.tooltip_text().unwrap_or_default();
            let tray = TrayIconBuilder::new()
                .with_menu(Box::new(menu.clone()))
                .with_tooltip(tooltip)
                .with_title(config.title_text().unwrap_or_default())
                .with_icon(icon)
                .with_menu_on_left_click(config.opens_menu_on_left_click())
                .build()
                .map_err(|error| TrayError::Backend {
                    message: error.to_string(),
                })?;
            self.tray = Some(tray);
            self.events = Some(events);
            Ok(())
        }
    }

    impl TrayBackend for TrayIconBackend {
        fn show(&mut self, config: &TrayConfig) -> Result<(), TrayError> {
            self.update(config)?;
            if let Some(tray) = &self.tray {
                tray.set_visible(true).map_err(|error| TrayError::Backend {
                    message: error.to_string(),
                })?;
            }
            self.visible = true;
            Ok(())
        }

        fn hide(&mut self) -> Result<(), TrayError> {
            if let Some(tray) = &self.tray {
                tray.set_visible(false)
                    .map_err(|error| TrayError::Backend {
                        message: error.to_string(),
                    })?;
            }
            self.visible = false;
            Ok(())
        }

        fn is_visible(&self) -> bool {
            self.visible
        }

        fn set_menu(&mut self, menu: &TrayMenu) -> Result<(), TrayError> {
            let built = build_menu(menu);
            if let Some(tray) = &self.tray {
                tray.set_menu(Some(Box::new(built)));
            }
            Ok(())
        }

        fn poll_event(&mut self) -> Option<TrayEvent> {
            self.events.as_ref()?.try_recv().ok()
        }

        fn name(&self) -> &'static str {
            "tray-icon"
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{
        TrayBackend, TrayConfig, TrayEntry, TrayError, TrayEvent, TrayHost, TrayIcon, TrayItemId,
        TrayMenu,
    };
    use std::collections::VecDeque;

    fn icon() -> TrayIcon {
        TrayIcon::from_rgba(vec![0; 2 * 2 * 4], 2, 2).unwrap()
    }

    fn menu() -> TrayMenu {
        TrayMenu::new()
            .item(TrayItemId::new(1), "Open")
            .check(TrayItemId::new(2), "Enabled", true)
            .separator()
            .item(TrayItemId::new(3), "Quit")
    }

    #[test]
    fn the_menu_model_builds_in_order() {
        let menu = menu();
        assert_eq!(menu.len(), 4);
        assert_eq!(
            menu.ids().collect::<Vec<_>>(),
            vec![TrayItemId::new(1), TrayItemId::new(2), TrayItemId::new(3)]
        );
        assert!(matches!(
            menu.find(TrayItemId::new(2)),
            Some(TrayEntry::Check { checked: true, .. })
        ));
        assert_eq!(menu.entries()[2], TrayEntry::Separator);
        menu.validate().unwrap();
    }

    #[test]
    fn duplicate_and_empty_ids_are_refused() {
        let duplicate = TrayMenu::new()
            .item(TrayItemId::new(7), "One")
            .item(TrayItemId::new(7), "Two");
        assert_eq!(
            duplicate.validate(),
            Err(TrayError::DuplicateItem(TrayItemId::new(7)))
        );
        let unnamed = TrayMenu::new().item(TrayItemId::new(1), "  ");
        assert_eq!(
            unnamed.validate(),
            Err(TrayError::EmptyLabel {
                id: TrayItemId::new(1)
            })
        );
    }

    #[test]
    fn icons_validate_their_pixel_count() {
        assert!(TrayIcon::from_rgba(vec![0; 16], 2, 2).is_ok());
        assert_eq!(
            TrayIcon::from_rgba(vec![0; 15], 2, 2),
            Err(TrayError::InvalidIcon {
                expected: 16,
                actual: 15
            })
        );
    }

    /// A backend that records the model and hands out scripted events.
    struct FakeTray {
        shown: Option<TrayConfig>,
        events: VecDeque<TrayEvent>,
        visible: bool,
    }

    impl TrayBackend for FakeTray {
        fn show(&mut self, config: &TrayConfig) -> Result<(), TrayError> {
            self.shown = Some(config.clone());
            self.visible = true;
            Ok(())
        }

        fn hide(&mut self) -> Result<(), TrayError> {
            self.visible = false;
            Ok(())
        }

        fn is_visible(&self) -> bool {
            self.visible
        }

        fn set_menu(&mut self, menu: &TrayMenu) -> Result<(), TrayError> {
            if let Some(config) = &mut self.shown {
                config.menu = menu.clone();
            }
            Ok(())
        }

        fn poll_event(&mut self) -> Option<TrayEvent> {
            self.events.pop_front()
        }
    }

    #[test]
    fn the_host_shows_toggles_and_routes_events() {
        let mut host = TrayHost::with_backend(FakeTray {
            shown: None,
            events: VecDeque::from([TrayEvent::Menu(TrayItemId::new(3)), TrayEvent::Click]),
            visible: false,
        });
        let config = TrayConfig::new(icon(), menu()).tooltip("Alacer");
        host.show(&config).unwrap();
        assert!(host.is_visible());
        assert!(!host.toggle(&config).unwrap());
        assert!(!host.is_visible());
        assert!(host.toggle(&config).unwrap());
        assert_eq!(host.poll_event(), Some(TrayEvent::Menu(TrayItemId::new(3))));
        assert_eq!(host.poll_event(), Some(TrayEvent::Click));
        assert_eq!(host.poll_event(), None);
    }

    #[test]
    fn the_host_refuses_an_invalid_menu_before_the_backend() {
        let mut host = TrayHost::with_backend(FakeTray {
            shown: None,
            events: VecDeque::new(),
            visible: false,
        });
        let bad = TrayMenu::new()
            .item(TrayItemId::new(1), "One")
            .item(TrayItemId::new(1), "Again");
        let config = TrayConfig::new(icon(), bad);
        assert!(matches!(
            host.show(&config),
            Err(TrayError::DuplicateItem(id)) if id == TrayItemId::new(1)
        ));
        assert!(!host.is_visible());
    }

    #[test]
    fn event_species_are_named() {
        assert_eq!(TrayEvent::Menu(TrayItemId::new(1)).species(), "tray.menu");
        assert_eq!(TrayEvent::Click.species(), "tray.click");
        assert_eq!(TrayEvent::DoubleClick.species(), "tray.double_click");
    }

    #[test]
    fn the_windows_tooltip_is_cut_at_a_char_boundary() {
        use super::WINDOWS_TOOLTIP_UTF16_LIMIT;

        let long = TrayConfig::new(icon(), TrayMenu::new()).tooltip("a".repeat(200));
        let tip = long.windows_tooltip().unwrap();
        assert_eq!(tip.len(), WINDOWS_TOOLTIP_UTF16_LIMIT);

        // A non-BMP character needs two UTF-16 units: 127 ASCII plus one
        // emoji is 129, so the emoji is dropped whole (never a lone
        // surrogate, which tray-icon's own cut could produce).
        let mut text = "a".repeat(127);
        text.push('😀');
        let config = TrayConfig::new(icon(), TrayMenu::new()).tooltip(text);
        assert_eq!(config.windows_tooltip().unwrap(), "a".repeat(127));

        // No tooltip: nothing to show, nothing to cut.
        assert_eq!(
            TrayConfig::new(icon(), TrayMenu::new()).windows_tooltip(),
            None
        );
    }
}
