#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]
//! M285 exit-criteria integration tests (ADR-0213): reduced-motion,
//! transparency and high-contrast conformance.
//!
//! Four claims, each executable:
//!
//! - **reduced motion skips every animation in zero frames** - every
//!   animation kind (scalar tween, color tween, spring) on every animated
//!   property completes on the first fact-aware tick, at its end value,
//!   with exactly its one mask, then idles; a mid-flight flip completes on
//!   the next frame, and the fact off still runs the full duration;
//! - **the widget canon has no ad-hoc animation math** - no widget reads a
//!   wall clock or computes elapsed time, so the M251 timeline is the
//!   canon's only motion driver, and the Canvas hands the painter the OS
//!   facts it must honor;
//! - **the high-contrast palette passes every required pair** - every pair
//!   the canon documents meets 4.5:1 (text) or 3:1 (non-text) in the
//!   variant, including the four canon failures; the default palette is
//!   unchanged and its accepted-failure set is still exactly the four;
//! - **transparency toggles the surface opacity** - the selection's
//!   translucent fill resolves to an opaque composite that paints the same
//!   color, and the off fact is the identity.

use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::Duration;

use alacer_core::Change;
use alacer_core::animation::{
    AnimatedProperty, AnimatedValue, Animation, Easing, Spring, Timeline,
};
use alacer_core::color::Color;
use alacer_core::passes::FrameReport;
use alacer_core::settings::{SettingComposer, SettingSeam};
use alacer_core::theme::{Palette, ThemeTokens};
use alacer_core::time::ManualClock;
use alacer_testing::TestHarness;
use alacer_testing::wcag::{
    ContentKind, PairStatus, audit, canonical_pairs, contrast_ratio, high_contrast_pairs,
    required_failures,
};
use alacer_widgets::{BoxedWidget as _, Canvas};

/// The vsync the frame tests advance by: 60 Hz.
const VSYNC: Duration = Duration::from_nanos(1_000_000_000 / 60);

/// Every animation kind the timeline drives.
fn every_animation() -> [Animation; 3] {
    [
        Animation::tween_f32(0.0, 1.0, Duration::from_secs(10)),
        Animation::tween_color(Color::BLACK, Color::WHITE, Duration::from_secs(10))
            .with_easing(Easing::EaseInOutCubic),
        Animation::spring(Spring::new(0.0, 100.0)),
    ]
}

/// Every animated property (each decides its own mask).
fn every_property() -> [AnimatedProperty; 4] {
    [
        AnimatedProperty::Color,
        AnimatedProperty::Opacity,
        AnimatedProperty::Transform,
        AnimatedProperty::Geometry,
    ]
}

/// Reduced motion completes every animation kind on every property on the
/// first fact-aware tick: zero elapsed frames, the end value, one mask,
/// finished, then idle.
#[test]
fn reduced_motion_completes_every_animation_in_zero_frames() {
    let clock = ManualClock::new();
    for animation in every_animation() {
        for property in every_property() {
            let mut timeline = Timeline::new();
            let id = timeline.play(property, animation);
            let frame = timeline.tick_with_reduced_motion(&clock, true);
            assert_eq!(
                frame.changed,
                property.mask(),
                "{animation:?} on {property:?} requests exactly its mask"
            );
            assert_eq!(frame.reports.len(), 1, "one report, the completing frame");
            assert_eq!(frame.reports[0].id, id);
            assert!(frame.reports[0].finished, "the frame finishes it");
            assert_eq!(
                timeline.value(id),
                Some(animation.end_value()),
                "the end value, never an intermediate frame"
            );
            assert!(timeline.is_idle(), "one tick completes it");
            let after = timeline.tick(&clock);
            assert!(after.is_idle(), "the next tick requests nothing");
            assert_eq!(after.reports, Vec::new());
        }
    }
}

/// The fact off is not the same animation: at zero elapsed time a tween is
/// at its start and still running.
#[test]
fn motion_allowed_still_starts_at_the_beginning() {
    let clock = ManualClock::new();
    let mut timeline = Timeline::new();
    let id = timeline.play(
        AnimatedProperty::Transform,
        Animation::tween_f32(0.0, 1.0, Duration::from_secs(10)),
    );
    let frame = timeline.tick_with_reduced_motion(&clock, false);
    assert!(!timeline.reduced_motion());
    assert!(!timeline.is_idle(), "the motion is allowed to run");
    assert!(
        frame.changed.is_empty(),
        "a value that did not move asks for nothing"
    );
    assert_eq!(timeline.value(id), Some(AnimatedValue::Scalar(0.0)));
}

/// Flipping the fact mid-animation completes on the very next frame, and
/// the frames before it were real intermediate frames.
#[test]
fn a_mid_flight_flip_completes_on_the_next_frame() {
    let clock = ManualClock::new();
    let mut timeline = Timeline::new();
    let id = timeline.play(
        AnimatedProperty::Opacity,
        Animation::tween_f32(0.0, 1.0, Duration::from_secs(10)),
    );
    let _ = timeline.tick(&clock);
    for _ in 0..3 {
        clock.advance(VSYNC);
        let _ = timeline.tick(&clock);
    }
    let midway = timeline.value(id).and_then(AnimatedValue::scalar).unwrap();
    assert!(
        midway > 0.0 && midway < 1.0,
        "the motion ran partway: {midway}"
    );
    assert!(!timeline.is_idle());

    let frame = timeline.tick_with_reduced_motion(&clock, true);
    assert_eq!(frame.changed, Change::PAINT);
    assert_eq!(timeline.value(id), Some(AnimatedValue::Scalar(1.0)));
    assert!(timeline.is_idle(), "the flip completes it, not slows it");
}

/// The workspace root, from this crate's manifest directory.
fn workspace_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../")
}

/// The widget canon has no ad-hoc animation math: no widget reads a wall
/// clock or derives elapsed time, so every motion runs through the M251
/// timeline (or is app paint that receives the facts). The sweep is
/// source-level, like the M286 example classification.
#[test]
fn the_widget_canon_has_no_ad_hoc_animation_math() {
    let directory = workspace_root().join("crates/alacer-widgets/src");
    let mut files = 0;
    for entry in std::fs::read_dir(&directory).expect("the widget source directory exists") {
        let path = entry.expect("a readable entry").path();
        if path.extension().and_then(std::ffi::OsStr::to_str) != Some("rs") {
            continue;
        }
        let source = std::fs::read_to_string(&path).expect("a readable widget source");
        for marker in ["Instant::", "SystemTime", "time::Instant", ".elapsed()"] {
            assert!(
                !source.contains(marker),
                "{} carries ad-hoc animation math ({marker:?}); route it through the M251 timeline",
                path.display()
            );
        }
        files += 1;
    }
    assert!(files >= 25, "the sweep read the canon: {files} files");
}

/// The facts one paint frame resolved, as the Canvas painter sees them.
type SeenFacts = (Palette, bool, bool, bool);

/// The facts the suite flips: all six OS facts, one seam.
#[expect(
    clippy::struct_excessive_bools,
    reason = "the suite's simulated OS holds the seam's facts the beats flip - the bools *are* the facts (ADR-0080's rule)"
)]
struct FixedSettings {
    dark: bool,
    reduced_motion: bool,
    high_contrast: bool,
    accent: Option<Color>,
    reduced_transparency: bool,
}

impl SettingSeam for FixedSettings {
    fn dark_mode(&self) -> bool {
        self.dark
    }
    fn reduced_motion(&self) -> bool {
        self.reduced_motion
    }
    fn high_contrast(&self) -> bool {
        self.high_contrast
    }
    fn accent_color(&self) -> Option<Color> {
        self.accent
    }
    fn reduced_transparency(&self) -> bool {
        self.reduced_transparency
    }
    fn text_scale(&self) -> Option<f32> {
        None
    }
}

/// The accessibility composition (the pattern an app follows): the palette
/// resolves the high-contrast and reduced-transparency facts, and nothing
/// else moves.
struct AccessibleComposer;

impl SettingComposer for AccessibleComposer {
    fn palette(
        &self,
        _dark: bool,
        _reduced_motion: bool,
        high_contrast: bool,
        _accent: Option<Color>,
        reduced_transparency: bool,
        _text_scale: Option<f32>,
    ) -> Palette {
        Palette::resolved(high_contrast, reduced_transparency)
    }

    fn name(&self) -> &'static str {
        "accessible"
    }
}

/// Ticks until no pass has work.
fn settle(harness: &mut TestHarness) -> FrameReport {
    for _ in 0..16 {
        let report = harness.tick();
        if report.is_idle() {
            return report;
        }
    }
    panic!("the suite's frames never settled");
}

/// The OS facts reach the widget that must honor them: a Canvas painter
/// sees the flipped reduced-motion, high-contrast and reduced-transparency
/// facts, and the composed palette is the variant the facts select.
#[test]
fn the_canvas_painter_sees_the_flipped_facts_and_the_composed_palette() {
    let _guard = alacer_core::flux::batch_test_lock();
    let mut harness = TestHarness::new(220.0, 140.0);
    let seen: Rc<RefCell<Vec<SeenFacts>>> = Rc::new(RefCell::new(Vec::new()));
    let observer = Rc::clone(&seen);
    let _ = harness.mount(
        Canvas::new("facts")
            .painter(move |ctx| {
                observer.borrow_mut().push((
                    ctx.palette(),
                    ctx.reduced_motion(),
                    ctx.high_contrast(),
                    ctx.reduced_transparency(),
                ));
            })
            .boxed(),
    );
    settle(&mut harness);
    assert_eq!(
        seen.borrow().last().copied(),
        Some((Palette::CANON, false, false, false)),
        "the canon facts and palette before any flip"
    );

    // The composition follows the two accessibility facts; the install over
    // the canon facts is the honest no-op.
    harness
        .pipeline_mut()
        .set_composer(Box::new(AccessibleComposer));
    settle(&mut harness);

    assert!(
        harness.pipeline_mut().set_settings(Box::new(FixedSettings {
            dark: false,
            reduced_motion: true,
            high_contrast: true,
            accent: None,
            reduced_transparency: true,
        })),
        "the three-fact flip lands"
    );
    settle(&mut harness);
    assert_eq!(
        seen.borrow().last().copied(),
        Some((
            Palette::HIGH_CONTRAST.with_reduced_transparency(true),
            true,
            true,
            true,
        )),
        "the widgets read the flipped facts and the composed variant"
    );
}

/// Every documented pair meets AA in the high-contrast variant, including
/// the four the canon accepts as failures; the disabled label stays exempt.
#[test]
fn the_high_contrast_palette_passes_every_required_pair() {
    let pairs = high_contrast_pairs();
    let failures = required_failures(&pairs);
    assert!(
        failures.is_empty(),
        "required high-contrast pairs below AA: {failures:?}"
    );

    let mut required = 0;
    let mut exempt = 0;
    for verdict in audit(&pairs) {
        match verdict.pair.status {
            PairStatus::Required => {
                required += 1;
                assert!(
                    verdict.meets(),
                    "{}: {:.2}:1 under {:.2}:1",
                    verdict.pair.name,
                    verdict.ratio,
                    verdict.minimum()
                );
            }
            PairStatus::Exempt(reason) => {
                exempt += 1;
                assert!(!reason.is_empty(), "an exemption needs a reason");
                assert!(
                    !verdict.meets(),
                    "{}: an exemption that passes is not exempt",
                    verdict.pair.name
                );
            }
            PairStatus::AcceptedFailure(reason) => {
                panic!(
                    "{}: still accepted in the variant: {reason}",
                    verdict.pair.name
                )
            }
        }
    }
    assert_eq!(exempt, 1, "the disabled label is the one exemption");
    assert_eq!(
        required,
        pairs.len() - exempt,
        "every non-exempt pair is required"
    );

    // The same names as the canon table: a pair means the same thing in
    // both palettes.
    let mut canon: Vec<&str> = canonical_pairs().iter().map(|pair| pair.name).collect();
    let mut variant: Vec<&str> = pairs.iter().map(|pair| pair.name).collect();
    canon.sort_unstable();
    variant.sort_unstable();
    assert_eq!(canon, variant);
}

/// The default palette is byte-identical and its audit unchanged: the
/// canon pinned, the four accepted failures still the only ones, one
/// exemption, no required failure.
#[test]
fn the_default_palette_is_unchanged() {
    let canon = Palette::CANON;
    assert_eq!(canon.surface, Color::rgb(245, 246, 248));
    assert_eq!(canon.panel, Color::rgb(255, 255, 255));
    assert_eq!(canon.accent, Color::rgb(37, 99, 235));
    assert_eq!(canon.accent_pressed, Color::rgb(29, 78, 216));
    assert_eq!(canon.selection, Color::new(37, 99, 235, 64));
    assert_eq!(canon.text, Color::rgb(15, 23, 42));
    assert_eq!(canon.text_muted, Color::rgb(100, 116, 139));
    assert_eq!(canon.border, Color::rgb(203, 213, 225));
    assert_eq!(canon.on_accent, Color::WHITE);

    assert_eq!(Palette::for_high_contrast(false), canon);
    assert_eq!(canon.with_reduced_transparency(false), canon);
    assert_eq!(Palette::resolved(false, false), canon);
    assert_eq!(ThemeTokens::default(), ThemeTokens::COMFORTABLE);
    assert_eq!(
        ThemeTokens::HIGH_CONTRAST.spacing,
        ThemeTokens::COMFORTABLE.spacing
    );

    let pairs = canonical_pairs();
    assert_eq!(
        required_failures(&pairs),
        Vec::new(),
        "the canon has no required failure"
    );
    let mut accepted: Vec<&str> = audit(&pairs)
        .iter()
        .filter(|verdict| matches!(verdict.pair.status, PairStatus::AcceptedFailure(_)))
        .map(|verdict| verdict.pair.name)
        .collect();
    accepted.sort_unstable();
    assert_eq!(
        accepted,
        [
            "border outline on panel",
            "border outline on surface",
            "menu surface on window surface",
            "muted text on surface",
        ],
        "the canon's accepted failures are pinned"
    );
    assert!(
        contrast_ratio(canon.text_muted, canon.surface) < 4.5,
        "the documented muted-text failure is still the canon's (4.40:1)"
    );
}

/// The OS transparency fact toggles the selection's opacity: off is the
/// translucent canon fill, on is an opaque composite painting the same
/// color on the surface.
#[test]
fn transparency_toggles_the_surface_opacity() {
    for palette in [Palette::CANON, Palette::HIGH_CONTRAST] {
        assert_eq!(
            palette.selection.a, 64,
            "the canon-style fill is translucent"
        );
        let opaque = palette.with_reduced_transparency(true);
        assert_eq!(opaque.selection.a, 255, "the fact makes it opaque");
        assert_eq!(
            opaque.selection,
            palette.selection.over(palette.surface),
            "the surface composite is the opaque fill"
        );
        assert_eq!(
            opaque.selection,
            alacer_testing::wcag::composite(palette.selection, palette.surface),
            "the audit's composite and the resolution agree"
        );
        assert_eq!(
            opaque.selection,
            opaque.selection.with_alpha(255),
            "nothing is left to blend"
        );
        assert_eq!(
            palette.with_reduced_transparency(false),
            palette,
            "the off fact is the identity"
        );
    }
}

/// The disabled label's exemption is honest in the variant: its ratio is
/// recorded, below AA, and exempt by WCAG's inactive-component rule.
#[test]
fn the_high_contrast_disabled_label_is_still_exempt() {
    let pairs = high_contrast_pairs();
    let disabled = pairs
        .iter()
        .find(|pair| pair.name == "disabled label on disabled fill")
        .expect("the disabled pair is documented");
    assert_eq!(disabled.kind, ContentKind::Text);
    assert!(matches!(disabled.status, PairStatus::Exempt(_)));
    let ratio = contrast_ratio(disabled.foreground, disabled.background);
    assert!(
        ratio < 4.5,
        "the exemption is honest only below AA: {ratio:.2}:1"
    );
}
