//! The error taxonomy (M168, ADR-0179): every seam refusal under one
//! vocabulary.
//!
//! Each seam already named its refusals as data ([`crate::inspect`],
//! [`crate::passes`], [`crate::clipboard`]); what the tree never had was
//! one place that said how the names relate. This module is that place:
//!
//! - **A stable species per variant.** [`species`](Error::species) answers
//!   a dotted, lowercase, machine-readable name (`value.unavailable`,
//!   `frame.present_failed`). The wire tags the inspector streams
//!   ([`name`](AnnounceRefusal::name) and its siblings) stay exactly as they
//!   were; a species is the *qualified* name that is unique across every
//!   seam, so a consumer can key on one string without knowing which enum
//!   produced it.
//! - **One umbrella error.** [`Error`] nests one variant per seam and
//!   forwards each inner refusal's `Display` and `source`, so a door that
//!   wants one error type can return it without erasing which seam refused.
//! - **A machine-checkable list.** Every refusal enum exposes `ALL` (one
//!   value per variant); the exit-criteria suite walks them and proves the
//!   documented taxonomy names exactly the variants that exist.
//!
//! The naming rules and the full species table live in
//! `docs/production/errors.md`.

use crate::clipboard::{ClipboardReadRefusal, ClipboardWriteRefusal};
use crate::inspect::{
    ActionRefusal, AnnounceRefusal, ClipboardRefusal, FrameRefusalSpecies, KeyEditRefusal,
    ScrollRefusal, TextWriteRefusal, ValueRefusal,
};
use crate::passes::{FocusMove, FocusRefusal, LayoutError, ScrollIntoViewRefusal};

/// The seam a species belongs to: the first dotted segment of every
/// species name.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Seam {
    /// The frame tier: the tick's layout stage and the present ladder.
    Frame,
    /// The focus walk.
    Focus,
    /// The scroll tier (including the bring-into-view door).
    Scroll,
    /// The clipboard round trip and its engine refusals.
    Clipboard,
    /// The text-editing tier's write doors.
    TextWrite,
    /// The value tier's AT writes.
    Value,
    /// The activation tier's asks.
    Action,
    /// The announcement tier's speech acts.
    Announce,
    /// The platform's window and present seams.
    Platform,
    /// The view/mount build seam (M273).
    View,
}

impl Seam {
    /// The seam's stable name, the first dotted segment of its species.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Frame => "frame",
            Self::Focus => "focus",
            Self::Scroll => "scroll",
            Self::Clipboard => "clipboard",
            Self::TextWrite => "text_write",
            Self::Value => "value",
            Self::Action => "action",
            Self::Announce => "announce",
            Self::Platform => "platform",
            Self::View => "view",
        }
    }
}

/// The platform refusal vocabulary (M168): the species of
/// [`alacer_platform::PlatformError`](../../alacer_platform/enum.PlatformError.html)
/// mirrored in core so the taxonomy is one document and one vocabulary.
///
/// Core cannot depend on the platform crate (the DAG), so the platform's
/// error keeps its payloads and source chain where they are and maps each
/// variant onto this payload-free mirror. The mapping in
/// `alacer-platform` is an exhaustive `match`, so a new platform variant
/// fails to compile until it is named here.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum PlatformRefusal {
    /// The winit loop failed to start or run.
    #[error("the event loop failed")]
    Loop,
    /// Window creation failed.
    #[error("window creation failed")]
    Window,
    /// The present backend failed at startup.
    #[error("the present backend failed")]
    Backend(BackendRefusal),
    /// The softbuffer path failed at startup.
    #[error("the softbuffer present path failed")]
    Softbuffer,
    /// The requested present path is not part of this build.
    #[error("no present backend compiled for `{requested}`")]
    BackendUnavailable {
        /// The preference that has no compiled backend.
        requested: &'static str,
    },
}

impl PlatformRefusal {
    /// Every variant, one representative value each.
    pub const ALL: &[Self] = &[
        Self::Loop,
        Self::Window,
        Self::Backend(BackendRefusal::NoAdapter),
        Self::Softbuffer,
        Self::BackendUnavailable { requested: "wgpu" },
    ];

    /// The species' stable machine-readable name.
    #[must_use]
    pub const fn species(self) -> &'static str {
        match self {
            Self::Loop => "platform.loop",
            Self::Window => "platform.window",
            Self::Backend(refusal) => refusal.species(),
            Self::Softbuffer => "platform.softbuffer",
            Self::BackendUnavailable { .. } => "platform.backend_unavailable",
        }
    }
}

/// The wgpu backend's refusal vocabulary (M168): the species of
/// `alacer_platform::BackendError`, mirrored in core for the taxonomy.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum BackendRefusal {
    /// No adapter matched the surface.
    #[error("no wgpu adapter matched the surface")]
    NoAdapter,
    /// Surface creation from the raw handle failed.
    #[error("surface creation failed")]
    SurfaceCreation,
    /// Device or queue creation failed.
    #[error("wgpu device creation failed")]
    NoDevice,
    /// A wgpu surface operation failed.
    #[error("a wgpu surface operation failed")]
    Surface,
    /// Headless readback failed.
    #[error("headless readback failed")]
    Readback,
}

impl BackendRefusal {
    /// Every variant, one representative value each.
    pub const ALL: &[Self] = &[
        Self::NoAdapter,
        Self::SurfaceCreation,
        Self::NoDevice,
        Self::Surface,
        Self::Readback,
    ];

    /// The species' stable machine-readable name.
    #[must_use]
    pub const fn species(self) -> &'static str {
        match self {
            Self::NoAdapter => "platform.backend.no_adapter",
            Self::SurfaceCreation => "platform.backend.surface_creation",
            Self::NoDevice => "platform.backend.no_device",
            Self::Surface => "platform.backend.surface",
            Self::Readback => "platform.backend.readback",
        }
    }
}

/// The view/mount build refusal vocabulary (M273, ADR-0204): the failures
/// a view tree can name while it is being mounted or reconciled.
///
/// The infallible [`alacer_view::ViewRoot::mount`] and
/// [`alacer_view::ViewRoot::update`] keep their panicking contract; the
/// `try_*` doors answer this typed refusal instead. It lives in core with
/// the rest of the taxonomy so the umbrella [`Error`] can carry it without
/// inverting the DAG.
///
/// Panics are **not** in this vocabulary: a panic is a bug that aborts the
/// app, never a recoverable boundary answer (see `docs/production/errors.md`).
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum ViewRefusal {
    /// The view named an element no registry entry backs.
    #[error("unknown view element {element:?}")]
    UnknownElement {
        /// The unregistered element name.
        element: String,
    },
    /// An update asked the mounted root to change its element type.
    #[error("the root element is fixed for a mount: mounted {mounted:?}, requested {requested:?}")]
    RootElementChanged {
        /// The element the root was mounted as.
        mounted: String,
        /// The element the update requested.
        requested: String,
    },
    /// A sibling list named the same key twice.
    #[error("duplicate sibling key {key} at positions {first} and {second}")]
    DuplicateKey {
        /// The repeated key.
        key: u64,
        /// The first position the key appears at.
        first: usize,
        /// The second position the key appears at.
        second: usize,
    },
}

impl ViewRefusal {
    /// Every variant, one representative value each.
    pub const ALL: &[Self] = &[
        Self::UnknownElement {
            element: String::new(),
        },
        Self::RootElementChanged {
            mounted: String::new(),
            requested: String::new(),
        },
        Self::DuplicateKey {
            key: 0,
            first: 0,
            second: 1,
        },
    ];

    /// The species' stable machine-readable name.
    #[must_use]
    pub fn species(&self) -> &'static str {
        match self {
            Self::UnknownElement { .. } => "view.unknown_element",
            Self::RootElementChanged { .. } => "view.root_element_changed",
            Self::DuplicateKey { .. } => "view.duplicate_key",
        }
    }
}

/// The umbrella error (M168): one variant per seam, each forwarding the
/// inner refusal's `Display` and `source`.
///
/// It exists so a door that answers one error type can still say *which*
/// seam refused. It never collapses a species: [`Error::species`] returns
/// the inner refusal's qualified name unchanged.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum Error {
    /// The frame tier refused (the tick's layout stage).
    #[error(transparent)]
    Layout(#[from] LayoutError),
    /// The frame tier's present ladder refused.
    #[error(transparent)]
    Frame(#[from] FrameRefusalSpecies),
    /// The focus walk refused.
    #[error(transparent)]
    Focus(#[from] FocusRefusal),
    /// The bring-into-view door refused.
    #[error(transparent)]
    ScrollIntoView(#[from] ScrollIntoViewRefusal),
    /// The scroll tier refused an ask.
    #[error(transparent)]
    Scroll(#[from] ScrollRefusal),
    /// The clipboard round trip refused.
    #[error(transparent)]
    Clipboard(#[from] ClipboardRefusal),
    /// The clipboard engine refused a write.
    #[error(transparent)]
    ClipboardWrite(#[from] ClipboardWriteRefusal),
    /// The clipboard engine refused a read.
    #[error(transparent)]
    ClipboardRead(#[from] ClipboardReadRefusal),
    /// The text-edit door refused a write.
    #[error(transparent)]
    TextWrite(#[from] TextWriteRefusal),
    /// The value tier refused an AT write.
    #[error(transparent)]
    Value(#[from] ValueRefusal),
    /// The activation tier refused an ask.
    #[error(transparent)]
    Action(#[from] ActionRefusal),
    /// The announcement tier refused a speech act.
    #[error(transparent)]
    Announce(#[from] AnnounceRefusal),
    /// The platform refused (the window or present seam).
    #[error(transparent)]
    Platform(#[from] PlatformRefusal),
    /// The view build refused (mount or reconcile, M273).
    #[error(transparent)]
    View(#[from] ViewRefusal),
}

impl Error {
    /// The species' stable machine-readable name, exactly the inner
    /// refusal's.
    #[must_use]
    pub fn species(&self) -> &'static str {
        match self {
            Self::Layout(error) => error.species(),
            Self::Frame(species) => species.species(),
            Self::Focus(refusal) => refusal.species(),
            Self::ScrollIntoView(refusal) => refusal.species(),
            Self::Scroll(refusal) => refusal.species(),
            Self::Clipboard(refusal) => refusal.species(),
            Self::ClipboardWrite(refusal) => refusal.species(),
            Self::ClipboardRead(refusal) => refusal.species(),
            Self::TextWrite(refusal) => refusal.species(),
            Self::Value(refusal) => refusal.species(),
            Self::Action(refusal) => refusal.species(),
            Self::Announce(refusal) => refusal.species(),
            Self::Platform(refusal) => refusal.species(),
            Self::View(refusal) => refusal.species(),
        }
    }
}

impl LayoutError {
    /// The layout seam's one species.
    pub const SPECIES: &'static str = "frame.layout_error";

    /// The species' stable machine-readable name.
    #[must_use]
    pub const fn species(&self) -> &'static str {
        Self::SPECIES
    }
}

impl AnnounceRefusal {
    /// Every variant.
    pub const ALL: &[Self] = &[Self::EmptyText, Self::NoRoot];

    /// The species' stable machine-readable name.
    #[must_use]
    pub const fn species(self) -> &'static str {
        match self {
            Self::EmptyText => "announce.empty_text",
            Self::NoRoot => "announce.no_root",
        }
    }
}

impl ClipboardRefusal {
    /// Every variant.
    pub const ALL: &[Self] = &[Self::NoSelection, Self::EmptyClipboard, Self::WriteRefused];

    /// The species' stable machine-readable name.
    #[must_use]
    pub const fn species(self) -> &'static str {
        match self {
            Self::NoSelection => "clipboard.no_selection",
            Self::EmptyClipboard => "clipboard.empty_clipboard",
            Self::WriteRefused => "clipboard.write_refused",
        }
    }
}

impl ClipboardWriteRefusal {
    /// Every variant.
    pub const ALL: &[Self] = &[
        Self::Unnamed,
        Self::Unsupported,
        Self::Occupied,
        Self::Conversion,
        Self::OsError,
    ];

    /// The species' stable machine-readable name.
    #[must_use]
    pub const fn species(self) -> &'static str {
        match self {
            Self::Unnamed => "clipboard.write.unnamed",
            Self::Unsupported => "clipboard.write.unsupported",
            Self::Occupied => "clipboard.write.occupied",
            Self::Conversion => "clipboard.write.conversion",
            Self::OsError => "clipboard.write.os_error",
        }
    }
}

impl ClipboardReadRefusal {
    /// Every variant.
    pub const ALL: &[Self] = &[
        Self::Unnamed,
        Self::Unsupported,
        Self::Empty,
        Self::NonText,
        Self::OsError,
    ];

    /// The species' stable machine-readable name.
    #[must_use]
    pub const fn species(self) -> &'static str {
        match self {
            Self::Unnamed => "clipboard.read.unnamed",
            Self::Unsupported => "clipboard.read.unsupported",
            Self::Empty => "clipboard.read.empty",
            Self::NonText => "clipboard.read.non_text",
            Self::OsError => "clipboard.read.os_error",
        }
    }
}

impl ValueRefusal {
    /// Every variant.
    pub const ALL: &[Self] = &[
        Self::Unavailable,
        Self::InvalidPayload,
        Self::NonFiniteValue,
        Self::NoWriteDoor,
    ];

    /// The species' stable machine-readable name.
    #[must_use]
    pub const fn species(self) -> &'static str {
        match self {
            Self::Unavailable => "value.unavailable",
            Self::InvalidPayload => "value.invalid_payload",
            Self::NonFiniteValue => "value.non_finite_value",
            Self::NoWriteDoor => "value.no_write_door",
        }
    }
}

impl ScrollRefusal {
    /// Every variant.
    pub const ALL: &[Self] = &[
        Self::NoScrollableContent,
        Self::NonFiniteAsk,
        Self::NonFiniteContent,
    ];

    /// The species' stable machine-readable name.
    #[must_use]
    pub const fn species(self) -> &'static str {
        match self {
            Self::NoScrollableContent => "scroll.no_scrollable_content",
            Self::NonFiniteAsk => "scroll.non_finite_ask",
            Self::NonFiniteContent => "scroll.non_finite_content",
        }
    }
}

impl TextWriteRefusal {
    /// Every variant.
    pub const ALL: &[Self] = &[Self::Unavailable, Self::ReadOnly];

    /// The species' stable machine-readable name.
    #[must_use]
    pub const fn species(self) -> &'static str {
        match self {
            Self::Unavailable => "text_write.unavailable",
            Self::ReadOnly => "text_write.read_only",
        }
    }
}

impl KeyEditRefusal {
    /// Every variant.
    pub const ALL: &[Self] = &[Self::Unavailable, Self::EmptySelection, Self::ReadOnly];

    /// The species' stable machine-readable name.
    #[must_use]
    pub const fn species(self) -> &'static str {
        match self {
            Self::Unavailable => "key_edit.unavailable",
            Self::EmptySelection => "key_edit.empty_selection",
            Self::ReadOnly => "key_edit.read_only",
        }
    }
}

impl ActionRefusal {
    /// Every variant.
    pub const ALL: &[Self] = &[Self::NoDoor, Self::Unavailable];

    /// The species' stable machine-readable name.
    #[must_use]
    pub const fn species(self) -> &'static str {
        match self {
            Self::NoDoor => "action.no_door",
            Self::Unavailable => "action.unavailable",
        }
    }
}

impl FrameRefusalSpecies {
    /// Every variant.
    pub const ALL: &[Self] = &[
        Self::LayoutRefused,
        Self::RenderFailed,
        Self::PartialRepaintFailed,
        Self::FramebufferLost,
        Self::PresentFailed,
    ];

    /// The species' stable machine-readable name.
    #[must_use]
    pub const fn species(self) -> &'static str {
        match self {
            Self::LayoutRefused => "frame.layout_refused",
            Self::RenderFailed => "frame.render_failed",
            Self::PartialRepaintFailed => "frame.partial_repaint_failed",
            Self::FramebufferLost => "frame.framebuffer_lost",
            Self::PresentFailed => "frame.present_failed",
        }
    }
}

impl FocusRefusal {
    /// Every variant, one representative value each.
    pub const ALL: &[Self] = &[
        Self::NoCandidates,
        Self::DeadScope {
            scope: crate::arena::NodeId::INVALID,
        },
        Self::NoGeometry {
            node: crate::arena::NodeId::INVALID,
        },
        Self::NothingInDirection {
            node: crate::arena::NodeId::INVALID,
            direction: FocusMove::Next,
        },
        Self::AlreadyFocused {
            node: crate::arena::NodeId::INVALID,
        },
    ];

    /// The species' stable machine-readable name.
    #[must_use]
    pub const fn species(self) -> &'static str {
        match self {
            Self::NoCandidates => "focus.no_candidates",
            Self::DeadScope { .. } => "focus.dead_scope",
            Self::NoGeometry { .. } => "focus.no_geometry",
            Self::NothingInDirection { .. } => "focus.nothing_in_direction",
            Self::AlreadyFocused { .. } => "focus.already_focused",
        }
    }
}

impl ScrollIntoViewRefusal {
    /// Every variant.
    pub const ALL: &[Self] = &[
        Self::UnknownNode,
        Self::NotLaidOut,
        Self::NoScrollableAncestor,
        Self::NoScrollDoor,
    ];

    /// The species' stable machine-readable name.
    #[must_use]
    pub const fn species(self) -> &'static str {
        match self {
            Self::UnknownNode => "scroll.into_view_unknown_node",
            Self::NotLaidOut => "scroll.into_view_not_laid_out",
            Self::NoScrollableAncestor => "scroll.into_view_no_scrollable_ancestor",
            Self::NoScrollDoor => "scroll.into_view_no_scroll_door",
        }
    }
}
