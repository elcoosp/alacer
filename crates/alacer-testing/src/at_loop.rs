//! Scripted AT-loop regression suites (M283, ADR-0212).
//!
//! A live screen-reader finding is a sentence about what an assistive
//! technology read or asked: "the error on the name field was never
//! announced", "the menu closed after the first arrow". This module is
//! where that sentence lands as **data**: an [`AtScript`] is a fixture
//! name and an ordered list of [`Step`]s, each step carrying its own
//! expectation. [`run`] mounts the fixture on the real pass pipeline and
//! drives the steps through the real a11y sink, focus funnel and action
//! door, so a finding keeps regressing headlessly long after the live
//! session that found it is gone.
//!
//! The format is deliberately small and declarative:
//!
//! - [`Locator`] names a node the way an AT does: a role, a substring of
//!   the accessible name, and (for unnamed siblings such as table rows)
//!   an ordinal.
//! - [`Facts`] is the set of tree properties a step asserts. Every field
//!   is optional; `None` means "the AT did not check this here", never a
//!   guessed default.
//! - [`Step`] is one AT act: walk (`Tab`), focus, read, type, press,
//!   invoke an advertised ask, an app-side declaration through the mutate
//!   seam, an announcement (`Announce`, its duplicate `AnnounceDuplicate`,
//!   a rapid `AnnounceSequence`, or `ClearAnnouncement`), or a trap walk.
//!
//! The five scripts in [`SCRIPTS`] are the patterns the live matrices
//! walk (form, menu, dialog, table, list). They assert the tree facts an
//! AT consumes, never widget internals: the same snapshot the AccessKit
//! sink converts, the same focus the pipeline resolves, the same action
//! word the wire advertises. The workflow that turns a new live finding
//! into a step is `docs/production/at-regression.md`.

use crate::TestHarness;
use alacer_a11y::{AccessKitSink, find_in_update, map_announcement_role, map_live};
use alacer_core::Change;
use alacer_core::announce::{ANNOUNCEMENT_NODE_HASH, Politeness};
use alacer_core::events::Key;
use alacer_core::passes::{FocusMove, FocusMoveOutcome, TreeNode};
use alacer_core::widget::{
    A11yAction, A11yActions, InvalidKind, Role, ScrollUnit, SortDirection, TableSlot,
    TextSelection, ToggleState,
};
use alacer_widgets::{
    BoxedWidget as _, Button, Column, ColumnHeader, Dialog, Label, List, Menu, MenuBar, MenuItem,
    Table, TableCell, TableRow, TextInput,
};

/// The viewport every script runs in: tall enough for the five fixtures,
/// narrow enough that the list scrolls.
const VIEWPORT_WIDTH: f32 = 420.0;
/// The viewport height (see [`VIEWPORT_WIDTH`]).
const VIEWPORT_HEIGHT: f32 = 480.0;

/// The list fixture's content height: taller than its viewport, so the
/// scroll asks have a span to travel.
const LIST_CONTENT_HEIGHT: f32 = 480.0;
/// The list fixture's viewport height.
const LIST_VIEWPORT_HEIGHT: f32 = 160.0;

/// The text tier's three asks: a writable field's word. Spelled from bits
/// because `BitOr` is not const (the script table is a static).
const TEXT_WRITES: A11yActions = A11yActions::from_bits_truncate(
    A11yActions::SET_VALUE.bits()
        | A11yActions::REPLACE_SELECTED_TEXT.bits()
        | A11yActions::SET_TEXT_SELECTION.bits(),
);

/// The scroll tier's six asks: a scroll area's word, spelled from bits.
const SCROLL_ASKS: A11yActions = A11yActions::from_bits_truncate(
    A11yActions::SCROLL_UP.bits()
        | A11yActions::SCROLL_DOWN.bits()
        | A11yActions::SCROLL_LEFT.bits()
        | A11yActions::SCROLL_RIGHT.bits()
        | A11yActions::INCREMENT.bits()
        | A11yActions::DECREMENT.bits(),
);

/// A node named the way an AT names it: semantic role, a substring of the
/// accessible name (case-insensitive, the `TreeSnapshot::find` rule), and
/// the ordinal among the matches for unnamed siblings.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Locator {
    /// The semantic role the AT read.
    pub role: Role,
    /// A substring of the accessible name; `""` matches every node of the
    /// role (the query funnel's own empty-needle rule).
    pub name: &'static str,
    /// Which match, in tree order (rows and other unnamed members share a
    /// role and an empty name).
    pub nth: usize,
}

impl Locator {
    /// The first node with `role` whose name contains `name`.
    #[must_use]
    pub const fn new(role: Role, name: &'static str) -> Self {
        Self { role, name, nth: 0 }
    }

    /// The `nth` node with `role` whose name contains `name` (tree order).
    #[must_use]
    pub const fn nth(role: Role, name: &'static str, nth: usize) -> Self {
        Self { role, name, nth }
    }

    /// Resolves the locator on the current snapshot; the error is the
    /// AT's own "I could not find it" sentence.
    fn resolve(self, harness: &TestHarness) -> Result<TreeNode, String> {
        let tree = harness
            .pipeline()
            .a11y_snapshot()
            .ok_or_else(|| "no a11y tree resolved".to_owned())?;
        tree.find_all(self.role, self.name)
            .get(self.nth)
            .map(|node| (*node).clone())
            .ok_or_else(|| {
                format!(
                    "no {:?} named {:?} at index {} in the resolved tree",
                    self.role, self.name, self.nth
                )
            })
    }
}

/// The tree facts one step asserts. Every field is optional: `None` is
/// "not checked", `Some` is the exact expected value.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Facts {
    /// The node's exposed value (editable widgets: their text).
    pub value: Option<&'static str>,
    /// The toggle state.
    pub toggled: Option<ToggleState>,
    /// The collection member's pick.
    pub selected: Option<bool>,
    /// The disclosure's open word.
    pub expanded: Option<bool>,
    /// The invalid word, when the AT expects one.
    pub invalid: Option<InvalidKind>,
    /// Whether the AT expects the invalid word to be absent.
    pub invalid_absent: bool,
    /// The required word.
    pub required: Option<bool>,
    /// The read-only word.
    pub read_only: Option<bool>,
    /// The number behind the spoken value.
    pub numeric_value: Option<f64>,
    /// The sorted column's order.
    pub sort_direction: Option<SortDirection>,
    /// The member's place in its set.
    pub position_in_set: Option<usize>,
    /// The set's declared size.
    pub size_of_set: Option<usize>,
    /// The nested member's depth.
    pub level: Option<usize>,
    /// The live region's politeness.
    pub live: Option<Politeness>,
    /// The number of children (the "items" in a menu, the cells in a row).
    pub children: Option<usize>,
    /// The availability word.
    pub enabled: Option<bool>,
    /// The table family's grid slot (table geometry, header column, cell).
    pub table_slot: Option<TableSlot>,
    /// The vertical scroll offset the tree carries.
    pub scroll_offset: Option<f32>,
    /// The exact action word the node advertises.
    pub advertises: Option<A11yActions>,
}

impl Facts {
    /// No expectations: the AT reached the node and checked nothing more.
    pub const NONE: Self = Self {
        value: None,
        toggled: None,
        selected: None,
        expanded: None,
        invalid: None,
        invalid_absent: false,
        required: None,
        read_only: None,
        numeric_value: None,
        sort_direction: None,
        position_in_set: None,
        size_of_set: None,
        level: None,
        live: None,
        children: None,
        enabled: None,
        table_slot: None,
        scroll_offset: None,
        advertises: None,
    };

    /// Checks every expectation against `node`, naming the first miss.
    #[expect(
        clippy::too_many_lines,
        reason = "one flat comparison per AccessKit property; splitting it would scatter one AT read across helpers"
    )]
    fn check(self, node: &TreeNode) -> Result<(), String> {
        let name = &node.label;
        if let Some(expected) = self.value
            && node.value.as_deref() != Some(expected)
        {
            return Err(format!(
                "{name:?}: value {:?}, expected {expected:?}",
                node.value
            ));
        }
        if let Some(expected) = self.toggled
            && node.toggled != Some(expected)
        {
            return Err(format!(
                "{name:?}: toggled {:?}, expected {expected:?}",
                node.toggled
            ));
        }
        if let Some(expected) = self.selected
            && node.selected != Some(expected)
        {
            return Err(format!(
                "{name:?}: selected {:?}, expected {expected:?}",
                node.selected
            ));
        }
        if let Some(expected) = self.expanded
            && node.expanded != Some(expected)
        {
            return Err(format!(
                "{name:?}: expanded {:?}, expected {expected:?}",
                node.expanded
            ));
        }
        if let Some(expected) = self.invalid
            && node.invalid != Some(expected)
        {
            return Err(format!(
                "{name:?}: invalid {:?}, expected {expected:?}",
                node.invalid
            ));
        }
        if self.invalid_absent && node.invalid.is_some() {
            return Err(format!(
                "{name:?}: invalid {:?}, expected the honest absence",
                node.invalid
            ));
        }
        if let Some(expected) = self.required
            && node.required != expected
        {
            return Err(format!(
                "{name:?}: required {}, expected {expected}",
                node.required
            ));
        }
        if let Some(expected) = self.read_only
            && node.read_only != expected
        {
            return Err(format!(
                "{name:?}: read_only {}, expected {expected}",
                node.read_only
            ));
        }
        if let Some(expected) = self.numeric_value
            && node
                .numeric_value
                .is_none_or(|actual| (actual - expected).abs() > f64::EPSILON)
        {
            return Err(format!(
                "{name:?}: numeric_value {:?}, expected {expected}",
                node.numeric_value
            ));
        }
        if let Some(expected) = self.sort_direction
            && node.sort_direction != Some(expected)
        {
            return Err(format!(
                "{name:?}: sort_direction {:?}, expected {expected:?}",
                node.sort_direction
            ));
        }
        if let Some(expected) = self.position_in_set
            && node.position_in_set != Some(expected)
        {
            return Err(format!(
                "{name:?}: position_in_set {:?}, expected {expected}",
                node.position_in_set
            ));
        }
        if let Some(expected) = self.size_of_set
            && node.size_of_set != Some(expected)
        {
            return Err(format!(
                "{name:?}: size_of_set {:?}, expected {expected}",
                node.size_of_set
            ));
        }
        if let Some(expected) = self.level
            && node.level != Some(expected)
        {
            return Err(format!(
                "{name:?}: level {:?}, expected {expected}",
                node.level
            ));
        }
        if let Some(expected) = self.live
            && node.live != Some(expected)
        {
            return Err(format!(
                "{name:?}: live {:?}, expected {expected:?}",
                node.live
            ));
        }
        if let Some(expected) = self.children
            && node.children.len() != expected
        {
            return Err(format!(
                "{name:?}: {} children, expected {expected}",
                node.children.len()
            ));
        }
        if let Some(expected) = self.enabled
            && node.enabled != expected
        {
            return Err(format!(
                "{name:?}: enabled {}, expected {expected}",
                node.enabled
            ));
        }
        if let Some(expected) = self.table_slot
            && node.table_slot != Some(expected)
        {
            return Err(format!(
                "{name:?}: table_slot {:?}, expected {expected:?}",
                node.table_slot
            ));
        }
        if let Some(expected) = self.scroll_offset {
            let actual = node
                .scroll_position
                .and_then(|position| position.vertical)
                .map(|axis| axis.offset);
            if actual.is_none_or(|actual| (actual - expected).abs() > f32::EPSILON) {
                return Err(format!(
                    "{name:?}: scroll offset {actual:?}, expected {expected}"
                ));
            }
        }
        if let Some(expected) = self.advertises
            && node.actions != expected
        {
            return Err(format!(
                "{name:?}: advertises {:?}, expected {expected:?}",
                node.actions
            ));
        }
        Ok(())
    }
}

/// One ask the AT can send, in the core vocabulary (the platform's mapping
/// onto these is the `at_action_loop` suite's contract).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Ask {
    /// The default press.
    Press,
    /// A value step up.
    Increment,
    /// A value step down.
    Decrement,
    /// Travel up by `unit`.
    ScrollUp(ScrollUnit),
    /// Travel down by `unit`.
    ScrollDown(ScrollUnit),
    /// Travel left by `unit`.
    ScrollLeft(ScrollUnit),
    /// Travel right by `unit`.
    ScrollRight(ScrollUnit),
    /// Write the whole value.
    SetValue(&'static str),
    /// Write over the selection.
    ReplaceSelectedText(&'static str),
    /// Move the selection to `[start, end)` UTF-16 units.
    SetTextSelection(usize, usize),
}

impl Ask {
    /// The core action this ask spells.
    fn action(self) -> A11yAction {
        match self {
            Self::Press => A11yAction::DefaultPress,
            Self::Increment => A11yAction::Increment,
            Self::Decrement => A11yAction::Decrement,
            Self::ScrollUp(unit) => A11yAction::ScrollUp(unit),
            Self::ScrollDown(unit) => A11yAction::ScrollDown(unit),
            Self::ScrollLeft(unit) => A11yAction::ScrollLeft(unit),
            Self::ScrollRight(unit) => A11yAction::ScrollRight(unit),
            Self::SetValue(value) => A11yAction::SetValue(value.to_owned()),
            Self::ReplaceSelectedText(value) => A11yAction::ReplaceSelectedText(value.to_owned()),
            Self::SetTextSelection(start, end) => {
                A11yAction::SetTextSelection(TextSelection::new(start, end))
            }
        }
    }

    /// The action-word bit this ask belongs to.
    fn kind(self) -> A11yActions {
        self.action().advertises()
    }
}

/// An app-side declaration: the write the app shell reconciles through the
/// mutate seam after it reads the AT's ask (the `PAINT | A11Y` request the
/// re-announcement pays for).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Fact {
    /// The field's invalid word (`None` clears it).
    Invalid(Option<InvalidKind>),
    /// The column's sort order (`None` clears it).
    Sort(Option<SortDirection>),
    /// The row's pick.
    Selected(bool),
}

impl Fact {
    /// Applies the declaration to `node`; whether the word moved.
    fn apply(self, harness: &mut TestHarness, node: alacer_core::NodeId) -> bool {
        let mut guard = harness.pipeline_mut().arena_mut().mutate(node);
        let moved = match self {
            Self::Invalid(word) => guard
                .widget_mut()
                .as_any_mut()
                .downcast_mut::<TextInput>()
                .is_some_and(|field| field.set_invalid(word)),
            Self::Sort(word) => guard
                .widget_mut()
                .as_any_mut()
                .downcast_mut::<ColumnHeader>()
                .is_some_and(|header| header.set_sort(word)),
            Self::Selected(word) => guard
                .widget_mut()
                .as_any_mut()
                .downcast_mut::<TableRow>()
                .is_some_and(|row| row.set_selected(Some(word))),
        };
        if moved {
            guard.request(Change::PAINT.union(Change::A11Y));
        }
        drop(guard);
        harness.settle();
        moved
    }
}

/// One scripted AT act with its expectation.
#[derive(Debug, Clone, Copy)]
pub enum Step {
    /// Press Tab and expect the walk to land on the locator.
    Tab(Locator),
    /// Focus the locator through the pipeline's focus door.
    Focus(Locator),
    /// Walk one candidate inside `scope` (the modal's trap) and expect `to`.
    Trap {
        /// The subtree root the walk is bounded to.
        scope: Locator,
        /// The expected landing.
        to: Locator,
    },
    /// Read the locator's node and assert the facts.
    Read {
        /// The node the AT reads.
        at: Locator,
        /// What the AT expects to hear.
        facts: Facts,
    },
    /// Type text into the focused widget.
    Type(&'static str),
    /// Press one key on the focused widget.
    Key(Key),
    /// Invoke an ask: the word must advertise it exactly when `lands` says
    /// the door answers, and the door must answer accordingly.
    Invoke {
        /// The node the ask targets.
        at: Locator,
        /// The ask.
        ask: Ask,
        /// Whether the AT expects the door to consume it.
        lands: bool,
    },
    /// Reconcile an app-side declaration through the mutate seam.
    Declare {
        /// The node whose word moves.
        at: Locator,
        /// The declaration.
        fact: Fact,
    },
    /// Announce text through the handler route and expect the live region to
    /// carry it, with the politeness.
    Announce {
        /// The spoken text.
        text: &'static str,
        /// The `aria-live` priority.
        politeness: Politeness,
    },
    /// Announce the text the region already carries again and expect it to
    /// collapse: no a11y update, no second spoken fact (M287's dedup, keyed
    /// on the `(text, politeness)` pair).
    AnnounceDuplicate {
        /// The repeated text.
        text: &'static str,
        /// The repeated priority.
        politeness: Politeness,
    },
    /// Queue several announcements before one settle: the frame's batch
    /// drains last-write-wins, so the region ends with the final act.
    AnnounceSequence {
        /// The acts, oldest first; the last one is the survivor.
        acts: &'static [(&'static str, Politeness)],
    },
    /// Clear the reserved region's content and expect the node to re-emit
    /// with an empty name (the dedup pair is forgotten with it).
    ClearAnnouncement,
}

/// The fixture's arena id for `at` (the mutate seam and the focus door take
/// arena ids; the AT addresses wire ids).
fn arena_id(
    handles: &[(Locator, alacer_core::NodeId)],
    at: Locator,
) -> Result<alacer_core::NodeId, String> {
    handles
        .iter()
        .find_map(|(locator, id)| (*locator == at).then_some(*id))
        .ok_or_else(|| {
            format!(
                "no arena handle for {:?} {:?}: the fixture must mount it",
                at.role, at.name
            )
        })
}

/// The reserved announcement region in the resolved tree (M287: the same
/// node the sink converts, read as the AT reads it).
fn region_node(harness: &TestHarness) -> Result<TreeNode, String> {
    harness
        .pipeline()
        .a11y_snapshot()
        .and_then(|tree| tree.by_id(ANNOUNCEMENT_NODE_HASH))
        .cloned()
        .ok_or_else(|| "the announcement region is missing".to_owned())
}

/// How many AccessKit updates the sink has produced: the re-emit probe the
/// dedup and clear steps read (`0` if the harness's sink is not the
/// AccessKit one, which no real harness cuts).
fn a11y_update_count(harness: &mut TestHarness) -> u64 {
    harness
        .pipeline_mut()
        .a11y_sink_mut()
        .as_any_mut()
        .and_then(|any| any.downcast_mut::<AccessKitSink>())
        .map_or(0, |sink| sink.update_count())
}

/// The announcement policy the region carries (M287): the politeness and
/// the words derived from it (`atomic`, `relevant`), read off the pipeline's
/// last announcement.
fn check_policy(harness: &TestHarness, politeness: Politeness) -> Result<(), String> {
    let announcement = harness
        .pipeline()
        .announcement()
        .ok_or_else(|| "the region carries no announcement".to_owned())?;
    if announcement.politeness != politeness {
        return Err(format!(
            "the policy says {:?}, expected {politeness:?}",
            announcement.politeness
        ));
    }
    if announcement.atomic() != politeness.atomic() {
        return Err(format!(
            "atomic is {}, expected {}",
            announcement.atomic(),
            politeness.atomic()
        ));
    }
    if announcement.relevance() != politeness.relevance() {
        return Err(format!(
            "relevant is {:?}, expected {:?}",
            announcement.relevance(),
            politeness.relevance()
        ));
    }
    Ok(())
}

/// The AccessKit words the AT consumes from the region (M287): the `Live`
/// property, the ARIA role pairing and the `LiveAtomic` flag. `aria-relevant`
/// has no AccessKit 0.25.2 property, so it is checked through the policy
/// ([`check_policy`]) instead.
fn check_region_accesskit(harness: &mut TestHarness, politeness: Politeness) -> Result<(), String> {
    let sink = harness
        .pipeline_mut()
        .a11y_sink_mut()
        .as_any_mut()
        .and_then(|any| any.downcast_mut::<AccessKitSink>())
        .ok_or_else(|| "the harness's a11y sink is not the AccessKit sink".to_owned())?;
    let update = sink
        .last_update()
        .ok_or_else(|| "the AccessKit sink produced no update".to_owned())?;
    let node = find_in_update(update, ANNOUNCEMENT_NODE_HASH)
        .ok_or_else(|| "the announcement region is missing from the last update".to_owned())?;
    if node.live() != Some(map_live(politeness)) {
        return Err(format!(
            "AccessKit Live is {:?}, expected {politeness:?}",
            node.live()
        ));
    }
    if node.role() != map_announcement_role(politeness) {
        return Err(format!(
            "AccessKit role is {:?}, expected {:?}",
            node.role(),
            map_announcement_role(politeness)
        ));
    }
    if node.is_live_atomic() != politeness.atomic() {
        return Err(format!(
            "AccessKit LiveAtomic is {}, expected {}",
            node.is_live_atomic(),
            politeness.atomic()
        ));
    }
    Ok(())
}

impl Step {
    /// Runs one step on the harness, naming the first miss. `handles` is the
    /// fixture's arena-id table: the mutate seam takes an arena id, while the
    /// AT only ever knows the snapshot's wire id.
    #[expect(
        clippy::too_many_lines,
        reason = "one flat match over the script vocabulary, one arm per AT act; splitting it would scatter the format's contract across helpers"
    )]
    fn run(
        self,
        harness: &mut TestHarness,
        handles: &[(Locator, alacer_core::NodeId)],
    ) -> Result<(), String> {
        match self {
            Self::Tab(at) => {
                let expected = arena_id(handles, at)?;
                harness.press_key(Key::Tab);
                let focus = harness.pipeline().focus();
                if focus != Some(expected) {
                    return Err(format!(
                        "Tab landed on {focus:?}, expected {expected:?} ({:?} {:?})",
                        at.role, at.name
                    ));
                }
                Ok(())
            }
            Self::Focus(at) => {
                let expected = arena_id(handles, at)?;
                harness.pipeline_mut().request_focus(expected);
                harness.settle();
                let focus = harness.pipeline().focus();
                if focus != Some(expected) {
                    return Err(format!(
                        "focus is {focus:?} after focusing {:?}, expected {expected:?}",
                        at.name
                    ));
                }
                Ok(())
            }
            Self::Trap { scope, to } => {
                let scope = arena_id(handles, scope)?;
                let expected = arena_id(handles, to)?;
                let outcome = harness.pipeline_mut().focus_move_in(scope, FocusMove::Next);
                harness.settle();
                match outcome {
                    FocusMoveOutcome::Moved(landing) if landing.to == expected => Ok(()),
                    other => Err(format!(
                        "the trap under {scope:?} answered {other:?}, expected a move to {expected:?}"
                    )),
                }
            }
            Self::Read { at, facts } => {
                let node = at.resolve(harness)?;
                facts.check(&node)
            }
            Self::Type(text) => {
                harness.type_text(text);
                Ok(())
            }
            Self::Key(key) => {
                harness.press_key(key);
                Ok(())
            }
            Self::Invoke { at, ask, lands } => {
                let node = at.resolve(harness)?;
                let kind = ask.kind();
                let advertised = node.actions.contains(kind);
                if advertised != lands {
                    return Err(format!(
                        "{:?} advertises {:?} = {advertised}, expected {lands}",
                        node.label, kind
                    ));
                }
                let consumed = harness.act_at(node.id, ask.action());
                if consumed != lands {
                    return Err(format!(
                        "{:?}: the door answered {consumed} to {ask:?}, expected {lands}",
                        node.label
                    ));
                }
                Ok(())
            }
            Self::Declare { at, fact } => {
                let id = arena_id(handles, at)?;
                if !fact.apply(harness, id) {
                    return Err(format!(
                        "{fact:?} moved nothing on {:?} (the declaration is a script bug)",
                        at.name
                    ));
                }
                Ok(())
            }
            Self::Announce { text, politeness } => {
                let before = a11y_update_count(harness);
                let _ = alacer_core::announce::announce(text, politeness);
                harness.settle();
                let after = a11y_update_count(harness);
                if after <= before {
                    return Err(format!("announcing {text:?} re-emitted nothing"));
                }
                let region = region_node(harness)?;
                if region.label != text || region.live != Some(politeness) {
                    return Err(format!(
                        "the live region says {:?} ({:?}), expected {text:?} ({politeness:?})",
                        region.label, region.live
                    ));
                }
                check_policy(harness, politeness)?;
                check_region_accesskit(harness, politeness)
            }
            Self::AnnounceDuplicate { text, politeness } => {
                let region = region_node(harness)?;
                if region.label != text || region.live != Some(politeness) {
                    return Err(format!(
                        "the region does not carry the duplicate's pair: {:?} ({:?}), expected {text:?} ({politeness:?})",
                        region.label, region.live
                    ));
                }
                let before = a11y_update_count(harness);
                let accepted = alacer_core::announce::announce(text, politeness);
                harness.settle();
                let after = a11y_update_count(harness);
                if !accepted {
                    return Err("the duplicate was refused, expected accepted-but-quiet".to_owned());
                }
                if after != before {
                    return Err(format!(
                        "the duplicate re-emitted {} update(s), expected none (no double-speak)",
                        after - before
                    ));
                }
                Ok(())
            }
            Self::AnnounceSequence { acts } => {
                let Some(&(last_text, last_politeness)) = acts.last() else {
                    return Err("the announcement sequence is empty (a script bug)".to_owned());
                };
                let before = a11y_update_count(harness);
                for (text, politeness) in acts.iter().copied() {
                    let _ = alacer_core::announce::announce(text, politeness);
                }
                harness.settle();
                let after = a11y_update_count(harness);
                if after <= before {
                    return Err("the announcement sequence re-emitted nothing".to_owned());
                }
                let region = region_node(harness)?;
                if region.label != last_text || region.live != Some(last_politeness) {
                    return Err(format!(
                        "the rapid sequence ended on {:?} ({:?}), expected {last_text:?} ({last_politeness:?})",
                        region.label, region.live
                    ));
                }
                check_policy(harness, last_politeness)?;
                check_region_accesskit(harness, last_politeness)
            }
            Self::ClearAnnouncement => {
                let before = a11y_update_count(harness);
                if !harness.pipeline_mut().clear_announcement() {
                    return Err("the clear found nothing to remove (a script bug)".to_owned());
                }
                harness.settle();
                let after = a11y_update_count(harness);
                if after <= before {
                    return Err("the clear re-emitted nothing".to_owned());
                }
                let region = region_node(harness)?;
                if !region.label.is_empty() {
                    return Err(format!("the cleared region still says {:?}", region.label));
                }
                if harness.pipeline().announcement().is_some() {
                    return Err("the clear left an announcement behind".to_owned());
                }
                Ok(())
            }
        }
    }
}

/// One scripted AT session: the fixture and the ordered steps.
#[derive(Debug)]
pub struct AtScript {
    /// A short, stable name (the test's failure message and the doc's
    /// finding table use it).
    pub name: &'static str,
    /// Which pattern fixture to mount.
    pub pattern: Pattern,
    /// The steps, in session order.
    pub steps: &'static [Step],
}

/// The app shapes the live matrices walk.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pattern {
    /// A labelled field, its value, and an error.
    Form,
    /// A menu bar, one menu, its items, and an activation.
    Menu,
    /// A dialog, its focus trap, and its close.
    Dialog,
    /// A data table: rows, cells, and a sort word.
    Table,
    /// A scrollable list: the scroll ask and the position it lands.
    List,
}

/// The first step a script got wrong.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AtFailure {
    /// The script's name.
    pub script: &'static str,
    /// Zero-based step index.
    pub step: usize,
    /// What the AT expected and what it read.
    pub message: String,
}

impl std::fmt::Display for AtFailure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "AT script {:?} failed at step {}: {}",
            self.script, self.step, self.message
        )
    }
}

impl std::error::Error for AtFailure {}

/// Mounts the fixture for `pattern` on `harness`, answering the arena-id
/// table the mutate seam needs (the AT itself addresses the snapshot's wire
/// ids; a declaration is the app shell's write on the retained node).
fn mount(pattern: Pattern, harness: &mut TestHarness) -> Vec<(Locator, alacer_core::NodeId)> {
    let mut handles = Vec::new();
    match pattern {
        Pattern::Form => {
            let root = harness.mount(Column::new().gap(8.0).boxed());
            let label = harness.add_child(root, Label::new("Full name").boxed());
            let field = harness.add_child(root, TextInput::new("Full name").required().boxed());
            let submit = harness.add_child(root, Button::new("Submit").boxed());
            handles.push((Locator::new(Role::Label, "Full name"), label));
            handles.push((Locator::new(Role::TextInput, "Full name"), field));
            handles.push((Locator::new(Role::Button, "Submit"), submit));
        }
        Pattern::Menu => {
            let root = harness.mount(Column::new().boxed());
            let bar = harness.add_child(root, MenuBar::new("Main").boxed());
            let menu = harness.add_child(bar, Menu::new("File").boxed());
            let new = harness.add_child(menu, MenuItem::new("New").boxed());
            let open = harness.add_child(menu, MenuItem::new("Open").boxed());
            let quit = harness.add_child(menu, MenuItem::new("Quit").enabled(false).boxed());
            handles.push((Locator::new(Role::MenuBar, "Main"), bar));
            handles.push((Locator::new(Role::Menu, "File"), menu));
            handles.push((Locator::new(Role::MenuItem, "New"), new));
            handles.push((Locator::new(Role::MenuItem, "Open"), open));
            handles.push((Locator::new(Role::MenuItem, "Quit"), quit));
        }
        Pattern::Dialog => {
            let root = harness.mount(Column::new().gap(8.0).boxed());
            let opener = harness.add_child(root, Button::new("Open settings").boxed());
            let dialog = harness.add_child(root, Dialog::new("Settings").boxed());
            let field = harness.add_child(dialog, TextInput::new("Display name").boxed());
            let apply = harness.add_child(dialog, Button::new("Apply").boxed());
            let cancel = harness.add_child(dialog, Button::new("Cancel").boxed());
            handles.push((Locator::new(Role::Button, "Open settings"), opener));
            handles.push((Locator::new(Role::Dialog, "Settings"), dialog));
            handles.push((Locator::new(Role::TextInput, "Display name"), field));
            handles.push((Locator::new(Role::Button, "Apply"), apply));
            handles.push((Locator::new(Role::Button, "Cancel"), cancel));
        }
        Pattern::Table => {
            let root = harness.mount(Column::new().boxed());
            let mut table = Table::new("Inventory", 2);
            table.set_row_count(2);
            let table = harness.add_child(root, table.boxed());
            let sku = harness.add_child(
                table,
                ColumnHeader::new("SKU", 0)
                    .sort(SortDirection::Ascending)
                    .boxed(),
            );
            let qty = harness.add_child(table, ColumnHeader::new("Qty", 1).boxed());
            let first = harness.add_child(table, TableRow::new().selected(true).boxed());
            let a1 = harness.add_child(first, TableCell::new("A-1", 0, 0).boxed());
            let _ = harness.add_child(first, TableCell::new("4", 0, 1).boxed());
            let second = harness.add_child(table, TableRow::new().boxed());
            let _ = harness.add_child(second, TableCell::new("B-2", 1, 0).boxed());
            let _ = harness.add_child(second, TableCell::new("9", 1, 1).boxed());
            handles.push((Locator::new(Role::Table, "Inventory"), table));
            handles.push((Locator::new(Role::ColumnHeader, "SKU"), sku));
            handles.push((Locator::new(Role::ColumnHeader, "Qty"), qty));
            handles.push((Locator::nth(Role::TableRow, "", 0), first));
            handles.push((Locator::nth(Role::TableRow, "", 1), second));
            handles.push((Locator::new(Role::TableCell, "A-1"), a1));
        }
        Pattern::List => {
            let root = harness.mount(Column::new().boxed());
            let list = List::new(LIST_VIEWPORT_HEIGHT);
            list.handle().set_content_height(LIST_CONTENT_HEIGHT);
            let list = harness.add_child(root, list.boxed());
            handles.push((Locator::new(Role::ScrollArea, "list"), list));
        }
    }
    handles
}

/// Runs one script end to end on a fresh harness: mounts its fixture,
/// settles, then drives every step, answering the first mismatch.
///
/// # Errors
///
/// Returns [`AtFailure`] naming the script and the zero-based step when a
/// step's expectation does not match what the AT read or what the door
/// answered.
pub fn run(script: &AtScript) -> Result<(), AtFailure> {
    let mut harness = TestHarness::new(VIEWPORT_WIDTH, VIEWPORT_HEIGHT);
    let handles = mount(script.pattern, &mut harness);
    harness.settle();
    for (index, step) in script.steps.iter().enumerate() {
        step.run(&mut harness, &handles)
            .map_err(|message| AtFailure {
                script: script.name,
                step: index,
                message,
            })?;
    }
    Ok(())
}

/// The script named `name`, for a caller that has one script's name.
#[must_use]
pub fn script(name: &str) -> Option<&'static AtScript> {
    SCRIPTS.iter().find(|script| script.name == name)
}

/// The five pattern scripts the live matrices walk. Each one is a session
/// skeleton: a live finding extends the matching script with the step it
/// found missing.
pub static SCRIPTS: &[AtScript] = &[
    AtScript {
        name: "form",
        pattern: Pattern::Form,
        steps: &[
            Step::Tab(Locator::new(Role::TextInput, "Full name")),
            Step::Read {
                at: Locator::new(Role::Label, "Full name"),
                facts: Facts {
                    enabled: Some(true),
                    advertises: Some(A11yActions::empty()),
                    ..Facts::NONE
                },
            },
            Step::Read {
                at: Locator::new(Role::TextInput, "Full name"),
                facts: Facts {
                    required: Some(true),
                    value: Some(""),
                    advertises: Some(TEXT_WRITES),
                    ..Facts::NONE
                },
            },
            Step::Type("Ada"),
            Step::Read {
                at: Locator::new(Role::TextInput, "Full name"),
                facts: Facts {
                    value: Some("Ada"),
                    ..Facts::NONE
                },
            },
            Step::Invoke {
                at: Locator::new(Role::Button, "Submit"),
                ask: Ask::Press,
                lands: true,
            },
            Step::Declare {
                at: Locator::new(Role::TextInput, "Full name"),
                fact: Fact::Invalid(Some(InvalidKind::True)),
            },
            Step::Read {
                at: Locator::new(Role::TextInput, "Full name"),
                facts: Facts {
                    invalid: Some(InvalidKind::True),
                    ..Facts::NONE
                },
            },
            Step::Announce {
                text: "Full name is required",
                politeness: Politeness::Polite,
            },
            Step::Type(" Lovelace"),
            Step::Declare {
                at: Locator::new(Role::TextInput, "Full name"),
                fact: Fact::Invalid(None),
            },
            Step::Read {
                at: Locator::new(Role::TextInput, "Full name"),
                facts: Facts {
                    invalid_absent: true,
                    value: Some("Ada Lovelace"),
                    ..Facts::NONE
                },
            },
            Step::Announce {
                text: "Form ready",
                politeness: Politeness::Polite,
            },
        ],
    },
    AtScript {
        name: "menu",
        pattern: Pattern::Menu,
        steps: &[
            Step::Read {
                at: Locator::new(Role::MenuBar, "Main"),
                facts: Facts {
                    children: Some(1),
                    advertises: Some(A11yActions::empty()),
                    ..Facts::NONE
                },
            },
            Step::Read {
                at: Locator::new(Role::Menu, "File"),
                facts: Facts {
                    children: Some(3),
                    ..Facts::NONE
                },
            },
            Step::Tab(Locator::new(Role::MenuItem, "New")),
            Step::Read {
                at: Locator::new(Role::MenuItem, "New"),
                facts: Facts {
                    advertises: Some(A11yActions::DEFAULT_PRESS),
                    ..Facts::NONE
                },
            },
            Step::Tab(Locator::new(Role::MenuItem, "Open")),
            Step::Invoke {
                at: Locator::new(Role::MenuItem, "Open"),
                ask: Ask::Press,
                lands: true,
            },
            Step::Tab(Locator::new(Role::MenuItem, "New")),
            Step::Read {
                at: Locator::new(Role::MenuItem, "Quit"),
                facts: Facts {
                    enabled: Some(false),
                    advertises: Some(A11yActions::empty()),
                    ..Facts::NONE
                },
            },
            Step::Invoke {
                at: Locator::new(Role::MenuItem, "Quit"),
                ask: Ask::Press,
                lands: false,
            },
        ],
    },
    AtScript {
        name: "dialog",
        pattern: Pattern::Dialog,
        steps: &[
            Step::Focus(Locator::new(Role::Button, "Open settings")),
            Step::Trap {
                scope: Locator::new(Role::Dialog, "Settings"),
                to: Locator::new(Role::TextInput, "Display name"),
            },
            Step::Read {
                at: Locator::new(Role::TextInput, "Display name"),
                facts: Facts {
                    value: Some(""),
                    ..Facts::NONE
                },
            },
            Step::Trap {
                scope: Locator::new(Role::Dialog, "Settings"),
                to: Locator::new(Role::Button, "Apply"),
            },
            Step::Trap {
                scope: Locator::new(Role::Dialog, "Settings"),
                to: Locator::new(Role::Button, "Cancel"),
            },
            Step::Trap {
                scope: Locator::new(Role::Dialog, "Settings"),
                to: Locator::new(Role::TextInput, "Display name"),
            },
            Step::Invoke {
                at: Locator::new(Role::Button, "Cancel"),
                ask: Ask::Press,
                lands: true,
            },
            Step::Focus(Locator::new(Role::Button, "Open settings")),
            Step::Announce {
                text: "Settings closed",
                politeness: Politeness::Polite,
            },
        ],
    },
    AtScript {
        name: "table",
        pattern: Pattern::Table,
        steps: &[
            Step::Read {
                at: Locator::new(Role::Table, "Inventory"),
                facts: Facts {
                    table_slot: Some(TableSlot::Table {
                        rows: 2,
                        columns: 2,
                    }),
                    children: Some(4),
                    ..Facts::NONE
                },
            },
            Step::Read {
                at: Locator::new(Role::ColumnHeader, "SKU"),
                facts: Facts {
                    sort_direction: Some(SortDirection::Ascending),
                    table_slot: Some(TableSlot::Header { column: 0 }),
                    ..Facts::NONE
                },
            },
            Step::Read {
                at: Locator::nth(Role::TableRow, "", 0),
                facts: Facts {
                    selected: Some(true),
                    children: Some(2),
                    ..Facts::NONE
                },
            },
            Step::Read {
                at: Locator::new(Role::TableCell, "A-1"),
                facts: Facts {
                    table_slot: Some(TableSlot::Cell { row: 0, column: 0 }),
                    ..Facts::NONE
                },
            },
            // The sort is the app's order, not a widget door: the AT reads
            // the word, the app moves it through the mutate seam.
            Step::Declare {
                at: Locator::new(Role::ColumnHeader, "SKU"),
                fact: Fact::Sort(Some(SortDirection::Descending)),
            },
            Step::Read {
                at: Locator::new(Role::ColumnHeader, "SKU"),
                facts: Facts {
                    sort_direction: Some(SortDirection::Descending),
                    ..Facts::NONE
                },
            },
        ],
    },
    AtScript {
        name: "list",
        pattern: Pattern::List,
        steps: &[
            Step::Read {
                at: Locator::new(Role::ScrollArea, "list"),
                facts: Facts {
                    advertises: Some(SCROLL_ASKS),
                    scroll_offset: Some(0.0),
                    ..Facts::NONE
                },
            },
            Step::Invoke {
                at: Locator::new(Role::ScrollArea, "list"),
                ask: Ask::ScrollDown(ScrollUnit::Item),
                lands: true,
            },
            Step::Read {
                at: Locator::new(Role::ScrollArea, "list"),
                facts: Facts {
                    scroll_offset: Some(40.0),
                    ..Facts::NONE
                },
            },
            Step::Invoke {
                at: Locator::new(Role::ScrollArea, "list"),
                ask: Ask::ScrollDown(ScrollUnit::Page),
                lands: true,
            },
            Step::Read {
                at: Locator::new(Role::ScrollArea, "list"),
                facts: Facts {
                    scroll_offset: Some(200.0),
                    ..Facts::NONE
                },
            },
            Step::Invoke {
                at: Locator::new(Role::ScrollArea, "list"),
                ask: Ask::Increment,
                lands: true,
            },
            Step::Read {
                at: Locator::new(Role::ScrollArea, "list"),
                facts: Facts {
                    scroll_offset: Some(320.0),
                    ..Facts::NONE
                },
            },
            Step::Invoke {
                at: Locator::new(Role::ScrollArea, "list"),
                ask: Ask::ScrollUp(ScrollUnit::Item),
                lands: true,
            },
            Step::Read {
                at: Locator::new(Role::ScrollArea, "list"),
                facts: Facts {
                    scroll_offset: Some(280.0),
                    ..Facts::NONE
                },
            },
        ],
    },
];
