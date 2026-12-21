#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]
//! M185 exit criteria (ADR-0191): the window/app config API.
//!
//! - the builder's defaults are the old `run_window` behavior (winit's
//!   default attributes; the documented title and size for the two values
//!   the old signature took from its caller);
//! - every setter round-trips through its getter;
//! - `run_window` survives in the facade as a `#[deprecated]` shim that
//!   delegates to `AppBuilder` (grepped from the source: calling it would
//!   open a real event loop);
//! - a headless app builds and runs one frame at the configured viewport,
//!   with N collected windows still opening the first (M213's seam).

use std::fs;
use std::path::Path;
use std::sync::Arc;

use alacer_a11y::AccessKitSink;
use alacer_core::Flux;
use alacer_core::passes::PassPipeline;
use alacer_layout::LayoutHost;
use alacer_platform::{AppBuilder, BackendPreference, Icon, WindowConfig};
use alacer_render::SceneJournalImpl;
use alacer_text::{ThreadLocalMeasurer, ThreadLocalTextSeam};
use alacer_widgets::Column;

/// The facade's default pipeline, assembled here because `alacer-testing`
/// cannot depend on the facade (ADR-9): the same seams and stages
/// `alacer::pipeline_default` installs.
fn test_pipeline() -> PassPipeline {
    alacer_core::text_seam::install(std::rc::Rc::new(ThreadLocalTextSeam));
    PassPipeline::new(
        Flux::new(),
        Box::new(LayoutHost::new(Arc::new(ThreadLocalMeasurer))),
        Box::new(SceneJournalImpl::new()),
        Box::new(AccessKitSink::new()),
    )
}

#[test]
fn defaults_are_the_old_run_window_behavior() {
    let config = WindowConfig::default();
    // `run_window` required title and size from its caller; these are the
    // documented defaults the builder gives when the caller names neither.
    assert_eq!(config.title(), "Alacer");
    assert_eq!(config.size(), (800.0, 600.0));
    // The rest is exactly `Window::default_attributes()` as the old
    // `resumed` built it: no min/max, resizable, decorated, opaque, normal
    // window level, no icon, no explicit position.
    assert_eq!(config.min_size(), None);
    assert_eq!(config.max_size(), None);
    assert!(config.resizable());
    assert!(config.decorations());
    assert!(!config.transparent());
    assert!(!config.always_on_top());
    assert!(config.icon().is_none());
    assert_eq!(config.position(), None);
    // `new` is the same value as `default` (one default, two spellings).
    let from_new = WindowConfig::new();
    assert_eq!(from_new.title(), config.title());
    assert_eq!(from_new.size(), config.size());
}

#[test]
fn every_setter_round_trips() {
    let icon = Icon::from_rgba(vec![255, 191, 0, 255], 1, 1).expect("a 1×1 RGBA icon validates");
    let config = WindowConfig::default()
        .with_title("round trip")
        .with_size((640.0, 480.0))
        .with_min_size((320.0, 240.0))
        .with_max_size((1280.0, 960.0))
        .with_resizable(false)
        .with_decorations(false)
        .with_transparent(true)
        .with_always_on_top(true)
        .with_icon(icon)
        .with_position((12.0, 34.0));
    assert_eq!(config.title(), "round trip");
    assert_eq!(config.size(), (640.0, 480.0));
    assert_eq!(config.min_size(), Some((320.0, 240.0)));
    assert_eq!(config.max_size(), Some((1280.0, 960.0)));
    assert!(!config.resizable());
    assert!(!config.decorations());
    assert!(config.transparent());
    assert!(config.always_on_top());
    assert!(config.icon().is_some());
    assert_eq!(config.position(), Some((12.0, 34.0)));
    // The builder is a value: a clone carries every attribute unchanged.
    let clone = config.clone();
    assert_eq!(clone.title(), config.title());
    assert_eq!(clone.size(), config.size());
    assert_eq!(clone.min_size(), config.min_size());
    assert_eq!(clone.max_size(), config.max_size());
    assert_eq!(clone.resizable(), config.resizable());
    assert_eq!(clone.decorations(), config.decorations());
    assert_eq!(clone.transparent(), config.transparent());
    assert_eq!(clone.always_on_top(), config.always_on_top());
    assert_eq!(clone.icon().is_some(), config.icon().is_some());
    assert_eq!(clone.position(), config.position());
}

#[test]
fn run_window_is_a_deprecated_shim_over_the_builder() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../crates/alacer/src/lib.rs");
    let source = fs::read_to_string(&path).expect("the facade source is readable");
    let start = source
        .find("pub fn run_window")
        .expect("the facade still declares run_window");
    // The attribute sits immediately above the declaration (the doc
    // comment precedes it).
    let before = &source[..start];
    let tail = &before[before.len().saturating_sub(400)..];
    assert!(
        tail.contains("#[deprecated("),
        "run_window carries #[deprecated]: {tail}"
    );
    // The body delegates: builder + config, never the old direct app.
    let body_start = source[start..].find('{').expect("a body") + start;
    let body_end = source[body_start..].find("\n}").expect("a closed body") + body_start;
    let body = &source[body_start..body_end];
    assert!(
        body.contains("AppBuilder::new"),
        "the shim delegates to AppBuilder: {body}"
    );
    assert!(
        body.contains("WindowConfig::default()"),
        "the shim builds the config from its arguments: {body}"
    );
    assert!(
        body.contains(".with_title(title)") && body.contains(".with_size(size)"),
        "the shim keeps its arguments' meaning: {body}"
    );
    assert!(
        body.contains(".backend(backend)"),
        "the shim forwards the backend preference: {body}"
    );
}

#[test]
fn headless_app_runs_one_frame_at_the_configured_viewport() {
    let configured = (321.0, 123.0);
    let (report, viewport) = AppBuilder::new(test_pipeline())
        .widget(Column::new().gap(4.0).boxed())
        .window(WindowConfig::default().with_size(configured))
        .backend(BackendPreference::Softbuffer)
        .run_headless_once()
        .expect("one frame lays out");
    assert_eq!((viewport.width, viewport.height), configured);
    assert!(
        report.layout_ran || report.paint_ran,
        "the first frame did work: {report:?}"
    );
}

#[test]
fn a_bare_builder_uses_the_default_window() {
    let (_, viewport) = AppBuilder::new(test_pipeline())
        .widget(Column::new().boxed())
        .run_headless_once()
        .expect("one frame lays out");
    assert_eq!((viewport.width, viewport.height), (800.0, 600.0));
}

#[test]
fn n_windows_are_collected_and_the_first_opens() {
    // Multi-window is M213: the builder already holds N, the run opens the
    // first config (the rest are held, with a warning in `run`).
    let (_, viewport) = AppBuilder::new(test_pipeline())
        .widget(Column::new().boxed())
        .window(WindowConfig::default().with_size((111.0, 222.0)))
        .window(WindowConfig::default().with_size((333.0, 444.0)))
        .run_headless_once()
        .expect("one frame lays out");
    assert_eq!((viewport.width, viewport.height), (111.0, 222.0));
}
