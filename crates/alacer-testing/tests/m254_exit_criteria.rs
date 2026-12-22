#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]
//! M254 exit criteria (ADR-0259): damage at scale.
//!
//! The M206 suite proved the snapped partial present equals the full present
//! at every fractional scale, and the M213 suite proved N windows route
//! independently. This suite is their cross product:
//!
//! - **every (scale, window) pair** of the matrix
//!   `{1.25, 4/3, 1.5, 1.75, 2.0, 2.5} × {window 0, 1, 2}` presents
//!   equivalently: a partial present into a window's own framebuffer is
//!   pixel-equal to a full present of that window, for a seeded set of
//!   generated scenes;
//! - **damage is per window**: presenting window A never changes window B's
//!   pixels (byte-for-byte), even though the windows share one reactive
//!   owner and run in one loop;
//! - **the snapped damage covers the changed pixels**: for a stale/fresh
//!   pair, every pixel whose bytes differ is inside a scaled damage region,
//!   and the partial present converges on the fresh full present;
//! - the real `MultiWindowPlatform` seam is exercised with one pipeline per
//!   window, each window at its own fractional scale, so the routing is the
//!   production one (the M213 mock), not a bespoke imitation.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

use alacer_a11y::AccessKitSink;
use alacer_core::clipboard::{ClipboardSeam, MemoryClipboard};
use alacer_core::color::Color;
use alacer_core::cursor::CursorStyle;
use alacer_core::damage::{Damage, DamageBuilder};
use alacer_core::flux::RenderBinding;
use alacer_core::geom::{Point, Rect, ScaleFactor, Size};
use alacer_core::num::u32_to_f32;
use alacer_core::passes::{FrameReport, PassPipeline};
use alacer_core::scene::{Primitive, Quad, SceneSnapshot, scale_scene};
use alacer_core::{Change, Flux, FluxRwSignal, Set};
use alacer_layout::LayoutHost;
use alacer_platform::{
    AppBuilder, MultiWindowDriver, MultiWindowPlatform, Platform, PlatformDriver, PlatformWindow,
    WindowConfig,
};
use alacer_render::{SceneJournalImpl, SoftwareRenderer};
use alacer_testing::{FUZZ_VIEWPORT, FuzzGlyphs, Pixmap, SceneGenerator, pixel_diff_ratio};
use alacer_text::{ThreadLocalGlyphSource, ThreadLocalMeasurer, ThreadLocalTextSeam};
use alacer_widgets::{BoxedWidget as _, Column, Label};
use raw_window_handle::{HandleError, RawDisplayHandle, RawWindowHandle};

/// The fractional scales the milestone names (2.0 is the integer control in
/// the same matrix: the exact M205 product, not the snap).
const SCALES: [f64; 6] = [1.25, 4.0 / 3.0, 1.5, 1.75, 2.0, 2.5];

/// Windows per session: two would prove the pair, three proves the routing
/// is per window and not "first versus rest".
const WINDOWS: usize = 3;

/// The seeded scene set: small, fixed, and named in the failure messages so
/// a regression is the seed, not a flake.
const SEEDS: [u64; 6] = [0, 3, 11, 29, 61, 127];

/// The opaque background every present rasterizes over.
const BACKGROUND: Color = Color::rgb(18, 22, 30);

/// The probe color a changed scene appends: opaque, so it always replaces
/// whatever was under it.
const PROBE: Color = Color::rgb(255, 0, 255);

// ----------------------------------------------------------------------
// Shared render helpers: one window's present at its own scale.
// ----------------------------------------------------------------------

/// The physical present extent of a logical viewport at `scale`.
fn physical_viewport(viewport: Size, scale: ScaleFactor) -> (u32, u32) {
    (
        scale.physical_px(viewport.width).max(1),
        scale.physical_px(viewport.height).max(1),
    )
}

/// A full present of `scene` at `scale`.
fn full_present(
    renderer: &mut SoftwareRenderer,
    glyphs: &mut FuzzGlyphs,
    scene: &SceneSnapshot,
    viewport: Size,
    scale: ScaleFactor,
) -> Pixmap {
    let scaled = scale_scene(scene, scale);
    let (width, height) = physical_viewport(viewport, scale);
    renderer
        .render(&scaled, width, height, BACKGROUND, glyphs)
        .expect("the full present allocates")
}

/// A partial present of `scene` at `scale` onto `frame`.
fn partial_present(
    renderer: &mut SoftwareRenderer,
    glyphs: &mut FuzzGlyphs,
    scene: &SceneSnapshot,
    frame: &mut Pixmap,
    damage: &Damage,
    viewport: Size,
    scale: ScaleFactor,
) {
    let scaled = scale_scene(scene, scale);
    let physical = damage.scaled(scale, viewport);
    renderer
        .render_partial(&scaled, frame, &physical, BACKGROUND, glyphs)
        .expect("the partial present runs");
}

/// The physical region set a logical damage becomes at `scale`.
fn physical_regions(damage: &Damage, viewport: Size, scale: ScaleFactor) -> Vec<Rect> {
    let (width, height) = physical_viewport(viewport, scale);
    damage
        .scaled(scale, viewport)
        .regions(Size::new(u32_to_f32(width), u32_to_f32(height)))
}

/// Whether any region covers the centre of physical pixel `(x, y)`.
fn damage_covers_pixel(regions: &[Rect], x: u32, y: u32) -> bool {
    let centre = Point::new(u32_to_f32(x) + 0.5, u32_to_f32(y) + 0.5);
    regions.iter().any(|region| region.contains(centre))
}

/// A plain filled quad.
fn quad(rect: Rect, color: Color) -> Quad {
    Quad {
        rect,
        color,
        corner_radius: 0.0,
        border_color: Color::TRANSPARENT,
        border_width: 0.0,
        clip: None,
    }
}

/// One window's persistent present state: its own factor, logical viewport,
/// and framebuffer. The multi-window driver is a grid of these, presented
/// independently.
struct MockWindowSurface {
    scale: ScaleFactor,
    viewport: Size,
    framebuffer: Pixmap,
}

impl MockWindowSurface {
    /// Presents `scene` through `damage` into this window's framebuffer only.
    fn present(
        &mut self,
        renderer: &mut SoftwareRenderer,
        glyphs: &mut FuzzGlyphs,
        scene: &SceneSnapshot,
        damage: &Damage,
    ) {
        partial_present(
            renderer,
            glyphs,
            scene,
            &mut self.framebuffer,
            damage,
            self.viewport,
            self.scale,
        );
    }

    /// This window's pixels, for the byte-for-byte isolation check.
    fn pixels(&self) -> &[u8] {
        self.framebuffer.data()
    }
}

/// A seeded scene for `(seed, window)`: each window draws from its own
/// stream so one window's scene never shadows another's.
fn seeded_scene(seed: u64, window: usize) -> (SceneSnapshot, Damage) {
    let window_seed = seed
        .wrapping_mul(0x9E37_79B9_7F4A_7C15)
        .wrapping_add(u64::try_from(window).unwrap_or(0));
    let mut generator = SceneGenerator::new(window_seed, FUZZ_VIEWPORT);
    let scene = generator.generate_scene();
    let damage = generator.generate_damage(&scene);
    (scene, damage)
}

/// The fresh scene and the logical region it changed: one opaque probe quad
/// appended to `scene`. Everything already drawn is untouched, so the region
/// is exactly the set of pixels the change can reach.
fn changed_scene(scene: &SceneSnapshot, viewport: Size) -> (SceneSnapshot, Rect) {
    let probe = Rect::new(
        Point::new(viewport.width * 0.3, viewport.height * 0.3),
        Size::new(viewport.width * 0.2, viewport.height * 0.2),
    );
    let mut fresh = scene.clone();
    fresh.primitives.push(Primitive::Quad(quad(probe, PROBE)));
    (fresh, probe)
}

/// The three windows of one round: window `w` gets `SCALES[(round + w) % 6]`,
/// so inside a round the windows have different scales and across six rounds
/// every (window, scale) pair occurs.
fn window_scale(round: usize, window: usize) -> ScaleFactor {
    ScaleFactor::new(SCALES[(round + window) % SCALES.len()])
}

// ----------------------------------------------------------------------
// 1. The seeded cross product: every (scale, window) pair is equivalent.
// ----------------------------------------------------------------------

#[test]
fn every_scale_window_pair_presents_equivalently_for_the_seed_set() {
    let mut renderer = SoftwareRenderer::new();
    let mut glyphs = FuzzGlyphs::new();
    for seed in SEEDS {
        for round in 0..SCALES.len() {
            for window in 0..WINDOWS {
                let scale = window_scale(round, window);
                let (scene, damage) = seeded_scene(seed, window);
                assert!(
                    !damage.is_empty(),
                    "seed {seed}, window {window}: the generated damage repaints something"
                );
                let full = full_present(&mut renderer, &mut glyphs, &scene, FUZZ_VIEWPORT, scale);
                let mut partial = full.clone();
                partial_present(
                    &mut renderer,
                    &mut glyphs,
                    &scene,
                    &mut partial,
                    &damage,
                    FUZZ_VIEWPORT,
                    scale,
                );
                assert_eq!(
                    pixel_diff_ratio(&full, &partial),
                    0.0,
                    "seed {seed}, window {window}, scale {}: the snapped partial \
                     present equals the full present",
                    scale.get()
                );
            }
        }
    }
}

// ----------------------------------------------------------------------
// 2. Damage is per window: one window's present never moves another's.
// ----------------------------------------------------------------------

#[test]
fn presenting_one_window_never_changes_another_windows_pixels() {
    let mut renderer = SoftwareRenderer::new();
    let mut glyphs = FuzzGlyphs::new();
    for seed in SEEDS {
        // Three windows, three different fractional scales, each holding its
        // own scene rendered into its own framebuffer.
        let mut surfaces: Vec<MockWindowSurface> = (0..WINDOWS)
            .map(|window| {
                let scale = window_scale(0, window);
                let (scene, _) = seeded_scene(seed, window);
                MockWindowSurface {
                    scale,
                    viewport: FUZZ_VIEWPORT,
                    framebuffer: full_present(
                        &mut renderer,
                        &mut glyphs,
                        &scene,
                        FUZZ_VIEWPORT,
                        scale,
                    ),
                }
            })
            .collect();
        let before: Vec<Vec<u8>> = surfaces.iter().map(|s| s.pixels().to_vec()).collect();

        // Damage window 1 only: append a probe quad and present its region.
        let (scene, _) = seeded_scene(seed, 1);
        let (fresh, probe) = changed_scene(&scene, FUZZ_VIEWPORT);
        let mut builder = DamageBuilder::new();
        builder.add(probe);
        let damage = builder.finish(FUZZ_VIEWPORT);
        surfaces[1].present(&mut renderer, &mut glyphs, &fresh, &damage);

        assert_ne!(
            surfaces[1].pixels(),
            before[1].as_slice(),
            "seed {seed}: the damaged window actually repainted"
        );
        for (window, surface) in surfaces.iter().enumerate() {
            if window == 1 {
                continue;
            }
            assert_eq!(
                surface.pixels(),
                before[window].as_slice(),
                "seed {seed}: window {window} is untouched when only window 1 is damaged"
            );
        }
    }
}

// ----------------------------------------------------------------------
// 3. The snapped damage covers every changed pixel and converges.
// ----------------------------------------------------------------------

#[test]
fn snapped_damage_covers_the_changed_pixels_at_every_scale() {
    let mut renderer = SoftwareRenderer::new();
    let mut glyphs = FuzzGlyphs::new();
    for seed in SEEDS {
        for round in 0..SCALES.len() {
            for window in 0..WINDOWS {
                let scale = window_scale(round, window);
                let (prior, _) = seeded_scene(seed, window);
                let (fresh, probe) = changed_scene(&prior, FUZZ_VIEWPORT);
                let mut builder = DamageBuilder::new();
                builder.add(probe);
                let damage = builder.finish(FUZZ_VIEWPORT);
                assert!(
                    !damage.is_empty() && !damage.is_full(),
                    "seed {seed}, window {window}: the probe stays a partial region"
                );

                let framebuffer =
                    full_present(&mut renderer, &mut glyphs, &prior, FUZZ_VIEWPORT, scale);
                let expected =
                    full_present(&mut renderer, &mut glyphs, &fresh, FUZZ_VIEWPORT, scale);
                assert!(
                    pixel_diff_ratio(&framebuffer, &expected) > 0.0,
                    "seed {seed}, window {window}, scale {}: the probe really changed pixels",
                    scale.get()
                );

                let regions = physical_regions(&damage, FUZZ_VIEWPORT, scale);
                let (width, height) = physical_viewport(FUZZ_VIEWPORT, scale);
                let (old, new) = (framebuffer.data(), expected.data());
                for y in 0..height {
                    for x in 0..width {
                        let index = (usize::try_from(y).unwrap() * usize::try_from(width).unwrap()
                            + usize::try_from(x).unwrap())
                            * 4;
                        if old[index..index + 4] != new[index..index + 4] {
                            assert!(
                                damage_covers_pixel(&regions, x, y),
                                "seed {seed}, window {window}, scale {}: changed pixel \
                                 ({x}, {y}) is outside the snapped damage {regions:?}",
                                scale.get()
                            );
                        }
                    }
                }

                let mut partial = framebuffer;
                partial_present(
                    &mut renderer,
                    &mut glyphs,
                    &fresh,
                    &mut partial,
                    &damage,
                    FUZZ_VIEWPORT,
                    scale,
                );
                assert_eq!(
                    pixel_diff_ratio(&expected, &partial),
                    0.0,
                    "seed {seed}, window {window}, scale {}: the partial present \
                     converges on the full present",
                    scale.get()
                );
            }
        }
    }
}

// ----------------------------------------------------------------------
// 4. The real multi-window platform seam, at fractional scales.
// ----------------------------------------------------------------------

/// The facade's default pipeline stages, assembled here because
/// `alacer-testing` cannot depend on the facade (ADR-9).
fn test_pipeline(flux: Flux) -> PassPipeline {
    alacer_core::text_seam::install(Rc::new(ThreadLocalTextSeam));
    PassPipeline::new(
        flux,
        Box::new(LayoutHost::new(Arc::new(ThreadLocalMeasurer))),
        Box::new(SceneJournalImpl::new()),
        Box::new(AccessKitSink::new()),
    )
}

/// A pipeline with a bound label, so a signal write dirties exactly this
/// window's pipeline.
fn bound_pipeline(
    flux: Flux,
    signal: FluxRwSignal<i32>,
    binding: &RenderBinding<String>,
) -> PassPipeline {
    let mut pipeline = test_pipeline(flux);
    let root = pipeline.mount_root(Column::new().gap(4.0).boxed());
    let label = pipeline.add_child(root, Label::bound(binding.clone()).boxed());
    pipeline.flux_mut().bind_value(
        signal,
        label,
        binding,
        Change::LAYOUT.union(Change::PAINT),
        |n: &i32| format!("{n}"),
    );
    pipeline
}

/// One present, recorded for the equivalence and isolation checks.
struct PresentRecord {
    identity: usize,
    scale: f64,
    damage: Damage,
    full: Pixmap,
    partial: Pixmap,
}

#[derive(Default)]
struct WindowLog {
    presents: Vec<PresentRecord>,
}

#[derive(Clone, Default)]
struct SharedWindows(Rc<RefCell<WindowLog>>);

struct MockWindow {
    shared: SharedWindows,
    identity: usize,
    size: (u32, u32),
    scale: f64,
    framebuffer: Option<Pixmap>,
}

impl PlatformWindow for MockWindow {
    fn request_redraw(&self) {}

    fn inner_size(&self) -> (u32, u32) {
        self.size
    }

    fn scale_factor(&self) -> f64 {
        self.scale
    }

    fn theme(&self) -> Option<bool> {
        None
    }

    fn set_visible(&self, _visible: bool) {}

    fn set_ime_allowed(&self, _allowed: bool) {}

    fn set_ime_cursor_area(&self, _caret: Rect) {}

    fn set_cursor(&self, _style: CursorStyle) {}

    fn resize(&mut self, width: u32, height: u32) {
        self.size = (width, height);
    }

    fn present(
        &mut self,
        report: &FrameReport,
        width: u32,
        height: u32,
        glyph_source: &mut ThreadLocalGlyphSource,
    ) {
        let scale = ScaleFactor::new(self.scale);
        let viewport = scale.size_to_logical(Size::new(u32_to_f32(width), u32_to_f32(height)));
        let scaled_scene = scale_scene(&report.scene, scale);
        let damage = report.damage.scaled(scale, viewport);

        let mut renderer = SoftwareRenderer::new();
        let full = renderer
            .render(&scaled_scene, width, height, BACKGROUND, glyph_source)
            .expect("the mock window's full present allocates");
        let framebuffer = self.framebuffer.get_or_insert_with(|| full.clone());
        if damage.is_full() {
            *framebuffer = full.clone();
        } else if !damage.is_empty() {
            renderer
                .render_partial(
                    &scaled_scene,
                    framebuffer,
                    &damage,
                    BACKGROUND,
                    glyph_source,
                )
                .expect("the mock window's partial present runs");
        }
        self.shared.0.borrow_mut().presents.push(PresentRecord {
            identity: self.identity,
            scale: self.scale,
            damage,
            full,
            partial: framebuffer.clone(),
        });
    }

    fn window_handle(&self) -> Result<RawWindowHandle, HandleError> {
        Err(HandleError::Unavailable)
    }

    fn display_handle(&self) -> Result<RawDisplayHandle, HandleError> {
        Err(HandleError::Unavailable)
    }
}

/// The script a multi-window run performs, handed the driver and its windows
/// exactly as winit routes them.
type Script = Box<dyn FnOnce(&mut dyn MultiWindowDriver, &mut Vec<MockWindow>)>;

struct MockPlatform {
    shared: SharedWindows,
    scales: Vec<f64>,
    configs: Vec<WindowConfig>,
    clipboard: Rc<dyn ClipboardSeam>,
    script: Option<Script>,
}

impl MockPlatform {
    fn new(shared: SharedWindows, scales: Vec<f64>, script: Script) -> Self {
        Self {
            shared,
            scales,
            configs: Vec::new(),
            clipboard: Rc::new(MemoryClipboard::default()),
            script: Some(script),
        }
    }
}

impl Platform for MockPlatform {
    fn open_window(&mut self, config: &WindowConfig) -> Result<(), alacer_platform::PlatformError> {
        self.configs.push(config.clone());
        Ok(())
    }

    fn run(
        &mut self,
        _driver: &mut dyn PlatformDriver,
    ) -> Result<(), alacer_platform::PlatformError> {
        // The multi-window suite never takes the one-window door; reaching it
        // would mean the builder routed wrong.
        panic!("the multi-window suite must not run the single-window loop")
    }

    fn clipboard(&self) -> Rc<dyn ClipboardSeam> {
        self.clipboard.clone()
    }
}

impl MultiWindowPlatform for MockPlatform {
    fn run_windows(
        &mut self,
        driver: &mut dyn MultiWindowDriver,
    ) -> Result<(), alacer_platform::PlatformError> {
        let mut windows: Vec<MockWindow> = self
            .configs
            .iter()
            .enumerate()
            .map(|(identity, config)| {
                let scale = *self
                    .scales
                    .get(identity % self.scales.len().max(1))
                    .unwrap_or(&1.0);
                let factor = ScaleFactor::new(scale);
                let (width, height) = config.size();
                MockWindow {
                    shared: self.shared.clone(),
                    identity,
                    size: (factor.physical_px(width), factor.physical_px(height)),
                    scale,
                    framebuffer: None,
                }
            })
            .collect();
        assert_eq!(
            windows.len(),
            driver.window_count(),
            "one native window per app window"
        );
        if let Some(script) = self.script.take() {
            script(driver, &mut windows);
        }
        Ok(())
    }
}

/// The window config of window `index` (distinct logical sizes, so a present
/// at the wrong identity is visible).
fn window_config(index: usize) -> WindowConfig {
    let size = match index {
        0 => (96.0, 72.0),
        1 => (88.0, 64.0),
        _ => (80.0, 56.0),
    };
    WindowConfig::default()
        .with_title(format!("window {index}"))
        .with_size(size)
}

#[test]
#[allow(
    clippy::too_many_lines,
    reason = "one round proves the whole cross product's platform leg; the six rounds share every helper and splitting would duplicate the mock"
)]
fn mock_platform_presents_each_window_at_its_own_fractional_scale() {
    for round in 0..SCALES.len() {
        let _guard = alacer_core::flux::batch_test_lock();
        let scales: Vec<f64> = (0..WINDOWS)
            .map(|window| window_scale(round, window).get())
            .collect();

        // One reactive owner, one fork (and so one mask queue) per window.
        let flux = Flux::new();
        let signals: Vec<FluxRwSignal<i32>> = (0..WINDOWS).map(|_| flux.signal(0_i32)).collect();
        let bindings: Vec<RenderBinding<String>> = (0..WINDOWS)
            .map(|_| RenderBinding::new(String::new()))
            .collect();
        let mut pipelines: Vec<PassPipeline> = (0..WINDOWS)
            .map(|window| bound_pipeline(flux.fork(), signals[window], &bindings[window]))
            .collect();

        let shared = SharedWindows::default();
        let script_signals = signals.clone();
        let script: Script = Box::new(move |driver, windows| {
            for (index, window) in windows.iter_mut().enumerate() {
                driver.window_driver(index).resumed(window);
            }
            for (index, window) in windows.iter_mut().enumerate() {
                driver.window_driver(index).redraw(window);
            }
            // A write only window 0's binding subscribes to: its effect
            // reruns on its own fork's queue, the other windows' do not.
            script_signals[0].set(1);
            for (index, window) in windows.iter_mut().enumerate() {
                driver.window_driver(index).redraw(window);
            }
        });

        let platform = MockPlatform::new(shared.clone(), scales.clone(), script);
        let first = pipelines.remove(0);
        let mut builder = AppBuilder::new(first).window(window_config(0));
        for (window, pipeline) in pipelines.into_iter().enumerate() {
            builder = builder.window_with(window_config(window + 1), pipeline);
        }
        let result = builder.run_windows_on(platform);
        assert!(
            result.is_ok(),
            "round {round}: the multi-window loop runs: {result:?}"
        );

        let log = shared.0.borrow();
        for (window, scale) in scales.iter().enumerate() {
            let records: Vec<&PresentRecord> = log
                .presents
                .iter()
                .filter(|record| record.identity == window)
                .collect();
            assert_eq!(
                records.len(),
                2,
                "round {round}, window {window}: one present per redraw"
            );
            assert_eq!(
                records[0].scale, *scale,
                "round {round}, window {window}: presented at its own scale"
            );
            for (frame, record) in records.iter().enumerate() {
                assert_eq!(
                    pixel_diff_ratio(&record.full, &record.partial),
                    0.0,
                    "round {round}, window {window}, frame {frame}, scale {}: \
                     the partial present equals the full present",
                    record.scale
                );
            }
            if window == 0 {
                assert!(
                    !records[1].damage.is_empty(),
                    "round {round}: the changed window repainted something"
                );
                assert_ne!(
                    records[1].partial.data(),
                    records[0].partial.data(),
                    "round {round}: the changed window's pixels moved"
                );
            } else {
                assert_eq!(
                    records[1].partial.data(),
                    records[0].partial.data(),
                    "round {round}, window {window}: untouched when window 0 changed"
                );
            }
        }
    }
}
