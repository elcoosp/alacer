//! The native dialog seam (M221, ADR-0242): the OS's own file panels and
//! alerts, asked as one request and answered as one typed outcome.
//!
//! The adopted core is `rfd` behind the `dialogs` feature
//! (`NSOpenPanel`/`NSSavePanel`/`NSAlert` on macOS, `IFileDialog`/
//! `TaskDialog` on Windows, the XDG portal or GTK on Linux). The platform
//! owns the adapter (ADR-9); nothing here leaks an `rfd` type into the seam's
//! vocabulary.
//!
//! # The model
//!
//! A [`DialogRequest`] names what is asked (a file to open, a save target, a
//! folder, a message, a confirmation) and a [`DialogBackend`] answers with a
//! [`DialogOutcome`] or a [`DialogError`]. The outcome vocabulary keeps the
//! user's *dismissal* a named answer: [`DialogOutcome::Cancelled`] is never
//! an empty path and never an `Option` collapsed to `None` at the seam.
//!
//! # Sync, not async
//!
//! The seam is **synchronous**: [`NativeDialogs::request`] blocks until the
//! user answers. That is the shape the winit loop needs, and it is why:
//!
//! - On macOS the panels and alerts are `AppKit` objects that must run on the
//!   process's main thread, which the winit event loop owns. `rfd`'s async
//!   API does not lift that requirement on macOS; it only moves the wait off
//!   the caller's stack. The OS runs a nested modal run loop while the panel
//!   is up, so the app's window keeps repainting and the app keeps answering
//!   events even though this call has not returned.
//! - On Windows and Linux the panel blocks the same loop the same way; an app
//!   that wants the answer later can run the request on a worker thread and
//!   route the result back through the loop's user-event channel, but that is
//!   the caller's composition, not the seam's contract.
//!
//! An async shape was considered and refused: it would either promise
//! off-main-thread panels on macOS (untrue) or need a runtime the platform
//! does not own. The synchronous call is the one both stories reduce to.

use raw_window_handle::{
    DisplayHandle, HandleError, HasDisplayHandle, HasWindowHandle, WindowHandle,
};
use std::cell::RefCell;
use std::fmt;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;

/// One extension filter a file panel offers: a display name and the
/// extensions (without the dot) it matches.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileFilter {
    name: String,
    extensions: Vec<String>,
}

impl FileFilter {
    /// A filter named `name` matching `extensions` (each without the dot).
    #[must_use]
    pub fn new(
        name: impl Into<String>,
        extensions: impl IntoIterator<Item = impl Into<String>>,
    ) -> Self {
        Self {
            name: name.into(),
            extensions: extensions.into_iter().map(Into::into).collect(),
        }
    }

    /// The filter's display name (`Text files`).
    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }

    /// The extensions it matches, without the leading dot (`txt`).
    #[must_use]
    pub fn extensions(&self) -> &[String] {
        &self.extensions
    }
}

/// A file-open request: one file or many, filtered by extension.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpenFile {
    title: String,
    filters: Vec<FileFilter>,
    multiple: bool,
    directory: Option<PathBuf>,
}

impl OpenFile {
    /// An open request titled `title`, one file, no filter.
    #[must_use]
    pub fn new(title: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            filters: Vec::new(),
            multiple: false,
            directory: None,
        }
    }

    /// Adds an extension filter (panels show them as a format choice).
    #[must_use]
    pub fn filter(mut self, filter: FileFilter) -> Self {
        self.filters.push(filter);
        self
    }

    /// Allows choosing several files at once.
    #[must_use]
    pub const fn multiple(mut self) -> Self {
        self.multiple = true;
        self
    }

    /// Opens the panel at `directory`.
    #[must_use]
    pub fn directory(mut self, directory: impl Into<PathBuf>) -> Self {
        self.directory = Some(directory.into());
        self
    }

    /// The request's title.
    #[must_use]
    pub fn title(&self) -> &str {
        &self.title
    }

    /// The filters in the order they were added.
    #[must_use]
    pub fn filters(&self) -> &[FileFilter] {
        &self.filters
    }

    /// Whether several files may be chosen.
    #[must_use]
    pub const fn is_multiple(&self) -> bool {
        self.multiple
    }

    /// The directory the panel opens at, when one was set.
    #[must_use]
    pub fn initial_directory(&self) -> Option<&Path> {
        self.directory.as_deref()
    }
}

/// A save request: where to write, suggested name and filters.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SaveFile {
    title: String,
    filters: Vec<FileFilter>,
    suggested_name: Option<String>,
    directory: Option<PathBuf>,
}

impl SaveFile {
    /// A save request titled `title` with no filter or suggested name.
    #[must_use]
    pub fn new(title: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            filters: Vec::new(),
            suggested_name: None,
            directory: None,
        }
    }

    /// Adds an extension filter.
    #[must_use]
    pub fn filter(mut self, filter: FileFilter) -> Self {
        self.filters.push(filter);
        self
    }

    /// Pre-fills the file name field.
    #[must_use]
    pub fn suggested_name(mut self, name: impl Into<String>) -> Self {
        self.suggested_name = Some(name.into());
        self
    }

    /// Opens the panel at `directory`.
    #[must_use]
    pub fn directory(mut self, directory: impl Into<PathBuf>) -> Self {
        self.directory = Some(directory.into());
        self
    }

    /// The request's title.
    #[must_use]
    pub fn title(&self) -> &str {
        &self.title
    }

    /// The filters in the order they were added.
    #[must_use]
    pub fn filters(&self) -> &[FileFilter] {
        &self.filters
    }

    /// The pre-filled file name, when one was set.
    #[must_use]
    pub fn suggested(&self) -> Option<&str> {
        self.suggested_name.as_deref()
    }

    /// The directory the panel opens at, when one was set.
    #[must_use]
    pub fn initial_directory(&self) -> Option<&Path> {
        self.directory.as_deref()
    }
}

/// A folder-pick request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PickFolder {
    title: String,
    directory: Option<PathBuf>,
}

impl PickFolder {
    /// A folder pick titled `title`.
    #[must_use]
    pub fn new(title: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            directory: None,
        }
    }

    /// Opens the panel at `directory`.
    #[must_use]
    pub fn directory(mut self, directory: impl Into<PathBuf>) -> Self {
        self.directory = Some(directory.into());
        self
    }

    /// The request's title.
    #[must_use]
    pub fn title(&self) -> &str {
        &self.title
    }

    /// The directory the panel opens at, when one was set.
    #[must_use]
    pub fn initial_directory(&self) -> Option<&Path> {
        self.directory.as_deref()
    }
}

/// The severity an alert paints and announces.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum MessageLevel {
    /// An informational message.
    #[default]
    Info,
    /// A warning.
    Warning,
    /// An error.
    Error,
}

impl MessageLevel {
    /// The level's stable name (`info`, `warning`, `error`).
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Info => "info",
            Self::Warning => "warning",
            Self::Error => "error",
        }
    }
}

/// The buttons an alert offers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum MessageButtons {
    /// One acknowledgement button.
    #[default]
    Ok,
    /// Acknowledge or dismiss.
    OkCancel,
    /// Yes or no.
    YesNo,
    /// Yes, no, or dismiss.
    YesNoCancel,
}

/// A message (alert) request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Message {
    level: MessageLevel,
    title: String,
    description: String,
    buttons: MessageButtons,
}

impl Message {
    /// An alert at `level` titled `title` with `description` and one
    /// acknowledgement button.
    #[must_use]
    pub fn new(
        level: MessageLevel,
        title: impl Into<String>,
        description: impl Into<String>,
    ) -> Self {
        Self {
            level,
            title: title.into(),
            description: description.into(),
            buttons: MessageButtons::Ok,
        }
    }

    /// Chooses the button set.
    #[must_use]
    pub const fn buttons(mut self, buttons: MessageButtons) -> Self {
        self.buttons = buttons;
        self
    }

    /// The severity.
    #[must_use]
    pub const fn level(&self) -> MessageLevel {
        self.level
    }

    /// The alert's title.
    #[must_use]
    pub fn title(&self) -> &str {
        &self.title
    }

    /// The body text.
    #[must_use]
    pub fn description(&self) -> &str {
        &self.description
    }

    /// The buttons offered.
    #[must_use]
    pub const fn button_set(&self) -> MessageButtons {
        self.buttons
    }
}

/// A confirmation request: the OS's yes/no, optionally cancellable.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Confirm {
    title: String,
    description: String,
    cancellable: bool,
}

impl Confirm {
    /// A confirmation titled `title` with `description`, yes/no only.
    #[must_use]
    pub fn new(title: impl Into<String>, description: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            description: description.into(),
            cancellable: false,
        }
    }

    /// Offers a cancel button beside yes and no.
    #[must_use]
    pub const fn cancellable(mut self) -> Self {
        self.cancellable = true;
        self
    }

    /// The question's title.
    #[must_use]
    pub fn title(&self) -> &str {
        &self.title
    }

    /// The question's body.
    #[must_use]
    pub fn description(&self) -> &str {
        &self.description
    }

    /// Whether a cancel button is offered.
    #[must_use]
    pub const fn is_cancellable(&self) -> bool {
        self.cancellable
    }
}

/// What a dialog asks: one request, one kind.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DialogRequest {
    /// Choose one or many files to open.
    OpenFile(OpenFile),
    /// Choose where to save.
    SaveFile(SaveFile),
    /// Choose a folder.
    PickFolder(PickFolder),
    /// Show a message.
    Message(Message),
    /// Ask a yes/no question.
    Confirm(Confirm),
}

impl DialogRequest {
    /// The request kind's stable name (`dialog.open_file`, …) — the
    /// vocabulary a refusal and a trail record speak.
    #[must_use]
    pub const fn species(&self) -> &'static str {
        match self {
            Self::OpenFile(_) => "dialog.open_file",
            Self::SaveFile(_) => "dialog.save_file",
            Self::PickFolder(_) => "dialog.pick_folder",
            Self::Message(_) => "dialog.message",
            Self::Confirm(_) => "dialog.confirm",
        }
    }
}

impl From<OpenFile> for DialogRequest {
    fn from(request: OpenFile) -> Self {
        Self::OpenFile(request)
    }
}

impl From<SaveFile> for DialogRequest {
    fn from(request: SaveFile) -> Self {
        Self::SaveFile(request)
    }
}

impl From<PickFolder> for DialogRequest {
    fn from(request: PickFolder) -> Self {
        Self::PickFolder(request)
    }
}

impl From<Message> for DialogRequest {
    fn from(request: Message) -> Self {
        Self::Message(request)
    }
}

impl From<Confirm> for DialogRequest {
    fn from(request: Confirm) -> Self {
        Self::Confirm(request)
    }
}

/// What an alert or confirmation was answered with: the button the user
/// pressed, never the dialog's dismissal (that is
/// [`DialogOutcome::Cancelled`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DialogAnswer {
    /// The acknowledgement button.
    Ok,
    /// Yes.
    Yes,
    /// No.
    No,
    /// A platform-supplied custom button, named by its label.
    Custom(String),
}

impl DialogAnswer {
    /// The answer's stable name (`dialog.answered.yes`, …).
    #[must_use]
    pub fn species(&self) -> &'static str {
        match self {
            Self::Ok => "dialog.answered.ok",
            Self::Yes => "dialog.answered.yes",
            Self::No => "dialog.answered.no",
            Self::Custom(_) => "dialog.answered.custom",
        }
    }
}

/// The user's answer to a [`DialogRequest`].
///
/// The variants keep the request kinds apart: a picker answers a path, an
/// alert answers a button, and a dismissed dialog answers
/// [`Cancelled`](Self::Cancelled) whatever it was.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum DialogOutcome {
    /// One file or folder was chosen.
    Picked(PathBuf),
    /// Several files were chosen (an open request that allowed it).
    PickedMany(Vec<PathBuf>),
    /// A save target was chosen.
    Saved(PathBuf),
    /// An alert or confirmation was answered with a button.
    Answered(DialogAnswer),
    /// The user dismissed the dialog (cancel, escape, or window close).
    Cancelled,
}

impl DialogOutcome {
    /// The outcome's stable name (`dialog.picked`, `dialog.cancelled`, …).
    #[must_use]
    pub fn species(&self) -> &'static str {
        match self {
            Self::Picked(_) => "dialog.picked",
            Self::PickedMany(_) => "dialog.picked_many",
            Self::Saved(_) => "dialog.saved",
            Self::Answered(answer) => answer.species(),
            Self::Cancelled => "dialog.cancelled",
        }
    }

    /// The chosen path for a single-path outcome (`Picked`/`Saved`),
    /// `None` otherwise — a cancellation has no path to give.
    #[must_use]
    pub fn selected_path(&self) -> Option<&Path> {
        match self {
            Self::Picked(path) | Self::Saved(path) => Some(path),
            _ => None,
        }
    }

    /// Whether the user dismissed the dialog.
    #[must_use]
    pub const fn is_cancelled(&self) -> bool {
        matches!(self, Self::Cancelled)
    }
}

/// A dialog failure.
#[derive(Debug, Clone, thiserror::Error)]
#[non_exhaustive]
pub enum DialogError {
    /// No native backend is compiled into this build: the request was
    /// refused, never answered with an invented outcome.
    #[error("no native dialog backend is compiled: enable the `dialogs` feature")]
    Unavailable,
    /// The request is malformed (an empty title, a filter with no
    /// extensions).
    #[error("invalid dialog request: {reason}")]
    InvalidRequest {
        /// What is wrong.
        reason: String,
    },
    /// The OS backend failed to show the dialog.
    #[error("the native dialog backend failed: {message}")]
    Backend {
        /// The backend's own message.
        message: String,
    },
    /// The backend answered an outcome the request did not ask for (a
    /// path for an alert, a button for a picker).
    #[error("the backend answered `{answered}` for a `{asked}` request")]
    MismatchedOutcome {
        /// The request's species.
        asked: &'static str,
        /// The outcome's species.
        answered: &'static str,
    },
}

impl DialogError {
    /// The error's stable name (the M168 taxonomy's shape: one species per
    /// refusal).
    #[must_use]
    pub const fn species(&self) -> &'static str {
        match self {
            Self::Unavailable => "platform.dialog.unavailable",
            Self::InvalidRequest { .. } => "platform.dialog.invalid_request",
            Self::Backend { .. } => "platform.dialog.backend",
            Self::MismatchedOutcome { .. } => "platform.dialog.mismatched_outcome",
        }
    }
}

/// The native window a dialog belongs to: the owner handle the OS attaches
/// the panel to (M232).
///
/// On Windows this is the `HWND` `IFileDialog::Show` takes and the
/// `hwndParent` the message box (`MessageBoxW`, or `TaskDialogIndirect` with
/// `common-controls-v6`) takes; on macOS it is the `NSWindow` the
/// panel runs as a sheet for; on the XDG portal it is the window identifier.
/// The type wraps any [`HasWindowHandle`] + [`HasDisplayHandle`] value (a
/// `winit::Window`, or the `Arc<Window>` the platform owns), so an app never
/// passes a bare pointer here.
///
/// A bare [`RawWindowHandle`](raw_window_handle::RawWindowHandle) is *not*
/// accepted: turning one back into a [`WindowHandle`] is `unsafe`
/// (`WindowHandle::borrow_raw`) and this workspace forbids unsafe code. The
/// M186 escape hatch exposes raw handles ([`crate::platform::PlatformWindow::
/// window_handle`]); an app that has only those wraps the real window it got
/// them from, not the numbers.
#[derive(Clone)]
pub struct DialogOwner {
    owner: Arc<dyn WindowOwner>,
}

/// The combined trait: one `Arc` that is both a window handle and a display
/// handle source.
///
/// A `dyn WindowOwner` implements its supertraits, so `owner.window_handle()`
/// dispatches through the concrete window's implementation.
trait WindowOwner: HasWindowHandle + HasDisplayHandle {}

impl<T: HasWindowHandle + HasDisplayHandle> WindowOwner for T {}

impl DialogOwner {
    /// Wraps `window` as a dialog owner.
    pub fn new<W: HasWindowHandle + HasDisplayHandle + 'static>(window: W) -> Self {
        Self {
            owner: Arc::new(window),
        }
    }
}

impl HasWindowHandle for DialogOwner {
    fn window_handle(&self) -> Result<WindowHandle<'_>, HandleError> {
        self.owner.window_handle()
    }
}

impl HasDisplayHandle for DialogOwner {
    fn display_handle(&self) -> Result<DisplayHandle<'_>, HandleError> {
        self.owner.display_handle()
    }
}

impl fmt::Debug for DialogOwner {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("DialogOwner").finish_non_exhaustive()
    }
}

/// The shared owner slot: the [`NativeDialogs`] handle holds one, the
/// platform loop fills it once the window exists, and every request reads the
/// current value (M232).
///
/// It is `Rc<RefCell<_>>` because the dialog seam is main-thread-only (the
/// panels are, on every platform) and the app and the loop both hold it.
pub type DialogOwnerSlot = Rc<RefCell<Option<DialogOwner>>>;

/// The engine that shows a request and answers it.
///
/// Implementations own the native call; the model ([`DialogRequest`],
/// [`DialogOutcome`], [`DialogError`]) is this crate's, so a fake backend
/// answers exactly what a native one would.
pub trait DialogBackend {
    /// Records the owner window the next request attaches to (M232).
    ///
    /// The default ignores it: a fake, or a backend with no notion of a
    /// parent window, answers the model alone.
    fn set_owner(&mut self, _owner: Option<&DialogOwner>) {}

    /// Shows `request` and waits for the answer.
    ///
    /// # Errors
    ///
    /// [`DialogError`] when the request is invalid, the backend is
    /// unavailable, or the OS failed.
    fn request(&mut self, request: &DialogRequest) -> Result<DialogOutcome, DialogError>;

    /// The backend's name for diagnostics (`rfd`, `fake`).
    fn name(&self) -> &'static str {
        "custom"
    }
}

/// The app-facing dialog handle: one backend behind the seam.
///
/// [`NativeDialogs::new`] resolves to the `rfd` backend when the `dialogs`
/// feature is compiled and to the honest refusal otherwise; tests and
/// headless hosts install their own with [`with_backend`](Self::with_backend).
pub struct NativeDialogs {
    backend: Box<dyn DialogBackend>,
    owner: DialogOwnerSlot,
}

impl NativeDialogs {
    /// The build's native backend, or the refusing one when the `dialogs`
    /// feature is off.
    #[must_use]
    pub fn new() -> Self {
        Self {
            backend: default_backend(),
            owner: DialogOwnerSlot::default(),
        }
    }

    /// Installs a caller-supplied backend (a fake in a test, another OS's
    /// adapter, a recording wrapper).
    #[must_use]
    pub fn with_backend(backend: impl DialogBackend + 'static) -> Self {
        Self {
            backend: Box::new(backend),
            owner: DialogOwnerSlot::default(),
        }
    }

    /// The owner slot, cloneable and shared with the platform loop (M232):
    /// the loop writes the live window handle into it when the window
    /// exists, and the next request attaches to it.
    #[must_use]
    pub fn owner_slot(&self) -> DialogOwnerSlot {
        Rc::clone(&self.owner)
    }

    /// Sets the owner window directly (an app that already holds one).
    pub fn set_owner(&mut self, owner: DialogOwner) {
        *self.owner.borrow_mut() = Some(owner);
    }

    /// Shows `request` and returns its typed answer.
    ///
    /// # Errors
    ///
    /// [`DialogError`] when the backend is unavailable, the request is
    /// invalid, or the OS failed.
    pub fn request(&mut self, request: &DialogRequest) -> Result<DialogOutcome, DialogError> {
        let owner = self.owner.borrow().clone();
        self.backend.set_owner(owner.as_ref());
        self.backend.request(request)
    }

    /// The installed backend's name.
    #[must_use]
    pub fn backend_name(&self) -> &'static str {
        self.backend.name()
    }
}

impl Default for NativeDialogs {
    fn default() -> Self {
        Self::new()
    }
}

impl std::fmt::Debug for NativeDialogs {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("NativeDialogs")
            .field("backend", &self.backend.name())
            .field("owner", &self.owner.borrow().is_some())
            .finish()
    }
}

/// The backend a feature-less build gets: every request is refused with
/// [`DialogError::Unavailable`].
#[cfg(not(feature = "dialogs"))]
struct UnavailableDialogs;

#[cfg(not(feature = "dialogs"))]
impl DialogBackend for UnavailableDialogs {
    fn request(&mut self, _request: &DialogRequest) -> Result<DialogOutcome, DialogError> {
        Err(DialogError::Unavailable)
    }

    fn name(&self) -> &'static str {
        "unavailable"
    }
}

#[cfg(feature = "dialogs")]
fn default_backend() -> Box<dyn DialogBackend> {
    Box::new(rfd_backend::RfdDialogs::default())
}

#[cfg(not(feature = "dialogs"))]
fn default_backend() -> Box<dyn DialogBackend> {
    Box::new(UnavailableDialogs)
}

/// The adopted core's adapter: `rfd` 0.18 (the `NSOpenPanel`/`NSSavePanel`/
/// `NSAlert` family on macOS, `IFileDialog`/`TaskDialog` on Windows).
#[cfg(feature = "dialogs")]
mod rfd_backend {
    use super::{
        Confirm, DialogAnswer, DialogBackend, DialogError, DialogOutcome, DialogOwner,
        DialogRequest, Message, MessageButtons, MessageLevel, OpenFile, PickFolder, SaveFile,
    };

    /// The `rfd`-backed backend.
    #[derive(Default)]
    pub(super) struct RfdDialogs {
        /// The owner window the next request attaches to (M232): rfd turns
        /// its `HasWindowHandle` into the platform's parent handle.
        owner: Option<DialogOwner>,
    }

    /// The filters and initial directory every file panel shares, parented
    /// to `owner` when the app supplied one.
    fn file_dialog(
        title: &str,
        filters: &[super::FileFilter],
        directory: Option<&std::path::Path>,
        owner: Option<&DialogOwner>,
    ) -> rfd::FileDialog {
        let mut dialog = rfd::FileDialog::new().set_title(title);
        for filter in filters {
            dialog = dialog.add_filter(filter.name(), filter.extensions());
        }
        if let Some(directory) = directory {
            dialog = dialog.set_directory(directory);
        }
        if let Some(owner) = owner {
            dialog = dialog.set_parent(owner);
        }
        dialog
    }

    fn open_file(request: &OpenFile, owner: Option<&DialogOwner>) -> DialogOutcome {
        let dialog = file_dialog(
            request.title(),
            request.filters(),
            request.initial_directory(),
            owner,
        );
        if request.is_multiple() {
            match dialog.pick_files() {
                Some(paths) if paths.is_empty() => DialogOutcome::Cancelled,
                Some(paths) => DialogOutcome::PickedMany(paths),
                None => DialogOutcome::Cancelled,
            }
        } else {
            match dialog.pick_file() {
                Some(path) => DialogOutcome::Picked(path),
                None => DialogOutcome::Cancelled,
            }
        }
    }

    fn save_file(request: &SaveFile, owner: Option<&DialogOwner>) -> DialogOutcome {
        let mut dialog = file_dialog(
            request.title(),
            request.filters(),
            request.initial_directory(),
            owner,
        );
        if let Some(name) = request.suggested() {
            dialog = dialog.set_file_name(name);
        }
        match dialog.save_file() {
            Some(path) => DialogOutcome::Saved(path),
            None => DialogOutcome::Cancelled,
        }
    }

    fn pick_folder(request: &PickFolder, owner: Option<&DialogOwner>) -> DialogOutcome {
        let mut dialog = rfd::FileDialog::new().set_title(request.title());
        if let Some(directory) = request.initial_directory() {
            dialog = dialog.set_directory(directory);
        }
        if let Some(owner) = owner {
            dialog = dialog.set_parent(owner);
        }
        match dialog.pick_folder() {
            Some(path) => DialogOutcome::Picked(path),
            None => DialogOutcome::Cancelled,
        }
    }

    const fn level(level: MessageLevel) -> rfd::MessageLevel {
        match level {
            MessageLevel::Info => rfd::MessageLevel::Info,
            MessageLevel::Warning => rfd::MessageLevel::Warning,
            MessageLevel::Error => rfd::MessageLevel::Error,
        }
    }

    const fn buttons(buttons: MessageButtons) -> rfd::MessageButtons {
        match buttons {
            MessageButtons::Ok => rfd::MessageButtons::Ok,
            MessageButtons::OkCancel => rfd::MessageButtons::OkCancel,
            MessageButtons::YesNo => rfd::MessageButtons::YesNo,
            MessageButtons::YesNoCancel => rfd::MessageButtons::YesNoCancel,
        }
    }

    fn alert(answer: rfd::MessageDialogResult) -> DialogOutcome {
        match answer {
            rfd::MessageDialogResult::Yes => DialogOutcome::Answered(DialogAnswer::Yes),
            rfd::MessageDialogResult::No => DialogOutcome::Answered(DialogAnswer::No),
            rfd::MessageDialogResult::Ok => DialogOutcome::Answered(DialogAnswer::Ok),
            rfd::MessageDialogResult::Cancel => DialogOutcome::Cancelled,
            rfd::MessageDialogResult::Custom(label) => {
                DialogOutcome::Answered(DialogAnswer::Custom(label))
            }
        }
    }

    fn message(request: &Message, owner: Option<&DialogOwner>) -> DialogOutcome {
        let mut dialog = rfd::MessageDialog::new()
            .set_level(level(request.level()))
            .set_title(request.title())
            .set_description(request.description())
            .set_buttons(buttons(request.button_set()));
        if let Some(owner) = owner {
            dialog = dialog.set_parent(owner);
        }
        alert(dialog.show())
    }

    fn confirm(request: &Confirm, owner: Option<&DialogOwner>) -> DialogOutcome {
        let buttons = if request.is_cancellable() {
            rfd::MessageButtons::YesNoCancel
        } else {
            rfd::MessageButtons::YesNo
        };
        let mut dialog = rfd::MessageDialog::new()
            .set_level(rfd::MessageLevel::Warning)
            .set_title(request.title())
            .set_description(request.description())
            .set_buttons(buttons);
        if let Some(owner) = owner {
            dialog = dialog.set_parent(owner);
        }
        alert(dialog.show())
    }

    /// Keeps the response typed: a path outcome only where a path was asked,
    /// an answer only where a question was.
    fn check(
        request: &DialogRequest,
        outcome: DialogOutcome,
    ) -> Result<DialogOutcome, DialogError> {
        let fits = matches!(
            (request, &outcome),
            (
                DialogRequest::OpenFile(_),
                DialogOutcome::Picked(_) | DialogOutcome::PickedMany(_)
            ) | (DialogRequest::SaveFile(_), DialogOutcome::Saved(_))
                | (DialogRequest::PickFolder(_), DialogOutcome::Picked(_))
                | (
                    DialogRequest::Message(_) | DialogRequest::Confirm(_),
                    DialogOutcome::Answered(_)
                )
                | (_, DialogOutcome::Cancelled)
        );
        if fits {
            Ok(outcome)
        } else {
            Err(DialogError::MismatchedOutcome {
                asked: request.species(),
                answered: outcome.species(),
            })
        }
    }

    impl DialogBackend for RfdDialogs {
        fn request(&mut self, request: &DialogRequest) -> Result<DialogOutcome, DialogError> {
            let owner = self.owner.as_ref();
            let outcome = match request {
                DialogRequest::OpenFile(open) => open_file(open, owner),
                DialogRequest::SaveFile(save) => save_file(save, owner),
                DialogRequest::PickFolder(folder) => pick_folder(folder, owner),
                DialogRequest::Message(alert_request) => message(alert_request, owner),
                DialogRequest::Confirm(confirm_request) => confirm(confirm_request, owner),
            };
            check(request, outcome)
        }

        fn set_owner(&mut self, owner: Option<&DialogOwner>) {
            self.owner = owner.cloned();
        }

        fn name(&self) -> &'static str {
            "rfd"
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{
        Confirm, DialogAnswer, DialogBackend, DialogError, DialogOutcome, DialogRequest,
        FileFilter, Message, MessageButtons, MessageLevel, NativeDialogs, OpenFile, PickFolder,
        SaveFile,
    };
    use std::path::PathBuf;

    /// A backend that answers exactly what it was told, recording the asks.
    struct Fake {
        answer: Result<DialogOutcome, DialogError>,
        seen: Vec<DialogRequest>,
    }

    impl DialogBackend for Fake {
        fn request(&mut self, request: &DialogRequest) -> Result<DialogOutcome, DialogError> {
            self.seen.push(request.clone());
            self.answer.clone()
        }
    }

    fn fake(answer: Result<DialogOutcome, DialogError>) -> NativeDialogs {
        NativeDialogs::with_backend(Fake {
            answer,
            seen: Vec::new(),
        })
    }

    #[test]
    fn request_round_trips_and_the_outcome_is_typed() {
        let mut dialogs = fake(Ok(DialogOutcome::PickedMany(vec![
            PathBuf::from("/tmp/a.txt"),
            PathBuf::from("/tmp/b.txt"),
        ])));
        let request = DialogRequest::from(
            OpenFile::new("Open")
                .filter(FileFilter::new("Text", ["txt", "md"]))
                .multiple()
                .directory("/tmp"),
        );
        let outcome = dialogs.request(&request).unwrap();
        assert_eq!(
            outcome,
            DialogOutcome::PickedMany(vec![
                PathBuf::from("/tmp/a.txt"),
                PathBuf::from("/tmp/b.txt"),
            ])
        );
        assert_eq!(outcome.species(), "dialog.picked_many");
        assert_eq!(request.species(), "dialog.open_file");
    }

    #[test]
    fn every_request_kind_has_its_species_and_path_outcome() {
        let cases = [
            (
                DialogRequest::from(SaveFile::new("Save")),
                "dialog.save_file",
            ),
            (
                DialogRequest::from(PickFolder::new("Folder")),
                "dialog.pick_folder",
            ),
            (
                DialogRequest::from(Message::new(MessageLevel::Info, "Hi", "There")),
                "dialog.message",
            ),
            (
                DialogRequest::from(Confirm::new("Sure?", "Really")),
                "dialog.confirm",
            ),
        ];
        for (request, species) in cases {
            assert_eq!(request.species(), species);
        }
        assert_eq!(
            DialogOutcome::Saved(PathBuf::from("/tmp/x.txt")).selected_path(),
            Some(std::path::Path::new("/tmp/x.txt"))
        );
    }

    #[test]
    fn a_cancelled_dialog_is_a_named_outcome_not_an_empty_path() {
        let mut dialogs = fake(Ok(DialogOutcome::Cancelled));
        let outcome = dialogs
            .request(&DialogRequest::from(OpenFile::new("Open")))
            .unwrap();
        assert!(outcome.is_cancelled());
        assert_eq!(outcome.species(), "dialog.cancelled");
        assert_eq!(outcome.selected_path(), None);
        assert_ne!(outcome, DialogOutcome::Picked(PathBuf::new()));
    }

    #[test]
    fn an_unavailable_backend_refuses_with_the_taxonomy_species() {
        let mut dialogs = fake(Err(DialogError::Unavailable));
        let error = dialogs
            .request(&DialogRequest::from(SaveFile::new("Save")))
            .unwrap_err();
        assert_eq!(error.species(), "platform.dialog.unavailable");
    }

    #[test]
    fn the_featureless_build_refuses_honestly() {
        // With `dialogs` off, `new` installs the refusing backend; with it
        // on, the backend is rfd. Either way the handle names its engine.
        let dialogs = NativeDialogs::new();
        assert!(matches!(dialogs.backend_name(), "unavailable" | "rfd"));
    }

    #[test]
    fn answer_species_are_named() {
        assert_eq!(DialogAnswer::Ok.species(), "dialog.answered.ok");
        assert_eq!(DialogAnswer::Yes.species(), "dialog.answered.yes");
        assert_eq!(DialogAnswer::No.species(), "dialog.answered.no");
        assert_eq!(
            DialogAnswer::Custom("Later".into()).species(),
            "dialog.answered.custom"
        );
        assert_eq!(
            DialogOutcome::Answered(DialogAnswer::Yes).species(),
            "dialog.answered.yes"
        );
        assert_eq!(MessageButtons::YesNoCancel, MessageButtons::YesNoCancel);
    }

    /// A stand-in native window: it has no real handle, so the delegation
    /// path answers the honest error (the same shape a mock platform gives).
    struct FakeWindow;

    impl raw_window_handle::HasWindowHandle for FakeWindow {
        fn window_handle(
            &self,
        ) -> Result<raw_window_handle::WindowHandle<'_>, raw_window_handle::HandleError> {
            Err(raw_window_handle::HandleError::Unavailable)
        }
    }

    impl raw_window_handle::HasDisplayHandle for FakeWindow {
        fn display_handle(
            &self,
        ) -> Result<raw_window_handle::DisplayHandle<'_>, raw_window_handle::HandleError> {
            Err(raw_window_handle::HandleError::Unavailable)
        }
    }

    #[test]
    fn the_owner_slot_reaches_the_backend_at_request_time() {
        use super::DialogOwner;
        use raw_window_handle::{HandleError, HasWindowHandle};
        use std::cell::RefCell;
        use std::rc::Rc;

        /// Records whether each request had an owner.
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
        }

        let seen = Rc::new(RefCell::new(Vec::new()));
        let mut dialogs = NativeDialogs::with_backend(OwnerFake {
            seen: Rc::clone(&seen),
        });
        let slot = dialogs.owner_slot();
        let request = DialogRequest::from(OpenFile::new("Open"));

        dialogs.request(&request).unwrap();
        // The platform fills the slot after the handle exists (M232).
        let owner = DialogOwner::new(FakeWindow);
        assert!(matches!(
            owner.window_handle(),
            Err(HandleError::Unavailable)
        ));
        *slot.borrow_mut() = Some(owner);
        dialogs.request(&request).unwrap();

        assert_eq!(*seen.borrow(), vec![false, true]);
    }
}
