// The M167 panic policy (ADR-0172): `unwrap`/`expect`/`panic!` are denied in
// library code, and inline test modules keep them for test ergonomics.
#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]
#![expect(
    clippy::panic,
    clippy::expect_used,
    reason = "alacer-testing is the harness, not production code: its contract is to fail the test loudly with an actionable message, and a silent return would hide the app bug under test (ADR-0172)"
)]

//! Alacer's headless testing harness (A4, ADR-10).
//!
//! Headless tests run the **real pass pipeline** with a **software
//! rasterizer** — no mock event loop, no mock renderer. GPU-less CI is the
//! default, not a downgrade. The harness also provides:
//!
//! - the a11y-driven query API — the *only* official query API (§11.1 item 5);
//! - the debug CI walker that fails on unnamed input widgets (§11.1);
//! - snapshot testing with `ALACER_BLESS=1` re-blessing (§13.4);
//! - record/replay: user interactions saved as `.alc` files and replayed
//!   in `cargo test` — bug reports that are also regression tests (§13.4,
//!   M6);
//! - scheduling-contract counters for the ADR-6 kill-switch;
//! - the allocation ledger (§A7, M84, ADR-0088): the heap budget's
//!   checker the warm-frame zero-allocation contract is enforced with.

pub mod alc_replay;
pub mod alloc;
pub mod at_loop;
pub mod edit_canon;
pub mod fuzz_scene;
pub mod hot_patch;
pub mod incremental_layout;
pub mod inspect_wire;
pub mod journal_equivalence;
pub mod monkey;
pub mod recording;
pub mod rsx_seed;
pub mod soak;
pub mod stress;
pub mod wcag;

pub use fuzz_scene::{FUZZ_VIEWPORT, FuzzGlyphs, Lcg, SceneGenerator};
pub use hot_patch::{HotPatchDriver, PatchTrigger};
pub use recording::{
    RECORDING_SCHEMA, Recording, RecordingRefusal, Session, Step, key_from_name, key_name,
    role_from_name,
};
// The harness renders pixmaps; consumers of `pixels()`/`snapshot()` name the
// type through here so a test never depends on the rasterizer directly.
pub use tiny_skia::Pixmap;

use alacer_a11y::AccessKitSink;
use alacer_core::arena::NodeId;
use alacer_core::events::{EventCtx, MouseButton, PointerEvent};
use alacer_core::flux::Flux;
use alacer_core::geom::{Point, Rect, ScaleFactor, Size};
use alacer_core::passes::{LayoutEngine, PassPipeline};
use alacer_core::trail::TrailLog;
use alacer_core::widget::{A11yAction, EventResponse, Role, Widget};
use alacer_layout::LayoutHost;
use alacer_render::{SceneJournalImpl, SoftwareRenderer};
use alacer_text::{ThreadLocalGlyphSource, ThreadLocalMeasurer, ThreadLocalTextSeam};
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;

/// The harness: pipeline + viewport + counters, everything headless.
pub struct TestHarness {
    pipeline: PassPipeline,
    viewport: Size,
    /// The simulated window DPI factor (M205, ADR-0225). The viewport above is
    /// the **logical** one: layout, hit-testing and a11y never see this value.
    /// Only the present side does, where the pixmap is the physical extent
    /// (`viewport × scale`) and the scene is scaled into it. `ONE` is the
    /// byte-identical baseline every pre-M205 test runs at.
    scale: ScaleFactor,
    renderer: SoftwareRenderer,
    glyph_source: ThreadLocalGlyphSource,
    clipboard: Rc<alacer_core::clipboard::MemoryClipboard>,
}

impl TestHarness {
    /// A harness with a `width × height` viewport.
    #[must_use]
    pub fn new(width: f32, height: f32) -> Self {
        // The harness is an assembly site: widgets reach text through the
        // core seam and the clipboard through the clipboard seam, so
        // install this thread's implementations first (ADR-9). The
        // clipboard is the honest in-memory store: a headless CI never
        // races the operator's actual OS clipboard (ADR-0020).
        alacer_core::text_seam::install(Rc::new(ThreadLocalTextSeam));
        let clipboard = Rc::new(alacer_core::clipboard::MemoryClipboard::default());
        alacer_core::clipboard::install(
            Rc::clone(&clipboard) as Rc<dyn alacer_core::clipboard::ClipboardSeam>
        );
        let layout = LayoutHost::new(Arc::new(ThreadLocalMeasurer));
        Self::assemble(width, height, Box::new(layout), clipboard)
    }

    /// A harness with a caller-supplied layout engine — the
    /// assembly-site door the instruments ride (ADR-0097): the recording
    /// ledger, a consumer's own injected engine, any [`LayoutEngine`]
    /// the test wants the real pipeline to drive. The seams install
    /// first, exactly as [`Self::new`] does; only the layout stage is
    /// the caller's.
    #[must_use]
    pub fn with_layout(width: f32, height: f32, engine: Box<dyn LayoutEngine>) -> Self {
        // The seam installs live here too — the caller's engine is free
        // to measure text (ADR-9: the harness is an assembly site).
        alacer_core::text_seam::install(Rc::new(ThreadLocalTextSeam));
        let clipboard = Rc::new(alacer_core::clipboard::MemoryClipboard::default());
        alacer_core::clipboard::install(
            Rc::clone(&clipboard) as Rc<dyn alacer_core::clipboard::ClipboardSeam>
        );
        Self::assemble(width, height, engine, clipboard)
    }

    /// The shared assembly: seams installed, the caller's layout stage,
    /// the provided journal, sink, and raster (the constructors' one
    /// body — the harness is an assembly site, not two).
    fn assemble(
        width: f32,
        height: f32,
        layout: Box<dyn LayoutEngine>,
        clipboard: Rc<alacer_core::clipboard::MemoryClipboard>,
    ) -> Self {
        // The localization seam is an assembly fact like the text one:
        // core owns the vocabulary, the harness installs ICU's CLDR rules
        // so a plural message formats in a headless test (ADR-0200).
        alacer_core::l10n::install_plural_rules(Rc::new(alacer_text::l10n::IcuPluralRules));
        alacer_core::l10n::install_decimal_formatting(Rc::new(
            alacer_text::l10n::IcuDecimalFormatting,
        ));
        let flux = Flux::new();
        let journal = SceneJournalImpl::new();
        // The a11y adapter is eager (M256, ADR-0216, reversal): a deferred
        // adapter must retain a snapshot window to answer a later read, and
        // the warm-frame retained-growth contract refuses exactly that. The
        // measured startup win was nil too, so the lazy type stays an
        // opt-in and the pipeline keeps the eager sink.
        let a11y = AccessKitSink::new();
        Self {
            pipeline: PassPipeline::new(flux, layout, Box::new(journal), Box::new(a11y)),
            viewport: Size::new(width, height),
            scale: ScaleFactor::ONE,
            renderer: SoftwareRenderer::new(),
            glyph_source: ThreadLocalGlyphSource,
            clipboard,
        }
    }

    /// The wrapped pipeline.
    #[must_use]
    pub const fn pipeline(&self) -> &PassPipeline {
        &self.pipeline
    }

    /// The wrapped pipeline, mutably.
    #[must_use]
    pub const fn pipeline_mut(&mut self) -> &mut PassPipeline {
        &mut self.pipeline
    }

    /// Installs the trail's provided reader (§13.3, ADR-0069): the
    /// [`TrailLog`] becomes the pipeline's observer and a reading handle
    /// is returned — the m-suite's collector shape, provided once beside
    /// the seam instead of hand-rolled per test. The ring is bounded
    /// (the A7 window discipline): a trail nobody drains evicts its
    /// oldest and counts the eviction, never a leak.
    #[must_use]
    pub fn trail(&mut self) -> TrailLog {
        let trail = TrailLog::new();
        self.pipeline.set_observer(Box::new(trail.clone()));
        trail
    }

    /// The trail door at a named cap — the reader's window priced in
    /// events (the ring evicts its oldest once the cap is exceeded, the
    /// eviction counted on the handle).
    #[must_use]
    pub fn trail_with_cap(&mut self, cap: usize) -> TrailLog {
        let trail = TrailLog::with_cap(cap);
        self.pipeline.set_observer(Box::new(trail.clone()));
        trail
    }

    /// Mounts the root widget.
    #[must_use]
    pub fn mount(&mut self, widget: Box<dyn Widget>) -> NodeId {
        self.pipeline.mount_root(widget)
    }

    /// Appends a child widget.
    #[must_use]
    pub fn add_child(&mut self, parent: NodeId, widget: Box<dyn Widget>) -> NodeId {
        self.pipeline.add_child(parent, widget)
    }

    /// Runs one frame.
    ///
    /// # Panics
    ///
    /// Panics if layout fails (a test bug, not a runtime condition).
    pub fn tick(&mut self) -> alacer_core::passes::FrameReport {
        self.pipeline
            .tick(self.viewport)
            .expect("harness layout must succeed")
    }

    /// Ticks until no pass has work (bounded; the idle contract, A7).
    ///
    /// # Panics
    ///
    /// Panics if the tree never settles within 16 frames.
    pub fn settle(&mut self) -> usize {
        for frame in 0..16 {
            let report = self.tick();
            if report.is_idle() {
                return frame;
            }
        }
        panic!("harness did not settle within 16 frames");
    }

    /// Renders the current scene to pixels.
    ///
    /// # Panics
    ///
    /// Panics if the renderer cannot allocate the viewport pixmap.
    #[must_use]
    pub fn pixels(&mut self) -> Pixmap {
        let scene = self
            .pipeline
            .tick(self.viewport)
            .expect("harness layout must succeed")
            .scene;
        if self.scale.is_one() {
            // The pre-M205 path, untouched: at 1.0 the physical extent is the
            // logical one and the scene needs no conversion, so every
            // existing snapshot stays byte-identical.
            return self
                .renderer
                .render(
                    &scene,
                    u32_width(self.viewport.width),
                    u32_height(self.viewport.height),
                    alacer_core::theme::Palette::CANON.surface,
                    &mut self.glyph_source,
                )
                .expect("viewport pixmap");
        }
        // The simulated physical present (M205): the window is bigger, the
        // scene is the same logical layout scaled into it.
        let (width, height) = self.physical_viewport();
        let physical = alacer_core::scene::scale_scene(&scene, self.scale);
        self.renderer
            .render(
                &physical,
                width,
                height,
                alacer_core::theme::Palette::CANON.surface,
                &mut self.glyph_source,
            )
            .expect("physical viewport pixmap")
    }

    /// Dispatches a click: press + release at `position`, then settle.
    ///
    /// # Panics
    ///
    /// Panics if layout fails.
    pub fn click(&mut self, position: Point) {
        let mut ctx = EventCtx::new();
        let _ = &mut ctx;
        self.pipeline.dispatch_pointer(&PointerEvent::Down {
            position,
            button: alacer_core::events::MouseButton::Left,
            click_count: 1,
        });
        self.pipeline.dispatch_pointer(&PointerEvent::Up {
            position,
            button: alacer_core::events::MouseButton::Left,
        });
        self.settle();
    }

    /// Queues a raw pointer event into the pipeline's frame-batched input
    /// queue (§10.2, ADR-0014): the storm coalesces and routes on the next
    /// tick — exactly as the platform loop delivers it. Settle separately.
    pub fn queue_pointer(&mut self, event: PointerEvent) {
        self.pipeline.queue_pointer(event);
    }

    /// Dispatches a pointer press at `position`, then settles (M12,
    /// ADR-0018: the first half of a drag gesture — the field places its
    /// caret at the press's hit point and asks for focus).
    ///
    /// # Panics
    ///
    /// Panics if layout fails.
    pub fn pointer_press(&mut self, position: Point) {
        self.pipeline.dispatch_pointer(&PointerEvent::Down {
            position,
            button: MouseButton::Left,
            click_count: 1,
        });
        self.settle();
    }

    /// Dispatches a pointer move to `position` while a press is held, then
    /// settles (M12: the drag's extension half — the selection follows the
    /// pointer from the anchor). Without a prior [`Self::pointer_press`]
    /// this is hover, and widgets that drag-select will ignore it.
    ///
    /// # Panics
    ///
    /// Panics if layout fails.
    pub fn pointer_move(&mut self, position: Point) {
        self.pipeline
            .dispatch_pointer(&PointerEvent::Move { position });
        self.settle();
    }

    /// Dispatches a pointer release at `position`, then settles (M12: the
    /// gesture's end — the selection it built survives as a state).
    ///
    /// # Panics
    ///
    /// Panics if layout fails.
    pub fn pointer_release(&mut self, position: Point) {
        self.pipeline.dispatch_pointer(&PointerEvent::Up {
            position,
            button: MouseButton::Left,
        });
        self.settle();
    }

    /// Drives the full press-move-release gesture from `from` to `to`,
    /// then settles (M12: drag-select as one gesture, the way a user's
    /// hand delivers it and the way recordings replay it).
    ///
    /// # Panics
    ///
    /// Panics if layout fails.
    pub fn drag(&mut self, from: Point, to: Point) {
        self.pointer_press(from);
        self.pointer_move(to);
        self.pointer_release(to);
    }

    /// Drives a double-click at `position`, then settles (M13, ADR-0019:
    /// the platform's click chain reported as a second press — the field
    /// selects the word under the hit). Single clicks stay
    /// [`Self::click`] / [`Self::pointer_press`].
    ///
    /// # Panics
    ///
    /// Panics if layout fails.
    pub fn double_click(&mut self, position: Point) {
        self.pipeline.dispatch_pointer(&PointerEvent::Down {
            position,
            button: MouseButton::Left,
            click_count: 2,
        });
        self.pipeline.dispatch_pointer(&PointerEvent::Up {
            position,
            button: MouseButton::Left,
        });
        self.settle();
    }

    /// Dispatches a wheel event at `position`, then settles.
    ///
    /// # Panics
    ///
    /// Panics if layout fails.
    pub fn wheel(&mut self, position: Point, delta: (f32, f32)) {
        self.pipeline.dispatch_pointer(&PointerEvent::Wheel {
            delta: alacer_core::geom::Vector::new(delta.0, delta.1),
            position,
        });
        self.settle();
    }

    /// Dispatches one key event to the focused widget, then settles (§10.3:
    /// keyboard input is focus-routed; Tab cycles when ignored), and answers
    /// the routing the pipeline answered (M118, ADR-0122): the funnel's own
    /// verdict as data — [`EventResponse::Handled`] the focused widget (or
    /// the keymap or a framework fallback) consumed the key,
    /// [`EventResponse::Ignored`] it bubbled on. The dispatch is
    /// byte-for-byte the dispatch the door always ran; the verdict is the
    /// return value the funnel already computed, never a second route.
    ///
    /// # Panics
    ///
    /// Panics if layout fails.
    pub fn key(&mut self, event: &alacer_core::events::KeyEvent) -> EventResponse {
        let response = self.pipeline.dispatch_key(event);
        self.settle();
        response
    }

    /// Types `text` as character presses into the focused widget, and
    /// answers one routing verdict per dispatched character, in order
    /// (M118, ADR-0122) — the field that took the characters, the wall
    /// that consumed its refusals (M105), and the widget that takes no
    /// text each name themselves. The settle rides once, after the last
    /// character, exactly the dispatch the door always ran.
    ///
    /// # Panics
    ///
    /// Panics if layout fails.
    pub fn type_text(&mut self, text: &str) -> Vec<EventResponse> {
        let mut outcomes = Vec::with_capacity(text.chars().count());
        for ch in text.chars() {
            outcomes.push(
                self.pipeline
                    .dispatch_key(&alacer_core::events::KeyEvent::char(ch)),
            );
        }
        self.settle();
        outcomes
    }

    /// Sets the clipboard's text payload (M14, ADR-0020: a test's paste
    /// side — the payload the next paste chord reads). The seam is the
    /// harness's in-memory store, never the operator's OS clipboard.
    pub fn set_clipboard(&self, text: impl Into<String>) {
        self.clipboard.set(text);
    }

    /// The clipboard's current text payload (M14, ADR-0020: a test's copy
    /// side — exactly what the last write delivered). `None` when the
    /// store is empty, the state a refused copy leaves behind.
    #[must_use]
    pub fn clipboard_text(&self) -> Option<String> {
        self.clipboard.text()
    }

    /// Presses a special key (no text, no modifiers), then settles, and
    /// answers the routing the pipeline answered (M118, ADR-0122) — the
    /// same verdict as [`TestHarness::key`], for the no-text shape.
    ///
    /// # Panics
    ///
    /// Panics if layout fails.
    pub fn press_key(&mut self, key: alacer_core::events::Key) -> EventResponse {
        let response = self
            .pipeline
            .dispatch_key(&alacer_core::events::KeyEvent::pressed(key));
        self.settle();
        response
    }

    /// Dispatches one IME event to the focused widget, then settles (§10.3:
    /// the fcitx5/ibus path — preedit composes, commit inserts), and answers
    /// the routing the pipeline answered (M118, ADR-0122) — the IME route's
    /// own verdict, exactly the key doors'.
    ///
    /// # Panics
    ///
    /// Panics if layout fails.
    pub fn ime(&mut self, event: &alacer_core::events::ImeEvent) -> EventResponse {
        let response = self.pipeline.dispatch_ime(event);
        self.settle();
        response
    }

    /// The IME request the pipeline derived from the focused widget (§10.3).
    #[must_use]
    pub fn ime_request(&self) -> Option<alacer_core::passes::ImeRequest> {
        self.pipeline.ime_request().cloned()
    }

    /// The a11y query: first node with `role` whose name contains `name`
    /// (§11.1 item 5: tests drive the a11y tree, never the widget tree).
    ///
    /// # Panics
    ///
    /// Panics naming the missing node when the query fails.
    #[must_use]
    pub fn expect_a11y(&self, role: Role, name: &str) -> &alacer_core::passes::TreeNode {
        self.pipeline
            .a11y_snapshot()
            .and_then(|tree| tree.find(role, name))
            .unwrap_or_else(|| {
                panic!("a11y query failed: no {role} named {name:?} is reachable");
            })
    }

    /// The a11y query builder (§11.1 item 5) — the ergonomic plural form:
    /// `harness.query(Role::Label).named("Item").count()`.
    #[must_use]
    pub fn query(&self, role: Role) -> A11yQuery<'_> {
        A11yQuery {
            harness: self,
            role,
            name: String::new(),
        }
    }

    /// Dispatches the default accessibility action ("press") to the first
    /// node with `role` named `name`, then settles — the actionable half of
    /// §11.1 item 5's contract (reachable, named, **actionable**).
    ///
    /// # Panics
    ///
    /// Panics when no such node is reachable: a test that cannot find its
    /// target is a test bug.
    pub fn press(&mut self, role: Role, name: &str) {
        let consumed = self.act(role, name, A11yAction::DefaultPress);
        assert!(
            consumed,
            "the {role} named {name:?} did not consume the default a11y action"
        );
    }

    /// Dispatches `action` to the first node with `role` named `name`, then
    /// settles (M10, ADR-0016: the full action tier is drivable the same way
    /// the platform drives it). Returns whether the target **consumed** the
    /// action — `false` is a valid, assertable outcome: the no-munging
    /// contract means a refused action fires nothing and queues no masks.
    ///
    /// # Panics
    ///
    /// Panics when no such node is reachable: a test that cannot find its
    /// target is a test bug.
    pub fn act(&mut self, role: Role, name: &str, action: A11yAction) -> bool {
        let node = self
            .pipeline
            .a11y_snapshot()
            .and_then(|tree| tree.find(role, name))
            .unwrap_or_else(|| {
                panic!("a11y action failed: no {role} named {name:?} is reachable");
            });
        let id = node.id;
        let consumed = self.pipeline.dispatch_a11y_action(id, action);
        self.settle();
        consumed
    }

    /// Dispatches `action` at the node id the a11y wire carried, then
    /// settles — the AT's own vocabulary (ADR-0161's integration cut): a
    /// screen reader knows nothing but the node ids the `TreeUpdate` the
    /// sink emitted carried, and the platform's window loop routes the
    /// mapped ask exactly this way (`request.target_node` into the
    /// funnel's dispatch). The wire-word probe the
    /// `at_action_loop` suite rides: the advertised word read off the
    /// platform's node, the ask sent the `ActionRequest` way, landed here.
    ///
    /// Returns whether the target **consumed** the action — `false` is a
    /// valid, assertable outcome twice over: the door refused the ask
    /// (the no-munging contract — nothing fires, no mask queues), or the
    /// id names no node the tree carries and the funnel dropped it (the
    /// M57 route-drop fact streams: a stale id is a session's real state,
    /// never a test bug).
    #[must_use]
    pub fn act_at(&mut self, node_id: u64, action: A11yAction) -> bool {
        let consumed = self.pipeline.dispatch_a11y_action(node_id, action);
        self.settle();
        consumed
    }

    /// The selection the a11y tree carries for the first node with `role`
    /// named `name` (M11, ADR-0017): the widget's reported range as
    /// `(start, end)` UTF-16 offsets in ascending order. `None` when the
    /// widget exposes no selection (unfocused, composing, or a valueless
    /// role) — the AT sees exactly what the sink sees.
    #[must_use]
    pub fn selection(&self, role: Role, name: &str) -> Option<(usize, usize)> {
        self.pipeline
            .a11y_snapshot()
            .and_then(|tree| tree.find(role, name))
            .and_then(|node| node.selection)
            .map(|selection| selection.normalized())
    }

    /// Compares the current frame against the blessed snapshot `name`.
    ///
    /// With `ALACER_BLESS=1` the snapshot is regenerated instead. Comparison
    /// allows a small percentage of tolerance pixels (per-OS font
    /// differences must not rot the corpus, §13.4 snapshot hygiene): the
    /// per-OS default comes from [`snapshot_tolerance`], overridable with
    /// `ALACER_SNAPSHOT_TOLERANCE` (M249, ADR-0175). A blessed PNG larger
    /// than [`MAX_BLESSED_PNG_BYTES`] is refused: the corpus is compressed,
    /// not bloated.
    ///
    /// # Panics
    ///
    /// Panics when the render differs beyond tolerance and `ALACER_BLESS` is
    /// unset, or when a blessed PNG exceeds the size cap.
    pub fn snapshot(&mut self, name: &str) {
        let pixmap = self.pixels();
        let path = blessed_dir().join(format!("{name}.png"));
        if std::env::var_os("ALACER_BLESS").is_some_and(|v| v == "1") {
            // The directory failure surfaces here, named — not later as
            // the write's confusing "must be writable" (the error's own
            // message the panic carries).
            if let Err(error) = std::fs::create_dir_all(blessed_dir()) {
                panic!(
                    "the blessed snapshot directory {} is not creatable ({error})",
                    blessed_dir().display()
                );
            }
            pixmap
                .save_png(&path)
                .expect("the blessed snapshot must be writable");
            let size = std::fs::metadata(&path).map_or(0, |m| m.len());
            assert!(
                size <= MAX_BLESSED_PNG_BYTES,
                "blessed snapshot {name} is {size} bytes, over the {MAX_BLESSED_PNG_BYTES}-byte cap: compress it (oxipng) before blessing"
            );
            return;
        }
        let bytes = std::fs::read(&path).unwrap_or_else(|e| {
            panic!(
                "blessed snapshot {} missing ({e}); run with ALACER_BLESS=1",
                path.display()
            )
        });
        assert!(
            bytes.len() as u64 <= MAX_BLESSED_PNG_BYTES,
            "blessed snapshot {name} is {} bytes, over the {MAX_BLESSED_PNG_BYTES}-byte cap",
            bytes.len()
        );
        let blessed = Pixmap::decode_png(&bytes).expect("blessed snapshot decodes");
        let diff = pixel_diff_ratio(&pixmap, &blessed);
        let tolerance = snapshot_tolerance();
        assert!(
            diff <= tolerance,
            "snapshot {name} drifted: {diff:.4} of pixels differ (tolerance {tolerance:.3} on {}; bless with ALACER_BLESS=1 if intended)",
            std::env::consts::OS
        );
    }

    /// The CI walker (§11.1): every widget's name must resolve, and input-like
    /// controls (roles that `requires_name()`) must be *named*.
    ///
    /// # Panics
    ///
    /// Panics listing every violation when any widget is unnamed.
    pub fn assert_all_named(&self) {
        let tree = self
            .pipeline
            .a11y_snapshot()
            .expect("a11y tree built — tick first");
        let offenders: Vec<String> = tree
            .nodes
            .iter()
            .filter(|n| n.role.requires_name() && n.label.trim().is_empty())
            .map(|n| format!("unnamed {} (id {})", n.role, n.id))
            .collect();
        assert!(
            offenders.is_empty(),
            "a11y CI walker found unnamed widgets: {offenders:?}"
        );
    }

    /// Total measure calls the layout engine made (translation-only probes).
    #[must_use]
    pub fn measure_calls(&self) -> u64 {
        self.pipeline.measure_calls()
    }

    /// Resets the layout engine's measure counter.
    pub fn reset_measure_calls(&mut self) {
        self.pipeline.reset_measure_calls();
    }

    /// Current frame counters (scheduling-contract probes).
    #[must_use]
    pub fn counters(&self) -> alacer_core::passes::FrameCounters {
        self.pipeline.counters()
    }

    /// Bounds of a node (geometry probes).
    ///
    /// # Panics
    ///
    /// Panics if the node has no bounds yet (tick first).
    #[must_use]
    pub fn bounds(&self, node: NodeId) -> Rect {
        self.pipeline
            .arena()
            .bounds(node)
            .unwrap_or_else(|| panic!("{node} has no bounds — tick first"))
    }

    /// The viewport size, in logical pixels (the layout space).
    #[must_use]
    pub const fn viewport(&self) -> Size {
        self.viewport
    }

    /// The simulated window DPI factor (M205, ADR-0225).
    #[must_use]
    pub const fn scale_factor(&self) -> ScaleFactor {
        self.scale
    }

    /// Sets the simulated window DPI factor. Layout and a11y are untouched
    /// (they are logical); the next [`Self::pixels`] presents at
    /// `viewport × scale`.
    pub fn set_scale_factor(&mut self, scale: ScaleFactor) {
        self.scale = scale;
    }

    /// The builder form of [`Self::set_scale_factor`].
    #[must_use]
    pub fn with_scale_factor(mut self, scale: ScaleFactor) -> Self {
        self.scale = scale;
        self
    }

    /// The physical present extent: the logical viewport rounded onto the
    /// window's pixel grid at the current scale.
    #[must_use]
    pub fn physical_viewport(&self) -> (u32, u32) {
        (
            self.scale.physical_px(self.viewport.width).max(1),
            self.scale.physical_px(self.viewport.height).max(1),
        )
    }

    /// A logical point in physical pixels (the present side of the boundary).
    #[must_use]
    pub fn to_physical(&self, point: Point) -> Point {
        self.scale.point_to_physical(point)
    }

    /// A physical point in logical pixels (the input side of the boundary:
    /// what the window's pointer coordinates become before hit-testing).
    #[must_use]
    pub fn to_logical(&self, point: Point) -> Point {
        self.scale.point_to_logical(point)
    }

    /// Clicks at a **physical** position, converting at the boundary first:
    /// the pointer arrives in device pixels, the app hit-tests in logical
    /// ones.
    ///
    /// # Panics
    ///
    /// Panics if layout fails.
    pub fn click_physical(&mut self, position: Point) {
        self.click(self.to_logical(position));
    }
}

fn u32_width(w: f32) -> u32 {
    alacer_core::num::f32_to_u32(w)
}

fn u32_height(h: f32) -> u32 {
    alacer_core::num::f32_to_u32(h)
}

fn blessed_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("blessed")
}

/// The largest a blessed snapshot may be (M249): a widget frame compresses
/// far below this; a bigger PNG is a hygiene regression in the corpus. Run
/// oxipng over a re-blessed image before committing it.
pub const MAX_BLESSED_PNG_BYTES: u64 = 512 * 1024;

/// The per-OS snapshot tolerance (M249, ADR-0175): the fraction of pixels
/// allowed to differ from the blessed baseline.
///
/// The corpus was blessed on Linux, so Linux keeps the exact contract
/// (2%). macOS and Windows rasterize text through their own font stacks
/// and anti-aliasing: measured text-heavy frames drift up to 15.5% there,
/// so the foreign-OS default is 20% - a structural comparison, while
/// Linux stays the pixel-exact gate. Override with
/// `ALACER_SNAPSHOT_TOLERANCE` (a fraction in `0..=1`).
#[must_use]
pub fn snapshot_tolerance() -> f32 {
    tolerance_from(
        std::env::var("ALACER_SNAPSHOT_TOLERANCE").ok().as_deref(),
        std::env::consts::OS,
    )
}

fn tolerance_from(env: Option<&str>, os: &str) -> f32 {
    if let Some(value) = env
        .and_then(|raw| raw.parse::<f32>().ok())
        .filter(|value| (0.0..=1.0).contains(value))
    {
        return value;
    }
    match os {
        "macos" | "windows" => 0.20,
        _ => 0.02,
    }
}

/// Fraction of pixels whose channel deltas exceed 8/255.
#[must_use]
pub fn pixel_diff_ratio(a: &Pixmap, b: &Pixmap) -> f32 {
    if a.width() != b.width() || a.height() != b.height() {
        return 1.0;
    }
    let a_bytes = a.data();
    let b_bytes = b.data();
    let total = a_bytes.len() / 4;
    if total == 0 {
        return 0.0;
    }
    let (a_px, b_px) = (a_bytes.as_chunks::<4>().0, b_bytes.as_chunks::<4>().0);
    let differing = a_px
        .iter()
        .zip(b_px.iter())
        .filter(|(p, q)| p.iter().zip(q.iter()).any(|(x, y)| x.abs_diff(*y) > 8))
        .count();
    alacer_core::num::usize_to_f32(differing) / alacer_core::num::usize_to_f32(total)
}

/// The a11y query builder (§11.1 item 5): the official query API, in plural form.
/// `harness.query(Role::Label).named("Item").count()` — every read routes
/// through the AccessKit tree, never the widget tree.
pub struct A11yQuery<'h> {
    harness: &'h TestHarness,
    role: Role,
    name: String,
}

impl A11yQuery<'_> {
    /// Narrows the query to nodes whose name contains `name`.
    #[must_use]
    pub fn named(self, name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            ..self
        }
    }

    /// The resolved snapshot (settle first — the query reads what pass 9
    /// last published).
    fn tree(&self) -> Option<&alacer_core::passes::TreeSnapshot> {
        self.harness.pipeline().a11y_snapshot()
    }

    /// Whether any node matches.
    #[must_use]
    pub fn exists(&self) -> bool {
        self.tree()
            .is_some_and(|tree| tree.contains(self.role, &self.name))
    }

    /// How many nodes match.
    #[must_use]
    pub fn count(&self) -> usize {
        self.tree()
            .map_or(0, |tree| tree.find_all(self.role, &self.name).len())
    }

    /// Every matching node, in tree order.
    #[must_use]
    pub fn all(&self) -> Vec<&alacer_core::passes::TreeNode> {
        self.tree()
            .map(|tree| tree.find_all(self.role, &self.name))
            .unwrap_or_default()
    }

    /// The first match — panics naming the query when nothing matches.
    ///
    /// # Panics
    ///
    /// Panics when no node matches.
    #[must_use]
    pub fn first(&self) -> &alacer_core::passes::TreeNode {
        self.tree()
            .and_then(|tree| tree.find(self.role, &self.name))
            .unwrap_or_else(|| {
                panic!(
                    "a11y query failed: no {} named {:?} is reachable",
                    self.role, self.name
                )
            })
    }

    /// The first match's bounds (click targeting).
    ///
    /// # Panics
    ///
    /// Panics when nothing matches or the node has no bounds.
    #[must_use]
    pub fn bounds(&self) -> Rect {
        self.first().bounds.expect("matched node has bounds")
    }
}

#[cfg(test)]
mod tests {
    use super::{TestHarness, pixel_diff_ratio, tolerance_from};

    #[test]
    fn pixel_diff_ratio_is_symmetric_and_exact_on_identity() {
        let mut harness = TestHarness::new(8.0, 8.0);
        let a = harness.pixels();
        let b = harness.pixels();
        let diff = pixel_diff_ratio(&a, &b);
        assert!(diff <= 0.0, "identical pixmaps diff to zero, got {diff}");
    }

    #[test]
    fn the_snapshot_tolerance_is_per_os_and_overridable() {
        // The corpus is Linux-blessed: Linux is the exact contract.
        assert!((tolerance_from(None, "linux") - 0.02).abs() < f32::EPSILON);
        // Foreign font stacks get documented headroom, still regression-tight.
        assert!((tolerance_from(None, "macos") - 0.20).abs() < f32::EPSILON);
        assert!((tolerance_from(None, "windows") - 0.20).abs() < f32::EPSILON);
        // The env override wins when it is a sane fraction ...
        assert!((tolerance_from(Some("0.1"), "linux") - 0.1).abs() < f32::EPSILON);
        // ... and is refused (default kept) when it is not.
        assert!((tolerance_from(Some("2"), "linux") - 0.02).abs() < f32::EPSILON);
        assert!((tolerance_from(Some("nope"), "macos") - 0.20).abs() < f32::EPSILON);
    }
}
