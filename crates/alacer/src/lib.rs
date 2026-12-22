// The M167 panic policy (ADR-0172): `unwrap`/`expect`/`panic!` are denied in
// library code, and inline test modules keep them for test ergonomics.
#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]

//! # Alacer
//!
//! A retained-mode Rust UI framework in which reactivity, layout, paint, and
//! accessibility consume **one shared invalidation currency** — the `Change`
//! masks of [`alacer_core::mask`] (axiom A1). This facade crate is the public
//! API surface (ADR-9): prelude, re-exports, docs.
//!
//! ```no_run
//! use alacer::prelude::*;
//!
//! let flux = Flux::new();
//! let count = flux.signal(0_i32);
//! let binding = RenderBinding::new("Clicked 0 times".to_string());
//!
//! let mut pipeline = alacer::pipeline_default();
//! let root = pipeline.mount_root(alacer_widgets::Column::new().gap(8.0).boxed());
//! let label = pipeline.add_child(
//!     root,
//!     Box::new(alacer_widgets::Label::bound(binding.clone())) as Box<dyn alacer_core::Widget>,
//! );
//! pipeline.flux_mut().bind_value(
//!     count,
//!     label,
//!     &binding,
//!     Change::LAYOUT.union(Change::PAINT),
//!     |n: &i32| format!("Clicked {n} times"),
//! );
//! ```
//!
//! The shipped surface (ADR-9): the prelude and the re-exports over the
//! eleven crates — the widget vocabulary and the M6 canons, the editing
//! contract's editor (selection, pointer, word, clipboard, and history
//! tiers), the value tier's two halves, the availability tier the
//! actionable controls answer, the focus walk the keyboard's Tab fallback
//! and the app's code ride (tree-order and directional, unscoped and
//! scoped, ADR-0030/ADR-0031/ADR-0032), the frame's ledger the scene
//! journal reports, the runtime theme seam the paint roles borrow
//! (ADR-0079), the OS setting seam the dark-mode fact rides (ADR-0080),
//! the two render backends, the Causality inspector, the headless
//! testing harness, and the examples catalog that demonstrates each
//! seam.

#![doc = include_str!("../../../README.md")]

pub use alacer_a11y as a11y;
pub use alacer_core as core;
pub use alacer_inspect as inspect;
pub use alacer_layout as layout;
pub use alacer_macro::rsx;
// The `Widget` derive rides the same module as the `rsx!` compiler (the
// macro crate), beside the trait it implements — the serde pattern: one
// name, two namespaces. The trait is the type-namespace import the core
// prelude below brings; the derive is the macro-namespace import here.
pub use alacer_macro::Widget;
pub use alacer_platform as platform;
pub use alacer_platform::{AppBuilder, WindowConfig};
pub use alacer_render as render;
pub use alacer_testing as testing;
pub use alacer_text as text;
pub use alacer_view as view;
pub use alacer_widgets as widgets;

// The root vocabulary is written out, never globbed from another crate's
// prelude (M183, ADR-0196). Two names are the facade's own API: the pipeline
// type its functions speak, and the `Widget` trait beside the derive above.
pub use alacer_core::prelude::{PassPipeline, Widget};

// The rest of the old `alacer_core::prelude::*` root glob stays reachable for
// one minor, deprecated: the same names are in `alacer::prelude` (the curated
// door) or under `alacer::core`. Every removal from a public re-export is a
// breaking change, so the retirement is a deprecation first (ADR-0196).
#[deprecated(
    since = "0.17.0",
    note = "import from `alacer::prelude` or `alacer::core`: the facade root's core-prelude re-exports retire at the next minor (M183, ADR-0196)"
)]
pub use alacer_core::prelude::{
    ActionRecord, Arena, BringIntoViewAsk, CanonComposer, CanonPalette, CanonSettings, Change,
    Chord, ClipboardRecord, Color, CrossAxisAlignment, CursorRecord, CursorStyle, Damage, Display,
    EventPhase, EventResponse, FactShape, Flux, GestureRecord, HorizontalScrollFact, ImeEvent,
    InspectEvent, InspectObserver, InvalidKind, Key, KeyEditOutcome, KeyEditRecord, KeyEditRefusal,
    KeyEvent, KeyRecord, KeyState, Keymap, KeymapConsult, KeymapSeam, KioskComposer, LabelSource,
    MainAxisAlignment, ManualClock, Modifiers, MonotonicClock, MouseButton, NodeId, Palette,
    PassKind, Point, PointerEvent, Politeness, PreeditRecord, Rect, RenderBinding, Role,
    ScrollAxisLanding, ScrollOrientation, ScrollRecord, ScrollUnit, SettingComposer, SettingRecord,
    SettingSeam, ShapedComposer, Size, Style, TRAIL_RING_CAP, TableSlot, Tee, TextSelection,
    TextWriteRecord, ThemeRecord, ThemeSeam, TimeSeam, ToggleState, TrailLog, ValueRecord, Vector,
    WidgetMut, announce,
};

/// The hot-reload runtime (§13.2, ADR-7): the view generation contract
/// wrapped in `subsecond::call` (feature `hot-reload`) plus the patch
/// channel the loop answers with one scoped re-render.
pub mod hot;

/// The async bridge (M272, ADR-0235): the executor-independent spawn and
/// the flux signal helpers, re-exported from core.
pub mod task;

/// The public prelude: one import for the view-and-widget vocabulary.
///
/// The list is explicit and curated (M183, ADR-0196) - never a glob over
/// another crate's prelude, so a name is in scope here only because this
/// module writes it:
///
/// - the `rsx!` compiler and the `Widget` contract, trait and derive: a view
///   and a widget are declared with nothing else;
/// - the semantic, accessibility and view words a widget answers (`Role`,
///   `A11yAction`, `LabelSource`), the view handle (`ViewNode`), and an event
///   handler's result (`EventResponse`);
/// - the common input words (events, keys, pointer, modifiers, IME, scroll)
///   beside the geometry, colour and invalidation words a handler spells;
/// - the reactive surface an app binds with (`Flux`, `FluxRwSignal`,
///   `RenderBinding`).
///
/// It deliberately carries no pipeline type (`PassPipeline` is
/// [`crate::pipeline_default`]'s return, reachable at `alacer::PassPipeline`
/// and `alacer::core::passes`), no widget canon (`alacer::widgets`), no
/// testing harness (`alacer::testing`), no theme, settings or time seams, and
/// no inspect records: those are import-on-demand tiers, not what a view and
/// a widget need in scope. `alacer_core::prelude` is a separate, wider list -
/// this is the curated app door, not a mirror of it.
pub mod prelude {
    pub use crate::rsx;
    pub use alacer_core::color::Color;
    pub use alacer_core::events::{
        EventPhase, ImeEvent, Key, KeyEvent, KeyState, Modifiers, MouseButton, PointerEvent,
    };
    pub use alacer_core::flux::{Flux, FluxRwSignal, RenderBinding};
    pub use alacer_core::geom::{Point, Rect, Size, Vector};
    pub use alacer_core::mask::Change;
    pub use alacer_core::widget::{
        A11yAction, EventResponse, LabelSource, Role, ScrollOrientation, ScrollUnit, Widget,
    };
    // The derive beside the trait it implements: one `#[derive(Widget)]`
    // away from the hand-written pair (§11.1, ADR-0096).
    pub use alacer_macro::Widget;
    pub use alacer_view::ViewNode;
}

use std::rc::Rc;
use std::sync::Arc;

/// Assembles the default pipeline: persistent-Taffy layout over the
/// thread-local text measurer, the scene journal, and the lazy AccessKit
/// sink (the adapter builds on first read, ADR-0216).
///
/// The facade is an assembly site: it installs this thread's text seam so
/// widgets (core-only dependencies) can shape and measure text (ADR-9).
#[must_use]
pub fn pipeline_default() -> PassPipeline {
    pipeline_with_flux(alacer_core::Flux::new())
}

/// Assembles the default pipeline over `flux` instead of a fresh one
/// (M213, ADR-0258): the multi-window door. Two pipelines assembled from
/// [`Flux::fork`](alacer_core::Flux::fork) of one root share the signal
/// graph, so a write in either window reruns both windows' effects, while
/// each pipeline keeps its own arena, focus, a11y sink, and damage.
///
/// ```no_run
/// use alacer::prelude::Flux;
///
/// let flux = Flux::new();
/// let count = flux.signal(0_i32);
/// let left = alacer::pipeline_with_flux(flux.fork());
/// let right = alacer::pipeline_with_flux(flux.fork());
/// # let _ = (count, left, right);
/// ```
#[must_use]
pub fn pipeline_with_flux(flux: alacer_core::Flux) -> PassPipeline {
    alacer_core::text_seam::install(Rc::new(alacer_text::ThreadLocalTextSeam));
    // The localization seam's plural rules ride the adopted ICU core
    // (ADR-0200): core owns the vocabulary, the assembly installs the
    // CLDR-backed implementation widgets format messages through.
    alacer_core::l10n::install_plural_rules(Rc::new(alacer_text::l10n::IcuPluralRules));
    // The numeric half of the same seam (M246, ADR-0202): the value
    // widgets format their words through ICU's CLDR decimal data for the
    // thread's locale (English until an app sets one).
    alacer_core::l10n::install_decimal_formatting(Rc::new(alacer_text::l10n::IcuDecimalFormatting));
    // The clipboard seam's engine rides the adopted arboard core (ADR-0020):
    // the platform owns the adapter dependency; the assembly installs it so
    // headless pipelines answer the clipboard chords with the same escape
    // semantics the window does (a refused read is an honest None).
    let clipboard = Rc::new(alacer_platform::clipboard::ArboardClipboard::new());
    alacer_core::clipboard::install(clipboard);
    alacer_core::passes::PassPipeline::new(
        flux,
        Box::new(alacer_layout::LayoutHost::new(Arc::new(
            alacer_text::ThreadLocalMeasurer,
        ))),
        Box::new(alacer_render::SceneJournalImpl::new()),
        Box::new(alacer_a11y::AccessKitSink::new()),
    )
}

/// Mounts a [`alacer_view::ViewNode`] tree as the pipeline's root element,
/// using the default M0 element registry (ADR-9: the concrete set registers
/// itself where the widget types live).
///
/// # Panics
///
/// Panics when `view` names an unregistered element.
#[must_use]
pub fn mount_view(
    view: &alacer_view::ViewNode,
    pipeline: &mut alacer_core::passes::PassPipeline,
) -> alacer_view::ViewRoot {
    alacer_view::ViewRoot::mount(view, pipeline, alacer_widgets::default_registry())
}

/// Runs a mounted pipeline in a real window until it closes (M0's "on one
/// window").
///
/// # Errors
///
/// Propagates [`alacer_platform::PlatformError`] from the platform layer.
#[deprecated(
    since = "0.17.0",
    note = "use `AppBuilder` with `WindowConfig` instead: `AppBuilder::new(pipeline).window(config).run()`"
)]
pub fn run_window(
    pipeline: PassPipeline,
    title: &str,
    size: (f32, f32),
    backend: alacer_platform::BackendPreference,
) -> Result<(), alacer_platform::PlatformError> {
    alacer_platform::AppBuilder::new(pipeline)
        .window(
            alacer_platform::WindowConfig::default()
                .with_title(title)
                .with_size(size),
        )
        .backend(backend)
        .run()
}
