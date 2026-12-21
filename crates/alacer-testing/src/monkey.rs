//! The seeded event monkey (M176, ADR-0187): random pointer, key, IME,
//! a11y and OS-setting storms driven through the real pipeline on a
//! mounted app, with the frame's invariants checked after every event.
//!
//! The monkey is deterministic by seed: a local `xorshift64*` PRNG (no new
//! dependency) decides every event, so a failing seed replays the exact
//! storm that failed. The corpus is the seed range `SEED_BASE + index` for
//! `index` in `0..seeds`; [`MonkeyConfig::default`] runs 32 seeds of 500
//! events, `ALACER_MONKEY_SEEDS` / `ALACER_MONKEY_EVENTS` deepen it.
//!
//! Four invariants are audited after every event (and after every frame of
//! the settle that follows it):
//!
//! - **mask conservation** — every mask queued before a frame is drained by
//!   that frame (the frame's own heatmap carries it), and the arena holds no
//!   mask at all once the tree settles;
//! - **focus validity** — the focused node, when there is one, is live and
//!   focusable, and every focus candidate is live and focusable;
//! - **a11y consistency** — the tree is a well-formed tree (unique ids, one
//!   parent each, every child reachable from the root), names, values,
//!   ranges and selections are well-formed, and an ask is consumed exactly
//!   when the node advertises its kind;
//! - **arena liveness** — every child and parent link names a live node, the
//!   links agree both ways, bounds are finite and non-negative, and no live
//!   node is orphaned from the root.
//!
//! A violation is a real bug, not a flake: the audit panics with the seed,
//! the event index, the event kind and every violation it found.
//!
//! [`MonkeyMode::Keyboard`] (M286, ADR-0209) keeps the same seed, PRNG and
//! audit but draws only from the keyboard vocabulary: Tab/Shift-Tab, the
//! arrows, Enter, Space, Escape, Home, End, Backspace, Delete and typing.
//! The storm also engages and releases a modal focus scope (the dialog in
//! the mounted app) and adds three invariants: the focused node is a stop
//! of the Tab cycle from the root, a non-modal window's cycle covers every
//! enabled focusable node (fully traversable), and an engaged scope never
//! leaks (focus stays in the modal's subtree, whose own cycle is complete).

use crate::TestHarness;
use alacer_core::arena::{Arena, NodeId};
use alacer_core::color::Color;
use alacer_core::events::{
    ImeEvent, Key, KeyEvent, KeyState, Modifiers, MouseButton, PointerEvent,
};
use alacer_core::geom::{Point, Vector};
use alacer_core::inspect::{FrameSummary, InspectEvent};
use alacer_core::mask::Change;
use alacer_core::passes::FocusMove;
use alacer_core::settings::SettingSeam;
use alacer_core::trail::TrailLog;
use alacer_core::widget::{A11yAction, A11yActions, ScrollUnit, TextSelection};
use alacer_widgets::{
    BoxedWidget as _, Button, Checkbox, Column, Dialog, Label, List, Panel, Slider, Switch,
    TextInput,
};

/// The corpus's first seed: the corpus is `SEED_BASE + index`.
pub const SEED_BASE: u64 = 0x5EED_1760;

/// The default corpus size (seeds).
pub const DEFAULT_SEEDS: u32 = 32;

/// The default storm length (events per seed).
pub const DEFAULT_EVENTS: u32 = 500;

/// The settle bound: a frame count past which the tree is not converging.
const SETTLE_LIMIT: u32 = 64;

/// The viewport the monkey mounts into.
const VIEWPORT: (f32, f32) = (480.0, 640.0);

/// The monkey's event vocabulary (M286, ADR-0209).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MonkeyMode {
    /// The full storm: pointer, key, IME, a11y asks and OS-setting flips
    /// (M176, ADR-0187).
    Full,
    /// Keyboard only: key events from the keyboard vocabulary (Tab,
    /// Shift-Tab, arrows, Enter, Space, Escape, Home, End, Backspace,
    /// Delete and typing), with the modal focus scope engaged and
    /// released by the seed. No pointer event is ever drawn.
    Keyboard,
}

/// The monkey's run parameters.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MonkeyConfig {
    /// How many seeds to run.
    pub seeds: u32,
    /// How many events each seed dispatches.
    pub events: u32,
    /// Which event vocabulary the storm draws from.
    pub mode: MonkeyMode,
}

impl Default for MonkeyConfig {
    fn default() -> Self {
        Self {
            seeds: DEFAULT_SEEDS,
            events: DEFAULT_EVENTS,
            mode: MonkeyMode::Full,
        }
    }
}

impl MonkeyConfig {
    /// The M286 keyboard-only configuration: the default corpus size and
    /// storm length, drawing only keyboard events.
    #[must_use]
    pub const fn keyboard() -> Self {
        Self {
            seeds: DEFAULT_SEEDS,
            events: DEFAULT_EVENTS,
            mode: MonkeyMode::Keyboard,
        }
    }

    /// The configuration from the environment: `ALACER_MONKEY_SEEDS` and
    /// `ALACER_MONKEY_EVENTS` override the defaults when they parse as a
    /// positive count; a malformed or zero value keeps the default. The
    /// mode stays [`MonkeyMode::Full`]; callers wanting the keyboard
    /// vocabulary start from [`Self::keyboard`].
    #[must_use]
    pub fn from_env() -> Self {
        let default = Self::default();
        Self {
            seeds: env_count("ALACER_MONKEY_SEEDS").unwrap_or(default.seeds),
            events: env_count("ALACER_MONKEY_EVENTS").unwrap_or(default.events),
            mode: default.mode,
        }
    }
}

fn env_count(name: &str) -> Option<u32> {
    std::env::var(name)
        .ok()
        .and_then(|raw| raw.parse::<u32>().ok())
        .filter(|count| *count > 0)
}

/// One seed's storm, as evidence: the event mix it drew, the frames it cost,
/// and a fingerprint of the state it left.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MonkeyReport {
    /// The seed that replays this storm.
    pub seed: u64,
    /// Events dispatched.
    pub events: u32,
    /// Frames ticked (the settles' cost).
    pub ticks: u64,
    /// Pointer events dispatched.
    pub pointer_events: u64,
    /// Key events dispatched.
    pub key_events: u64,
    /// IME events dispatched.
    pub ime_events: u64,
    /// A11y asks dispatched.
    pub a11y_asks: u64,
    /// OS-setting flips attempted.
    pub setting_flips: u64,
    /// OS-setting flips the pipeline landed (a no-op flip answers `false`).
    pub landed_setting_flips: u64,
    /// Tab / Shift-Tab presses dispatched (M286).
    pub tab_events: u64,
    /// Arrow presses dispatched (M286).
    pub arrow_events: u64,
    /// Character presses that carried text (M286).
    pub typed_events: u64,
    /// Times the modal focus scope was engaged (M286).
    pub trap_engagements: u64,
    /// A hash of the final state (a11y tree, focus, arena size), so two runs
    /// of one seed can be compared without a tree dump.
    pub fingerprint: u64,
}

/// Runs the default corpus.
#[must_use]
pub fn run(config: MonkeyConfig) -> Vec<MonkeyReport> {
    (0..config.seeds)
        .map(|index| run_seed_with(SEED_BASE + u64::from(index), config.events, config.mode))
        .collect()
}

/// Runs one seed's storm: `events` events through the real pipeline on a
/// freshly mounted app.
///
/// # Panics
///
/// Panics with the seed, the event index and the violation when an
/// invariant breaks, when the tree fails to settle, or when layout refuses.
#[must_use]
pub fn run_seed(seed: u64, events: u32) -> MonkeyReport {
    run_seed_with(seed, events, MonkeyMode::Full)
}

/// Runs one seed's storm with an explicit vocabulary (M286): the same
/// seeded PRNG and the same invariant audit, drawing from `mode`'s event
/// set.
///
/// # Panics
///
/// Panics with the seed, the event index and the violation when an
/// invariant breaks, when the tree fails to settle, or when layout refuses.
#[must_use]
pub fn run_seed_with(seed: u64, events: u32, mode: MonkeyMode) -> MonkeyReport {
    let mut monkey = Monkey::new(seed, mode);
    for index in 0..events {
        let event = monkey.next_event();
        monkey.apply(&event);
        monkey.settle(index);
        monkey.audit(index, event.name());
    }
    monkey.report(events)
}

/// The local PRNG: `xorshift64*` (Marsaglia's shift triple, the `*` output
/// scramble). Deterministic by seed, dependency-free, and good enough to
/// choose among a vocabulary of events.
#[derive(Debug, Clone)]
struct MonkeyRng {
    state: u64,
}

impl MonkeyRng {
    fn new(seed: u64) -> Self {
        // A zero state is the one fixed point of xorshift; fold the seed so
        // no seed (not even 0) sticks.
        Self {
            state: seed ^ 0xA5A5_5A5A_D3C4_B2E1,
        }
    }

    fn next_u64(&mut self) -> u64 {
        let mut x = self.state;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.state = x;
        x.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }

    /// A uniform value in `0..bound`; `bound` must be positive.
    fn below(&mut self, bound: u64) -> u64 {
        if bound <= 1 {
            return 0;
        }
        self.next_u64() % bound
    }

    fn index(&mut self, bound: usize) -> usize {
        usize::try_from(self.below(u64::try_from(bound).unwrap_or(1))).unwrap_or(0)
    }

    /// A uniform fraction in `[0, 1)`.
    fn unit(&mut self) -> f32 {
        let raw = u16::try_from(self.next_u64() & 0xFFFF).unwrap_or(0);
        f32::from(raw) / f32::from(u16::MAX)
    }

    fn range(&mut self, low: f32, high: f32) -> f32 {
        low + (high - low) * self.unit()
    }

    fn chance(&mut self, percent: u64) -> bool {
        self.below(100) < percent
    }

    fn bool(&mut self) -> bool {
        self.next_u64() & 1 == 1
    }

    fn pick<T: Copy>(&mut self, options: &[T]) -> T {
        let index = self.index(options.len());
        options[index]
    }
}

/// One storm event.
#[derive(Debug, Clone)]
enum MonkeyEvent {
    Pointer(PointerEvent),
    Key(KeyEvent),
    Ime(ImeEvent),
    A11y,
    Settings(MonkeySettings),
}

impl MonkeyEvent {
    fn name(&self) -> &'static str {
        match self {
            Self::Pointer(_) => "pointer",
            Self::Key(_) => "key",
            Self::Ime(_) => "ime",
            Self::A11y => "a11y",
            Self::Settings(_) => "settings",
        }
    }
}

/// The OS facts the monkey flips: every fact the seam carries.
#[derive(Debug, Clone, Copy)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "the seam's facts are exactly independent booleans (plus the two presence facts) by domain definition; packing them would hide which OS fact is which"
)]
struct MonkeySettings {
    dark: bool,
    reduced_motion: bool,
    high_contrast: bool,
    accent: Option<Color>,
    reduced_transparency: bool,
    text_scale: Option<f32>,
}

impl SettingSeam for MonkeySettings {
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
        self.text_scale
    }
}

struct Monkey {
    harness: TestHarness,
    trail: TrailLog,
    rng: MonkeyRng,
    seed: u64,
    mode: MonkeyMode,
    /// The subtree whose focus scope the modal trap bounds (M286): the
    /// dialog's node, the scope the scoped Tab/arrow beats walk.
    modal: NodeId,
    /// The engaged trap, when the modal is up. `None` is the non-modal
    /// window: Tab walks the whole tree.
    trap: Option<NodeId>,
    settings: MonkeySettings,
    pointer_events: u64,
    key_events: u64,
    ime_events: u64,
    a11y_asks: u64,
    setting_flips: u64,
    landed_setting_flips: u64,
    tab_events: u64,
    arrow_events: u64,
    typed_events: u64,
    trap_engagements: u64,
    ticks: u64,
}

/// The text palette the IME and key storms draw from: ASCII, a combining
/// sequence, CJK, an astral emoji and an empty string (the cancel).
const TEXT_PALETTE: [&str; 8] = ["a", "ab", "é", "e\u{301}", "にほ", "日本", "🙂", ""];

/// The keyboard-only vocabulary (M286, ADR-0209): the navigation keys, the
/// activation keys, the editing keys and typing. No pointer event exists in
/// this set, and no key outside it is pressed.
const KEYBOARD_KEYS: [Key; 15] = [
    Key::Char('a'),
    Key::Char('b'),
    Key::Char(' '),
    Key::Enter,
    Key::Tab,
    Key::Space,
    Key::Escape,
    Key::ArrowLeft,
    Key::ArrowRight,
    Key::ArrowUp,
    Key::ArrowDown,
    Key::Home,
    Key::End,
    Key::Backspace,
    Key::Delete,
];

/// The keys the storm presses.
const KEYS: [Key; 15] = [
    Key::Char('a'),
    Key::Char('é'),
    Key::Char(' '),
    Key::Enter,
    Key::Backspace,
    Key::Delete,
    Key::Tab,
    Key::Space,
    Key::Escape,
    Key::ArrowLeft,
    Key::ArrowRight,
    Key::ArrowUp,
    Key::ArrowDown,
    Key::Home,
    Key::End,
];

/// One well-formed ask per advertised kind, in the bitset's order.
fn ask_for(kind: A11yActions, value: Option<&str>) -> A11yAction {
    let text = value.unwrap_or("42").to_owned();
    if kind == A11yActions::DEFAULT_PRESS {
        A11yAction::DefaultPress
    } else if kind == A11yActions::INCREMENT {
        A11yAction::Increment
    } else if kind == A11yActions::DECREMENT {
        A11yAction::Decrement
    } else if kind == A11yActions::SCROLL_UP {
        A11yAction::ScrollUp(ScrollUnit::Item)
    } else if kind == A11yActions::SCROLL_DOWN {
        A11yAction::ScrollDown(ScrollUnit::Item)
    } else if kind == A11yActions::SCROLL_LEFT {
        A11yAction::ScrollLeft(ScrollUnit::Item)
    } else if kind == A11yActions::SCROLL_RIGHT {
        A11yAction::ScrollRight(ScrollUnit::Item)
    } else if kind == A11yActions::SET_VALUE {
        A11yAction::SetValue(text)
    } else if kind == A11yActions::REPLACE_SELECTED_TEXT {
        A11yAction::ReplaceSelectedText(text)
    } else {
        A11yAction::SetTextSelection(TextSelection::new(0, 0))
    }
}

const KINDS: [A11yActions; 10] = [
    A11yActions::DEFAULT_PRESS,
    A11yActions::INCREMENT,
    A11yActions::DECREMENT,
    A11yActions::SCROLL_UP,
    A11yActions::SCROLL_DOWN,
    A11yActions::SCROLL_LEFT,
    A11yActions::SCROLL_RIGHT,
    A11yActions::SET_VALUE,
    A11yActions::REPLACE_SELECTED_TEXT,
    A11yActions::SET_TEXT_SELECTION,
];

impl Monkey {
    fn new(seed: u64, mode: MonkeyMode) -> Self {
        let mut harness = TestHarness::new(VIEWPORT.0, VIEWPORT.1);
        let modal = mount_app(&mut harness);
        let trail = harness.trail_with_cap(8192);
        let mut monkey = Self {
            harness,
            trail,
            rng: MonkeyRng::new(seed),
            seed,
            mode,
            modal,
            trap: None,
            settings: MonkeySettings {
                dark: false,
                reduced_motion: false,
                high_contrast: false,
                accent: None,
                reduced_transparency: false,
                text_scale: None,
            },
            pointer_events: 0,
            key_events: 0,
            ime_events: 0,
            a11y_asks: 0,
            setting_flips: 0,
            landed_setting_flips: 0,
            tab_events: 0,
            arrow_events: 0,
            typed_events: 0,
            trap_engagements: 0,
            ticks: 0,
        };
        monkey.settle(0);
        monkey.audit(0, "mount");
        monkey
    }

    fn report(&self, events: u32) -> MonkeyReport {
        MonkeyReport {
            seed: self.seed,
            events,
            ticks: self.ticks,
            pointer_events: self.pointer_events,
            key_events: self.key_events,
            ime_events: self.ime_events,
            a11y_asks: self.a11y_asks,
            setting_flips: self.setting_flips,
            landed_setting_flips: self.landed_setting_flips,
            tab_events: self.tab_events,
            arrow_events: self.arrow_events,
            typed_events: self.typed_events,
            trap_engagements: self.trap_engagements,
            fingerprint: self.fingerprint(),
        }
    }

    /// A FNV-1a hash of the observable final state: the a11y tree in order,
    /// the focused widget's role and name, and the live arena size. Node ids
    /// are minted from a process-global counter, so they are deliberately
    /// excluded: the fingerprint names the state, not the process's history.
    fn fingerprint(&self) -> u64 {
        let mut hash = 0xcbf2_9ce4_8422_2325_u64;
        let mut eat = |bytes: &[u8]| {
            for byte in bytes {
                hash ^= u64::from(*byte);
                hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
            }
        };
        let pipeline = self.harness.pipeline();
        if let Some(tree) = pipeline.a11y_snapshot() {
            for node in &tree.nodes {
                eat(node.role.name().as_bytes());
                eat(node.label.as_bytes());
                if let Some(value) = &node.value {
                    eat(value.as_bytes());
                }
                eat(&node.actions.bits().to_le_bytes());
                eat(&u64::try_from(node.children.len())
                    .unwrap_or(0)
                    .to_le_bytes());
                eat(&[u8::from(node.enabled)]);
            }
        }
        if let Some(focus) = pipeline.focus() {
            let widget = pipeline.arena().widget(focus);
            eat(widget.role().name().as_bytes());
            eat(widget.label().resolve().as_bytes());
        } else {
            eat(b"none");
        }
        eat(&u64::try_from(pipeline.arena().len())
            .unwrap_or(0)
            .to_le_bytes());
        hash
    }

    fn next_event(&mut self) -> MonkeyEvent {
        // The keyboard-only mode draws from the keyboard vocabulary alone:
        // no pointer, IME, a11y or settings event exists in its stream
        // (M286, ADR-0209).
        if self.mode == MonkeyMode::Keyboard {
            return MonkeyEvent::Key(self.key_event());
        }
        let roll = self.rng.below(100);
        if roll < 40 {
            MonkeyEvent::Pointer(self.pointer_event())
        } else if roll < 65 {
            MonkeyEvent::Key(self.key_event())
        } else if roll < 80 {
            MonkeyEvent::Ime(self.ime_event())
        } else if roll < 95 {
            self.a11y_event()
        } else {
            MonkeyEvent::Settings(self.settings_event())
        }
    }

    fn position(&mut self) -> Point {
        Point::new(
            self.rng.range(-20.0, VIEWPORT.0 + 20.0),
            self.rng.range(-20.0, VIEWPORT.1 + 20.0),
        )
    }

    fn button(&mut self) -> MouseButton {
        self.rng
            .pick(&[MouseButton::Left, MouseButton::Right, MouseButton::Middle])
    }

    fn pointer_event(&mut self) -> PointerEvent {
        match self.rng.below(100) {
            0..=44 => PointerEvent::Move {
                position: self.position(),
            },
            45..=64 => {
                let position = self.position();
                PointerEvent::Down {
                    position,
                    button: self.button(),
                    click_count: u8::try_from(self.rng.below(3) + 1).unwrap_or(1),
                }
            }
            65..=84 => {
                let position = self.position();
                PointerEvent::Up {
                    position,
                    button: self.button(),
                }
            }
            85..=94 => {
                let position = self.position();
                PointerEvent::Wheel {
                    delta: Vector::new(self.rng.range(-48.0, 48.0), self.rng.range(-48.0, 48.0)),
                    position,
                }
            }
            _ => PointerEvent::Leave,
        }
    }

    fn key_event(&mut self) -> KeyEvent {
        let key = if self.mode == MonkeyMode::Keyboard {
            self.rng.pick(&KEYBOARD_KEYS)
        } else {
            self.rng.pick(&KEYS)
        };
        let state = if self.rng.chance(70) {
            KeyState::Pressed
        } else {
            KeyState::Released
        };
        let modifiers = Modifiers {
            shift: self.rng.chance(20),
            control: self.rng.chance(15),
            alt: self.rng.chance(10),
            meta: self.rng.chance(10),
        };
        let text = match key {
            Key::Char(ch) if state == KeyState::Pressed => Some(ch.to_string()),
            _ => None,
        };
        KeyEvent {
            key,
            state,
            modifiers,
            text,
        }
    }

    fn ime_event(&mut self) -> ImeEvent {
        if self.rng.chance(60) {
            let text = self.rng.pick(&TEXT_PALETTE).to_owned();
            // A cursor offset is deliberately sometimes past the preedit:
            // the widget must clamp, never slice blindly.
            let cursor = if self.rng.chance(70) {
                Some(self.rng.index(text.encode_utf16().count() + 2))
            } else {
                None
            };
            ImeEvent::Preedit {
                text,
                cursor_utf16: cursor,
            }
        } else {
            ImeEvent::Commit {
                text: self.rng.pick(&TEXT_PALETTE).to_owned(),
            }
        }
    }

    /// The a11y ask: a live node from the current tree, one of the ten kinds,
    /// with the answer checked against the word the tree said. A node that
    /// advertises a kind must consume a well-formed ask of it; a node that
    /// withholds it must refuse.
    fn a11y_event(&mut self) -> MonkeyEvent {
        let (node, actions) = match self.harness.pipeline().a11y_snapshot() {
            Some(tree) if !tree.nodes.is_empty() => {
                let index = self.rng.index(tree.nodes.len());
                let node = &tree.nodes[index];
                (node.id, node.actions)
            }
            _ => (0, A11yActions::empty()),
        };
        let kind = self.rng.pick(&KINDS);
        let value = self
            .harness
            .pipeline()
            .a11y_snapshot()
            .and_then(|tree| tree.by_id(node))
            .and_then(|node| node.value.clone());
        let action = ask_for(kind, value.as_deref());
        let expected = actions.contains(kind);
        let consumed = self
            .harness
            .pipeline_mut()
            .dispatch_a11y_action(node, action.clone());
        assert_eq!(
            consumed,
            expected,
            "monkey seed {:#x}: the node {node} {} the {kind:?} ask, the door {} it",
            self.seed,
            if expected { "advertised" } else { "withheld" },
            if consumed { "answered" } else { "refused" },
        );
        MonkeyEvent::A11y
    }

    fn settings_event(&mut self) -> MonkeySettings {
        let text_scale = if self.rng.chance(40) {
            Some(self.rng.range(0.5, 2.0))
        } else {
            None
        };
        let accent = if self.rng.chance(50) {
            Some(Color::rgb(
                u8::try_from(self.rng.below(256)).unwrap_or(0),
                u8::try_from(self.rng.below(256)).unwrap_or(0),
                u8::try_from(self.rng.below(256)).unwrap_or(0),
            ))
        } else {
            None
        };
        MonkeySettings {
            dark: self.rng.bool(),
            reduced_motion: self.rng.bool(),
            high_contrast: self.rng.bool(),
            accent,
            reduced_transparency: self.rng.bool(),
            text_scale,
        }
    }

    fn apply(&mut self, event: &MonkeyEvent) {
        match event {
            MonkeyEvent::Pointer(pointer) => {
                self.pointer_events += 1;
                let _ = self.harness.pipeline_mut().dispatch_pointer(pointer);
            }
            MonkeyEvent::Key(key) => {
                self.key_events += 1;
                match key.key {
                    Key::Tab => self.tab_events += 1,
                    Key::ArrowLeft | Key::ArrowRight | Key::ArrowUp | Key::ArrowDown => {
                        self.arrow_events += 1;
                    }
                    _ => {}
                }
                if key.text.is_some() {
                    self.typed_events += 1;
                }
                // The trap is the app's door (ADR-0031): while the modal is
                // up, the navigation keys ride the scoped walk instead of the
                // unscoped Tab/ring fallback, so the scope bounds every move
                // the keyboard makes.
                if let (Some(scope), Some(movement)) = (self.trap, scoped_movement(key)) {
                    let _ = self.harness.pipeline_mut().focus_move_in(scope, movement);
                } else {
                    let _ = self.harness.pipeline_mut().dispatch_key(key);
                }
                if self.mode == MonkeyMode::Keyboard {
                    self.after_key(key);
                }
            }
            MonkeyEvent::Ime(ime) => {
                self.ime_events += 1;
                let _ = self.harness.pipeline_mut().dispatch_ime(ime);
            }
            MonkeyEvent::A11y => {
                // Dispatched (and checked) where the ask was built.
                self.a11y_asks += 1;
            }
            MonkeyEvent::Settings(settings) => {
                self.setting_flips += 1;
                self.settings = *settings;
                if self
                    .harness
                    .pipeline_mut()
                    .set_settings(Box::new(*settings))
                {
                    self.landed_setting_flips += 1;
                }
            }
        }
    }

    /// The modal lifecycle the keyboard storm draws (M286): Escape always
    /// dismisses the dialog, and otherwise the seed flips it on a 6% roll.
    /// Engaging enters the trap through the scoped door, so the first move
    /// after the modal is up is already inside its scope.
    fn after_key(&mut self, key: &KeyEvent) {
        if key.presses(&Key::Escape) {
            self.trap = None;
            return;
        }
        if !self.rng.chance(6) {
            return;
        }
        if self.trap.is_some() {
            self.trap = None;
        } else {
            self.trap = Some(self.modal);
            self.trap_engagements += 1;
            let _ = self
                .harness
                .pipeline_mut()
                .focus_move_in(self.modal, FocusMove::Next);
        }
    }

    /// Ticks until idle, auditing each frame: the masks queued before the
    /// frame are drained by it, and the invariant set holds after it.
    fn settle(&mut self, index: u32) {
        for _ in 0..SETTLE_LIMIT {
            let queued = masks(self.harness.pipeline().arena());
            let viewport = self.harness.viewport();
            let report = self
                .harness
                .pipeline_mut()
                .tick(viewport)
                .expect("the monkey's viewport is finite and non-negative");
            self.ticks += 1;
            if let Some(summary) = self.take_frame() {
                assert!(
                    summary.dirty_truncated == 0,
                    "monkey seed {:#x} event {index}: the frame heatmap truncated {} dirty nodes; \
                     the mask-conservation check would be partial",
                    self.seed,
                    summary.dirty_truncated,
                );
                for (node, mask) in &queued {
                    let drained = summary
                        .dirty
                        .iter()
                        .find(|dirty| dirty.node == *node)
                        .map(|dirty| dirty.mask)
                        .unwrap_or_default();
                    assert!(
                        drained.contains(*mask),
                        "monkey seed {:#x} event {index}: {node} queued {mask:?} but the frame \
                         drained {drained:?}",
                        self.seed,
                    );
                }
            }
            self.audit(index, "tick");
            if report.is_idle() {
                let leftover = masks(self.harness.pipeline().arena());
                assert!(
                    leftover.is_empty(),
                    "monkey seed {:#x} event {index}: the settled tree still holds masks {leftover:?}",
                    self.seed,
                );
                return;
            }
        }
        panic!(
            "monkey seed {:#x} event {index}: the tree did not settle within {SETTLE_LIMIT} frames",
            self.seed,
        );
    }

    fn take_frame(&mut self) -> Option<FrameSummary> {
        self.trail
            .drain()
            .into_iter()
            .rev()
            .find_map(|event| match event {
                InspectEvent::Frame(summary) => Some(summary),
                _ => None,
            })
    }

    fn audit(&self, index: u32, stage: &str) {
        let violations = self.violations();
        assert!(
            violations.is_empty(),
            "monkey seed {:#x} event {index} ({stage}): {}",
            self.seed,
            violations.join("; "),
        );
    }

    /// Every invariant that is a pure read of the settled state.
    fn violations(&self) -> Vec<String> {
        let mut out = Vec::new();
        let pipeline = self.harness.pipeline();
        let arena = pipeline.arena();
        Self::arena_violations(arena, &mut out);
        self.focus_violations(arena, &mut out);
        self.a11y_violations(&mut out);
        if self.mode == MonkeyMode::Keyboard {
            self.keyboard_violations(arena, &mut out);
        }
        out
    }

    /// The keyboard-only invariants (M286, ADR-0209), a pure read of the
    /// settled state:
    ///
    /// - the focused node, when there is one, is a stop of the Tab cycle
    ///   from the root (the enabled candidates in pre-order);
    /// - a non-modal window is fully traversable: the Tab cycle covers
    ///   every enabled focusable node in the arena, so nothing is
    ///   unreachable from the root;
    /// - an engaged modal never leaks: focus stays in its subtree, and the
    ///   trap's own cycle covers every enabled candidate in the scope.
    fn keyboard_violations(&self, arena: &Arena, out: &mut Vec<String>) {
        let pipeline = self.harness.pipeline();
        let cycle: Vec<NodeId> = pipeline
            .focusables()
            .iter()
            .copied()
            .filter(|id| arena.widget(*id).enabled())
            .collect();
        let mut seen: Vec<NodeId> = Vec::new();
        for candidate in &cycle {
            if seen.contains(candidate) {
                out.push(format!("the Tab cycle lists {candidate} twice"));
            }
            seen.push(*candidate);
        }
        let arena_stops = enabled_focusables(arena);
        if self.trap.is_none() && cycle.len() != arena_stops.len() {
            out.push(format!(
                "the non-modal Tab cycle has {} stops but the arena has {} enabled focusable nodes \
                 (unreachable from the root)",
                cycle.len(),
                arena_stops.len()
            ));
        }
        if let Some(focus) = pipeline.focus() {
            if !cycle.contains(&focus) {
                out.push(format!(
                    "focus {focus} is not reachable by Tab from the root"
                ));
            }
            if let Some(scope) = self.trap {
                if !in_scope(arena, focus, scope) {
                    out.push(format!(
                        "focus {focus} leaked out of the modal scope {scope}"
                    ));
                }
                let in_trap = arena_stops
                    .iter()
                    .filter(|id| in_scope(arena, **id, scope))
                    .count();
                let trap_cycle = cycle
                    .iter()
                    .filter(|id| in_scope(arena, **id, scope))
                    .count();
                if trap_cycle != in_trap {
                    out.push(format!(
                        "the trap's Tab cycle has {trap_cycle} stops but its scope holds \
                         {in_trap} enabled focusable nodes"
                    ));
                }
            }
        }
    }

    fn arena_violations(arena: &Arena, out: &mut Vec<String>) {
        if let Some(root) = arena.root() {
            if !arena.is_live(root) {
                out.push(format!("root {root} is not live"));
            } else if arena.parent(root).is_some() {
                out.push(format!("root {root} has a parent"));
            }
        }
        let mut visited = 0_u64;
        let mut local = Vec::new();
        arena.for_each_pre_order(&mut |id, slot| {
            visited += 1;
            let mut seen = Vec::new();
            for child in &slot.children {
                if seen.contains(child) {
                    local.push(format!("{id} lists child {child} twice"));
                }
                seen.push(*child);
                if !arena.is_live(*child) {
                    local.push(format!("{id} has dead child {child}"));
                } else if arena.parent(*child) != Some(id) {
                    local.push(format!("{id} lists {child} but {child}'s parent disagrees"));
                }
            }
            if let Some(parent) = slot.parent
                && !arena.is_live(parent)
            {
                local.push(format!("{id} has dead parent {parent}"));
            }
            if let Some(bounds) = slot.bounds {
                let malformed = !alacer_core::geom::rect_is_finite(bounds)
                    || bounds.size.width < 0.0
                    || bounds.size.height < 0.0;
                if malformed {
                    local.push(format!("{id} has malformed bounds {bounds:?}"));
                }
            }
        });
        out.extend(local);
        let live = u64::try_from(arena.len()).unwrap_or(0);
        if visited != live {
            out.push(format!(
                "{live} live nodes but only {visited} reachable from the root (orphans)"
            ));
        }
    }

    fn focus_violations(&self, arena: &Arena, out: &mut Vec<String>) {
        let pipeline = self.harness.pipeline();
        if let Some(focus) = pipeline.focus() {
            if !arena.is_live(focus) {
                out.push(format!("focus {focus} is not live"));
            } else if !arena.widget(focus).focusable() {
                out.push(format!("focus {focus} is not focusable"));
            }
        }
        for candidate in pipeline.focusables() {
            if !arena.is_live(*candidate) {
                out.push(format!("focus candidate {candidate} is not live"));
            } else if !arena.widget(*candidate).focusable() {
                out.push(format!("focus candidate {candidate} is not focusable"));
            }
        }
    }

    fn a11y_violations(&self, out: &mut Vec<String>) {
        let Some(tree) = self.harness.pipeline().a11y_snapshot() else {
            out.push("no a11y snapshot after a settled frame".to_owned());
            return;
        };
        let mut ids = Vec::with_capacity(tree.nodes.len());
        for node in &tree.nodes {
            if ids.contains(&node.id) {
                out.push(format!("duplicate a11y id {}", node.id));
            }
            ids.push(node.id);
            if node.role.requires_name() && node.label.trim().is_empty() {
                out.push(format!("unnamed {} (id {})", node.role, node.id));
            }
            if let Some(bounds) = node.bounds {
                let malformed = !alacer_core::geom::rect_is_finite(bounds)
                    || bounds.size.width < 0.0
                    || bounds.size.height < 0.0;
                if malformed {
                    out.push(format!("{} has malformed bounds {bounds:?}", node.id));
                }
            }
            if let Some(value) = node.numeric_value
                && !value.is_finite()
            {
                out.push(format!("{} announces non-finite value {value}", node.id));
            }
            if let Some(range) = node.value_range {
                if !range.min.is_finite() || !range.max.is_finite() || range.min > range.max {
                    out.push(format!("{} has malformed range {range:?}", node.id));
                }
                if let Some(step) = range.step {
                    let malformed = !step.is_finite() || step <= 0.0;
                    if malformed {
                        out.push(format!("{} has malformed step {step}", node.id));
                    }
                }
            }
            if let Some(selection) = node.selection {
                let (start, end) = selection.normalized();
                if start > end {
                    out.push(format!("{} has inverted selection {selection:?}", node.id));
                }
                match &node.value {
                    Some(value) => {
                        let len = value.encode_utf16().count();
                        if end > len {
                            out.push(format!("{} selects {end} of a {len}-unit value", node.id));
                        }
                    }
                    None => out.push(format!("{} carries a selection without a value", node.id)),
                }
            }
        }
        let mut parents = vec![0_usize; ids.len()];
        for node in &tree.nodes {
            for child in &node.children {
                let Some(position) = ids.iter().position(|id| id == child) else {
                    out.push(format!("{} lists unknown child {child}", node.id));
                    continue;
                };
                parents[position] += 1;
            }
        }
        match tree.root {
            None if tree.nodes.is_empty() => {}
            None => out.push("a non-empty a11y tree names no root".to_owned()),
            Some(root) => {
                let Some(root_position) = ids.iter().position(|id| *id == root) else {
                    out.push(format!("a11y root {root} is not in the tree"));
                    return;
                };
                if parents[root_position] != 0 {
                    out.push(format!("a11y root {root} is somebody's child"));
                }
                for (position, count) in parents.iter().enumerate() {
                    if position != root_position && *count != 1 {
                        out.push(format!(
                            "a11y node {} has {count} parents (expected exactly one)",
                            ids[position]
                        ));
                    }
                }
                if tree.walk(Some(root)).len() != tree.nodes.len() {
                    out.push(format!(
                        "a11y walk reaches {} of {} nodes",
                        tree.walk(Some(root)).len(),
                        tree.nodes.len()
                    ));
                }
            }
        }
    }
}

/// The app under the storm: a canon of controls whose doors answer the
/// whole ask vocabulary, a text field (single and multiline) for the key
/// and IME storms, a scrollable list, a modal dialog (the focus-trap scope
/// the keyboard storm engages), and reports that answer nothing. Returns
/// the dialog's node.
fn mount_app(harness: &mut TestHarness) -> NodeId {
    let root = harness.mount(Column::new().gap(6.0).boxed());
    let _ = harness.add_child(root, Button::new("Save").boxed());
    let _ = harness.add_child(root, Checkbox::new("Bold").boxed());
    let _ = harness.add_child(root, Switch::new("Wi-Fi").boxed());
    let _ = harness.add_child(root, Slider::new("Volume", 0.0, 100.0).boxed());
    let _ = harness.add_child(root, TextInput::new("Name").boxed());
    let _ = harness.add_child(root, TextInput::new("Notes").multiline().boxed());
    let list = harness.add_child(root, List::new(120.0).boxed());
    for _ in 0..6 {
        let _ = harness.add_child(list, Panel::new(24.0, Color::rgb(59, 130, 246)).boxed());
    }
    let _ = harness.add_child(root, Label::new("Monkey").boxed());
    // The modal's subtree is the trap's scope: its controls are ordinary
    // candidates of the unscoped walk, bounded away only while the dialog
    // is up.
    let modal = harness.add_child(root, Dialog::new("Modal").gap(4.0).boxed());
    let _ = harness.add_child(modal, TextInput::new("Recipient").boxed());
    let _ = harness.add_child(modal, Checkbox::new("Notify").boxed());
    let _ = harness.add_child(modal, Button::new("Send").boxed());
    modal
}

/// The navigation move a key names while the modal trap is up, or `None`
/// when the key belongs to the focused widget instead.
///
/// Tab is the trap's key in every modifier state: a modal that let
/// `Ctrl+Tab` fall through to the unscoped cycle would leak on exactly the
/// chord a window manager or the app also uses. The arrows are the walk's
/// only when they are plain or Shift-held (caret selection and word hops
/// stay the widget's vocabulary).
fn scoped_movement(event: &KeyEvent) -> Option<FocusMove> {
    if event.state != KeyState::Pressed {
        return None;
    }
    let chord = event.modifiers.shift
        || event.modifiers.control
        || event.modifiers.alt
        || event.modifiers.meta;
    match event.key {
        Key::Tab if event.modifiers.shift => Some(FocusMove::Prev),
        Key::Tab => Some(FocusMove::Next),
        Key::ArrowLeft if !chord => Some(FocusMove::Left),
        Key::ArrowRight if !chord => Some(FocusMove::Right),
        Key::ArrowUp if !chord => Some(FocusMove::Up),
        Key::ArrowDown if !chord => Some(FocusMove::Down),
        _ => None,
    }
}

/// `node` is in the subtree rooted at `scope`.
fn in_scope(arena: &Arena, node: NodeId, scope: NodeId) -> bool {
    let mut up = Some(node);
    while let Some(current) = up {
        if current == scope {
            return true;
        }
        up = arena.parent(current);
    }
    false
}

/// Every enabled focusable node in the reachable tree, in pre-order.
fn enabled_focusables(arena: &Arena) -> Vec<NodeId> {
    let mut out = Vec::new();
    arena.for_each_pre_order(&mut |id, slot| {
        if slot.widget().focusable() && slot.widget().enabled() {
            out.push(id);
        }
    });
    out
}

/// Every non-empty mask in the reachable tree, in paint order.
fn masks(arena: &Arena) -> Vec<(NodeId, Change)> {
    let mut out = Vec::new();
    arena.for_each_pre_order(&mut |id, slot| {
        if !slot.mask.is_empty() {
            out.push((id, slot.mask));
        }
    });
    out
}
