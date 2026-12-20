//! The soak driver (M175): a time-compressed headless run that churns every
//! cache the pipeline owns and reports the steady-state facts a leak test
//! asserts.
//!
//! The full milestone run is ten million frames
//! ([`FULL_SOAK_FRAMES`]); a debug build defaults to the reduced
//! [`REDUCED_SOAK_FRAMES`] so CI stays fast, and `ALACER_SOAK_FRAMES`
//! overrides either. No frame sleeps: each iteration is one `tick` and every
//! [`SOAK_OP_INTERVAL`] frames one beat mutates the app, so wall time is the
//! pipeline's own cost.
//!
//! The app is deliberately small (a scrolling list, a text field, a churn
//! label, a button) and the beats interleave the six operations the
//! milestone names: mount/unmount, patch (the arena mutation), scroll,
//! focus, and text edits. The report carries the arena's live and reserved
//! slots, both text caches' occupancy, the inspector rings' rows, and the
//! sampled resident set size.

use alacer_core::arena::NodeId;
use alacer_core::events::{Key, KeyEvent, KeyState, Modifiers, PointerEvent};
use alacer_core::geom::Point;
use alacer_core::mask::Change;
use alacer_core::passes::FocusMove;
use alacer_inspect::wire::RingStat;
use alacer_inspect::{CausalRecorder, WireEvent};
use alacer_text::with_text;
use alacer_widgets::{BoxedWidget as _, Button, Column, Label, List, ListHandle, TextInput};
use std::time::{Duration, Instant};

use crate::TestHarness;

/// The milestone's full soak length: ten million headless frames.
pub const FULL_SOAK_FRAMES: usize = 10_000_000;

/// The debug-build default: a tenth of the full run at the same beat
/// density, enough to fill every bounded cache several times over while a
/// laptop CI finishes in seconds.
pub const REDUCED_SOAK_FRAMES: usize = 250_000;

/// Frames between two beats. Every beat is one mutation; the frames between
/// are idle ticks, the shape a real event loop has.
pub const SOAK_OP_INTERVAL: usize = 64;

/// Frames between two RSS samples (the platform read is a process spawn on
/// macOS, so it is sampled, not read every frame).
pub const SOAK_RSS_SAMPLE_INTERVAL: usize = 100_000;

/// Frames between two software renders. A tick alone never rasterizes a
/// glyph; the render is what fills the coverage cache the atlas is packed
/// from, so the soak renders periodically rather than every frame.
pub const SOAK_RENDER_INTERVAL: usize = 512;

/// The documented resident-set ceiling for the soak: 512 MiB. A bounded
/// pipeline holds fonts, the two text caches, the rings and a small arena in
/// the tens of MiB; the ceiling leaves headroom for the test binary itself
/// while still failing a cache that grows with frames.
pub const SOAK_RSS_CEILING_BYTES: u64 = 512 * 1024 * 1024;

/// The frames this host will run: `ALACER_SOAK_FRAMES` when set (the
/// milestone's full run is `ALACER_SOAK_FRAMES=10000000`), else the full
/// count in a release build and [`REDUCED_SOAK_FRAMES`] in a debug build.
#[must_use]
pub fn soak_frames() -> usize {
    if let Some(frames) = std::env::var("ALACER_SOAK_FRAMES")
        .ok()
        .and_then(|raw| raw.trim().parse::<usize>().ok())
        .filter(|frames| *frames > 0)
    {
        return frames;
    }
    if cfg!(debug_assertions) {
        REDUCED_SOAK_FRAMES
    } else {
        FULL_SOAK_FRAMES
    }
}

/// What one soak run observed.
#[derive(Debug)]
pub struct SoakReport {
    /// Frames driven.
    pub frames: usize,
    /// Wall time the run took.
    pub elapsed: Duration,
    /// The highest resident set the sampling read, in bytes (`None` where
    /// the platform has no reading).
    pub peak_rss_bytes: Option<u64>,
    /// Live arena nodes at the end.
    pub arena_nodes: usize,
    /// The arena's steady-state live count, recorded after setup.
    pub arena_baseline: usize,
    /// Slots the arena's backing storage reserves (tombstones included).
    pub arena_capacity: usize,
    /// Shaped-text cache occupancy and its bound.
    pub text_cache: (usize, usize),
    /// Glyph coverage cache occupancy and its bound.
    pub raster_cache: (usize, usize),
    /// The inspector's ring rows: `(name, held, cap, evicted)`.
    pub rings: Vec<(&'static str, usize, usize, u64)>,
}

impl SoakReport {
    /// Asserts the soak's bounded-growth contract.
    ///
    /// # Panics
    ///
    /// On the first bound a leak crossed: a live arena that did not return
    /// to its steady state, a reserved arena above the tombstone slack, an
    /// unbounded text or raster cache, an inspector ring over its cap, or
    /// a resident set above [`SOAK_RSS_CEILING_BYTES`].
    pub fn assert_bounded(&self) {
        assert_eq!(
            self.arena_nodes, self.arena_baseline,
            "the arena returned to its steady live count"
        );
        let slack = self.arena_baseline.max(64);
        assert!(
            self.arena_capacity <= self.arena_baseline + slack,
            "arena reserved {} slots for {} live nodes: tombstones were not reclaimed",
            self.arena_capacity,
            self.arena_nodes
        );
        let (text_len, text_cap) = self.text_cache;
        assert!(
            text_len <= text_cap,
            "the shaping cache holds {text_len} entries over its {text_cap} cap"
        );
        assert_eq!(
            text_len, text_cap,
            "the soak churned enough distinct text to fill the shaping cache"
        );
        let (raster_len, raster_cap) = self.raster_cache;
        assert!(
            raster_len <= raster_cap,
            "the coverage cache holds {raster_len} entries over its {raster_cap} cap"
        );
        assert_eq!(
            raster_len, raster_cap,
            "the soak churned enough glyph keys to fill the coverage cache"
        );
        for &(name, held, cap, _) in &self.rings {
            assert!(
                held <= cap,
                "the {name} ring holds {held} entries over its {cap} cap"
            );
        }
        let edits = self
            .rings
            .iter()
            .find(|(name, ..)| *name == "edits")
            .copied()
            .expect("the inspector records an edits ring");
        assert_eq!(edits.1, edits.2, "the edit ring sits at its cap");
        assert!(edits.3 > 0, "the edit ring evicted its oldest entries");
        if let Some(rss) = self.peak_rss_bytes {
            assert!(
                rss <= SOAK_RSS_CEILING_BYTES,
                "peak RSS {rss} bytes is over the {SOAK_RSS_CEILING_BYTES}-byte ceiling"
            );
        }
    }
}

/// The soak app's ids and churn state.
struct SoakApp {
    list: NodeId,
    list_handle: ListHandle,
    input: NodeId,
    churn_host: NodeId,
    churn_label: NodeId,
    churn_child: Option<NodeId>,
    beat: u64,
    scroll_down: bool,
}

impl SoakApp {
    fn mount(harness: &mut TestHarness) -> Self {
        let root = harness.mount(Column::new().gap(4.0).padding(8.0).boxed());
        let churn_label = harness.add_child(root, Label::new("soak churn").boxed());
        let list = List::new(220.0);
        let list_handle = list.handle();
        let list_node = harness.add_child(root, list.boxed());
        for row in 0..12 {
            let _ = harness.add_child(list_node, Label::new(format!("row {row}")).boxed());
        }
        let input = harness.add_child(root, TextInput::new("soak field").boxed());
        let _ = harness.add_child(root, Button::new("soak press").on_click(|| {}).boxed());
        let churn_host = harness.add_child(root, Column::new().boxed());
        harness.settle();
        Self {
            list: list_node,
            list_handle,
            input,
            churn_host,
            churn_label,
            churn_child: None,
            beat: 0,
            scroll_down: false,
        }
    }

    /// One beat: the eight-step cycle every [`SOAK_OP_INTERVAL`] frames.
    fn beat(&mut self, harness: &mut TestHarness) {
        let step = self.beat % 8;
        self.beat += 1;
        match step {
            // Focus: the tree-order walk, the same funnel Tab rides.
            0 => {
                let _ = harness.pipeline_mut().focus_move(FocusMove::Next);
            }
            // Focus the field, so the next beat's edit lands in it.
            1 => {
                harness.pipeline_mut().request_focus(self.input);
            }
            // Text edit: type one rotating character.
            2 => {
                let alphabet = ['a', 'b', 'c', 'd', 'e', 'f', 'g', 'h'];
                let index = usize::try_from(self.beat / 8 % alphabet.len() as u64).unwrap_or(0);
                let event = KeyEvent::char(alphabet[index]);
                let _ = harness.pipeline_mut().dispatch_key(&event);
            }
            // Text edit: backspace (its own history step; keeps the value
            // bounded) or the undo chord on alternating cycles.
            3 => {
                if (self.beat / 8).is_multiple_of(2) {
                    let event = KeyEvent::pressed(Key::Backspace);
                    let _ = harness.pipeline_mut().dispatch_key(&event);
                } else {
                    let modifiers = Modifiers {
                        meta: cfg!(target_os = "macos"),
                        control: !cfg!(target_os = "macos"),
                        ..Modifiers::default()
                    };
                    let event = KeyEvent {
                        key: Key::Char('z'),
                        state: KeyState::Pressed,
                        modifiers,
                        text: None,
                    };
                    let _ = harness.pipeline_mut().dispatch_key(&event);
                }
            }
            // Scroll: the programmatic handle, both directions.
            4 => {
                self.scroll_down = !self.scroll_down;
                self.list_handle
                    .scroll_to(if self.scroll_down { 180.0 } else { 0.0 });
            }
            // Mutate (patch in place): a unique string at a rotating size
            // fills the shaping cache and the coverage cache.
            5 => {
                let beat = self.beat;
                let mut guard = harness.pipeline_mut().arena_mut().mutate(self.churn_label);
                if let Some(label) = guard.widget_mut().as_any_mut().downcast_mut::<Label>() {
                    label.set_text(format!("soak {beat} text"));
                    label.set_font_size(
                        8.0 + f32::from(u16::try_from(beat % 4_096).unwrap_or(0)) * 0.02,
                    );
                }
                guard.request(Change::LAYOUT.union(Change::PAINT));
            }
            // Mount/unmount: one child in, the previous out, so the live
            // count returns to its baseline and the tombstones must be
            // reclaimed.
            6 => {
                let child = harness.add_child(
                    self.churn_host,
                    Label::new(format!("churn {}", self.beat)).boxed(),
                );
                if let Some(old) = self.churn_child.replace(child) {
                    harness.pipeline_mut().arena_mut().remove_subtree(old);
                }
            }
            // Scroll: the wheel over the list's own window.
            _ => {
                let bounds = harness.bounds(self.list);
                let center = bounds.center();
                harness
                    .pipeline_mut()
                    .dispatch_pointer(&PointerEvent::Wheel {
                        delta: alacer_core::geom::Vector::new(
                            0.0,
                            if self.scroll_down { -24.0 } else { 24.0 },
                        ),
                        position: Point::new(center.x, center.y),
                    });
            }
        }
    }
}

/// Drives `frames` time-compressed headless frames of the soak app and
/// returns what it observed.
#[must_use]
pub fn run_soak(frames: usize) -> SoakReport {
    let mut harness = TestHarness::new(200.0, 160.0);
    let recorder = CausalRecorder::new("m175-soak");
    harness
        .pipeline_mut()
        .set_observer(Box::new(recorder.clone_handle()));
    let mut app = SoakApp::mount(&mut harness);
    let arena_baseline = harness.pipeline().arena().len();

    let start = Instant::now();
    let mut peak_rss = resident_rss_bytes();
    for frame in 0..frames {
        if frame % SOAK_OP_INTERVAL == 0 {
            app.beat(&mut harness);
        }
        // One pipeline tick either way: `pixels` ticks and then rasterizes,
        // so the frame count is exact and the coverage cache sees ink.
        if frame % SOAK_RENDER_INTERVAL == 0 {
            let _ = harness.pixels();
        } else {
            let _ = harness.tick();
        }
        if frame % SOAK_RSS_SAMPLE_INTERVAL == 0
            && let Some(rss) = resident_rss_bytes()
        {
            peak_rss = Some(peak_rss.map_or(rss, |peak| peak.max(rss)));
        }
    }
    // Leave the churn subtree unmounted so the arena's steady state is the
    // post-setup baseline, not baseline + the last mounted child.
    if let Some(child) = app.churn_child.take() {
        harness.pipeline_mut().arena_mut().remove_subtree(child);
    }
    let _ = harness.tick();
    let elapsed = start.elapsed();
    if let Some(rss) = resident_rss_bytes() {
        peak_rss = Some(peak_rss.map_or(rss, |peak| peak.max(rss)));
    }

    let rings = match recorder.stats() {
        WireEvent::Stats { rings, .. } => rings
            .into_iter()
            .map(
                |RingStat {
                     name,
                     held,
                     cap,
                     evicted,
                 }| (name, held, cap, evicted),
            )
            .collect(),
        _ => Vec::new(),
    };
    let (text_len, text_cap) = with_text(|ctx| (ctx.cache().len(), ctx.cache().capacity()));
    let (raster_len, raster_cap) =
        with_text(|ctx| (ctx.raster_cache_len(), ctx.raster_cache_capacity()));
    SoakReport {
        frames,
        elapsed,
        peak_rss_bytes: peak_rss,
        arena_nodes: harness.pipeline().arena().len(),
        arena_baseline,
        arena_capacity: harness.pipeline().arena().capacity(),
        text_cache: (text_len, text_cap),
        raster_cache: (raster_len, raster_cap),
        rings,
    }
}

/// The process's resident set in bytes, read through the platform's own
/// source: `/proc/self/status`'s `VmHWM` (the kernel's peak) on Linux,
/// `ps -o rss=` (the current resident set, sampled by the caller) on macOS.
/// `None` on a platform with no reading.
#[must_use]
pub fn resident_rss_bytes() -> Option<u64> {
    #[cfg(target_os = "linux")]
    {
        let status = std::fs::read_to_string("/proc/self/status").ok()?;
        let line = status.lines().find(|line| line.starts_with("VmHWM:"))?;
        let kib = line.split_whitespace().nth(1)?.parse::<u64>().ok()?;
        Some(kib.saturating_mul(1024))
    }
    #[cfg(target_os = "macos")]
    {
        let output = std::process::Command::new("ps")
            .args(["-o", "rss=", "-p", &std::process::id().to_string()])
            .output()
            .ok()?;
        let kib = String::from_utf8_lossy(&output.stdout)
            .trim()
            .parse::<u64>()
            .ok()?;
        Some(kib.saturating_mul(1024))
    }
    #[cfg(not(any(target_os = "linux", target_os = "macos")))]
    {
        None
    }
}
