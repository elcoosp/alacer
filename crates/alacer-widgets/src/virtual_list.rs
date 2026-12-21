//! The virtualized list and table (M264, ADR-0245): a viewport-windowed
//! collection that mounts only the rows its window names.
//!
//! The retained model's rule holds here as everywhere: a widget never
//! touches the tree. [`VirtualList`] keeps the window's arithmetic (the
//! row count, the uniform row height, the overscan, the scroll story the
//! embedded [`List`] carries) and [`VirtualListHandle::mount_window`] is
//! the app's door that lands it in the arena: the rows the window names
//! are mounted (a recycled row node when the pool has one, a fresh mount
//! otherwise), the rows it no longer names are unmounted, and the pool
//! never grows past the window.

use alacer_core::arena::{Arena, NodeId};
use alacer_core::events::{EventCtx, PointerEvent};
use alacer_core::mask::Change;
use alacer_core::num::{f32_to_usize, usize_to_f32};
use alacer_core::style::{Size2, Style};
use alacer_core::widget::{
    A11yAction, A11yActions, BringIntoViewAsk, EventResponse, LabelSource, Role, ScrollLanding,
    ScrollOrientation, ScrollPosition, Widget,
};
use std::ops::Range;
use std::rc::Rc;
use std::sync::{Arc, Mutex};

use crate::column::Spacer;
use crate::list::{List, ListHandle};

/// Builds the content widget for the row at `index` (zero-based) — called
/// only for the rows the window mounts, so a 100k-row list builds a
/// window's worth of widgets, never 100k.
pub type RowBuilder = dyn Fn(usize) -> Box<dyn Widget>;

/// The half-open row range a virtual list mounts (`first..end`).
///
/// The window is the rows the viewport covers plus the overscan on each
/// side, intersected with the declared row count: [`Self::len`] is bounded
/// by `ceil(viewport / row_height) + 1 + 2 × overscan`, never the row
/// count.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VirtualWindow {
    first: usize,
    end: usize,
}

impl VirtualWindow {
    /// The empty window: nothing mounted (zero rows, or a degenerate row
    /// height the window refuses to divide by).
    pub const EMPTY: Self = Self { first: 0, end: 0 };

    /// The first mounted row index (zero-based).
    #[must_use]
    pub const fn first(&self) -> usize {
        self.first
    }

    /// One past the last mounted row index (exclusive).
    #[must_use]
    pub const fn end(&self) -> usize {
        self.end
    }

    /// The number of mounted rows.
    #[must_use]
    pub const fn len(&self) -> usize {
        self.end - self.first
    }

    /// Whether the window names no row.
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.first == self.end
    }

    /// Whether `index` is inside the window.
    #[must_use]
    pub const fn contains(&self, index: usize) -> bool {
        index >= self.first && index < self.end
    }

    /// The window's indices as a range.
    #[must_use]
    pub const fn indices(&self) -> Range<usize> {
        self.first..self.end
    }
}

/// One recycled row slot: the row node and the row index it currently
/// represents.
#[derive(Debug, Clone, Copy)]
struct PooledRow {
    index: usize,
    row: NodeId,
}

/// The shared window state: the declaration and the mounted pool.
struct WindowState {
    rows: usize,
    row_height: f32,
    overscan: usize,
    viewport_height: f32,
    /// The spacer that puts the first mounted row at its true y (the rows
    /// stack from the window's first index, the scroll translation moves
    /// them up by the offset).
    lead: Option<NodeId>,
    /// The mounted pool, index-sorted after every sync.
    pool: Vec<PooledRow>,
    /// The role each row node carries (the table variant reads `TableRow`).
    row_role: Role,
}

impl WindowState {
    /// The window the current offset names.
    fn window(&self, offset: f32) -> VirtualWindow {
        window_of(
            self.rows,
            self.row_height,
            self.overscan,
            self.viewport_height,
            offset,
        )
    }
}

/// The window arithmetic: the rows the viewport covers at `offset`, grown
/// by `overscan` on each side and clamped to `rows`.
///
/// A row is visible when its span `[index × row_height, (index + 1) ×
/// row_height)` intersects `[offset, offset + viewport)`: the first is the
/// row holding the top edge, the last is the row holding the bottom edge.
/// A degenerate declaration (zero rows, a non-finite or non-positive row
/// height or viewport) names no row: the honest empty window, never a
/// division by zero or a guessed row.
fn window_of(
    rows: usize,
    row_height: f32,
    overscan: usize,
    viewport_height: f32,
    offset: f32,
) -> VirtualWindow {
    if rows == 0
        || !row_height.is_finite()
        || row_height <= 0.0
        || !viewport_height.is_finite()
        || viewport_height <= 0.0
        || !offset.is_finite()
    {
        return VirtualWindow::EMPTY;
    }
    let content = usize_to_f32(rows) * row_height;
    let offset = offset.clamp(0.0, (content - viewport_height).max(0.0));
    let offset_row = f32_to_usize((offset / row_height).floor());
    // The rows a viewport can intersect at once: every covered row plus the
    // two partial ones at the edges.
    let visible = f32_to_usize((viewport_height / row_height).ceil()).saturating_add(1);
    let length = visible.saturating_add(overscan.saturating_mul(2)).min(rows);
    // The window keeps its length at every offset: `overscan` rows above the
    // offset's row, shifted back up when the end clamps (so the pool is one
    // size for the whole scroll, never growing at the top).
    let first = offset_row
        .saturating_sub(overscan)
        .min(rows.saturating_sub(length));
    VirtualWindow {
        first,
        end: first + length,
    }
}

/// The framework-owned row node: the a11y place of one mounted row.
///
/// The row carries AccessKit's `PositionInSet` property from the index the
/// window assigned it. The property is the trait's zero-based place
/// ([`Widget::position_in_set`], the frozen contract ADR-0193 records:
/// AccessKit's property is zero-based, ARIA's `aria-posinset` one-based) —
/// so row index `i` reads to the AT as item `i + 1` of the set the
/// container declares.
struct VirtualRow {
    index: usize,
    role: Role,
    style: Style,
}

impl VirtualRow {
    fn new(index: usize, role: Role, row_height: f32) -> Self {
        Self {
            index,
            role,
            style: Style {
                size: Size2 {
                    width: None,
                    height: Some(row_height),
                },
                ..Style::column()
            },
        }
    }

    fn set_index(&mut self, index: usize) -> bool {
        if self.index == index {
            return false;
        }
        self.index = index;
        true
    }
}

impl Widget for VirtualRow {
    fn as_any_mut(&mut self) -> &mut dyn std::any::Any {
        self
    }

    fn role(&self) -> Role {
        self.role
    }

    fn label(&self) -> LabelSource {
        // Rows read through their content (AccessKit rows are nameless
        // containers; the content carries the words).
        LabelSource::FromChildren
    }

    fn style(&self) -> Style {
        self.style.clone()
    }

    fn position_in_set(&self) -> Option<usize> {
        Some(self.index)
    }
}

/// A virtualized collection: a viewport over `rows` rows of a uniform
/// `row_height`, mounting only the window the scroll offset names.
///
/// The widget composes a [`List`] for the scroll story (the offset, the
/// clamps, the wheel and AT doors, the a11y scroll position) and adds the
/// window: the declared row count as the container's set size, and the
/// [handle](Self::handle)'s [`VirtualListHandle::mount_window`] as the door
/// that lands the window in the arena. The app owns the tree, so the mount
/// is the app's call after a scroll, exactly as the retained model's
/// widgets never touch the tree themselves.
///
/// # Examples
///
/// ```rust
/// use alacer_core::widget::{Role, Widget};
/// use alacer_widgets::VirtualList;
///
/// let list = VirtualList::new(100_000, 24.0, 480.0, |index| {
///     Box::new(alacer_widgets::Label::new(format!("row {index}")))
/// });
/// assert_eq!(list.role(), Role::List);
/// assert_eq!(list.row_count(), 100_000);
/// assert_eq!(Widget::size_of_set(&list), Some(100_000));
/// ```
///
/// # Accessibility
///
/// Role `list` (the table variant: `table`); the accessible name is the
/// declared name. The container exposes the set size (the full row count,
/// off-screen rows included) and the scroll position the embedded list
/// declares. Each mounted row is a `list_item` (`table_row`) carrying its
/// zero-based position in the set; off-screen rows are honestly absent
/// from the tree because they are not mounted at all.
///
/// # Keyboard
///
/// None: it is not focusable. The wheel, the AT's scroll asks and the
/// handle are the scroll doors, exactly as [`List`]'s.
pub struct VirtualList {
    scroll: List,
    state: Arc<Mutex<WindowState>>,
    /// The row builder: called only for rows the window mounts. An `Rc`:
    /// the widget tree is single-threaded (`Widget: 'static`, never
    /// `Send`), and the builder is the app's closure, free to capture
    /// single-threaded state.
    build: Rc<RowBuilder>,
    role: Role,
    name: String,
    /// The app's wake after a scroll the widget answered: fired so the app
    /// re-mounts the window (the patch channel's trigger, the view's
    /// re-render). `None` is the honest absence: a caller driving the
    /// window by hand.
    wake: Option<Rc<dyn Fn()>>,
}

impl VirtualList {
    /// A virtualized list over `rows` rows of `row_height` pixels in a
    /// `viewport_height`-pixel viewport, building each mounted row with
    /// `build`.
    #[must_use]
    pub fn new(
        rows: usize,
        row_height: f32,
        viewport_height: f32,
        build: impl Fn(usize) -> Box<dyn Widget> + 'static,
    ) -> Self {
        Self::with_roles(
            rows,
            row_height,
            viewport_height,
            build,
            Role::List,
            Role::ListItem,
            "virtual list",
        )
    }

    /// The table variant: the same windowed viewport with the container
    /// read as a table and each row as a table row. The cells' own grid
    /// words ride the content the builder mounts.
    #[must_use]
    pub fn table(
        rows: usize,
        row_height: f32,
        viewport_height: f32,
        build: impl Fn(usize) -> Box<dyn Widget> + 'static,
    ) -> Self {
        Self::with_roles(
            rows,
            row_height,
            viewport_height,
            build,
            Role::Table,
            Role::TableRow,
            "virtual table",
        )
    }

    fn with_roles(
        rows: usize,
        row_height: f32,
        viewport_height: f32,
        build: impl Fn(usize) -> Box<dyn Widget> + 'static,
        role: Role,
        row_role: Role,
        name: &str,
    ) -> Self {
        let scroll = List::new(viewport_height);
        scroll
            .handle()
            .set_content_height(usize_to_f32(rows) * row_height);
        Self {
            scroll,
            state: Arc::new(Mutex::new(WindowState {
                rows,
                row_height,
                overscan: 1,
                viewport_height,
                lead: None,
                pool: Vec::new(),
                row_role,
            })),
            build: Rc::new(build),
            role,
            name: name.to_string(),
            wake: None,
        }
    }

    /// The accessible name (default: "virtual list" / "virtual table").
    #[must_use]
    pub fn name(mut self, name: impl Into<String>) -> Self {
        self.name = name.into();
        self
    }

    /// Rows mounted beyond each edge of the viewport (default 1). The
    /// overscan keeps a few rows mounted past the viewport's edges, so a
    /// scroll of a few rows stays covered until the app re-mounts the
    /// window.
    ///
    /// # Panics
    ///
    /// If the window state's lock is poisoned.
    #[expect(
        clippy::expect_used,
        reason = "the window state's lock is only poisoned by a panic inside a short critical section; the guarded state is then unrecoverable and the panic is the contract (ADR-0172)"
    )]
    #[must_use]
    pub fn overscan(self, rows: usize) -> Self {
        self.state.lock().expect("virtual list state").overscan = rows;
        self
    }

    /// The wake the widget fires after a scroll it answered (wheel or AT
    /// action): the app re-mounts the window from its patch hook.
    #[must_use]
    pub fn on_scroll(mut self, wake: impl Fn() + 'static) -> Self {
        self.wake = Some(Rc::new(wake));
        self
    }

    /// The declared row count.
    ///
    /// # Panics
    ///
    /// If the window state's lock is poisoned.
    #[expect(
        clippy::expect_used,
        reason = "the window state's lock is only poisoned by a panic inside a short critical section; the guarded state is then unrecoverable and the panic is the contract (ADR-0172)"
    )]
    #[must_use]
    pub fn row_count(&self) -> usize {
        self.state.lock().expect("virtual list state").rows
    }

    /// The shared handle: the window read, the scroll doors, and the mount.
    #[must_use]
    pub fn handle(&self) -> VirtualListHandle {
        VirtualListHandle {
            scroll: self.scroll.handle(),
            state: Arc::clone(&self.state),
            build: Rc::clone(&self.build),
        }
    }

    /// Builds the boxed widget.
    #[must_use]
    pub fn boxed(self) -> Box<dyn Widget> {
        Box::new(self)
    }
}

#[expect(
    clippy::expect_used,
    reason = "the window state's lock is only poisoned by a panic inside a short critical section; the guarded state is then unrecoverable and the panic is the contract (ADR-0172)"
)]
impl Widget for VirtualList {
    fn as_any_mut(&mut self) -> &mut dyn std::any::Any {
        self
    }

    fn role(&self) -> Role {
        self.role
    }

    fn label(&self) -> LabelSource {
        LabelSource::text(self.name.clone())
    }

    fn style(&self) -> Style {
        self.scroll.style()
    }

    fn scroll_offset(&self) -> alacer_core::geom::Vector {
        self.scroll.scroll_offset()
    }

    fn is_scroll_container(&self) -> bool {
        true
    }

    fn scroll_orientation(&self) -> Option<ScrollOrientation> {
        self.scroll.scroll_orientation()
    }

    fn scroll_position(&self) -> Option<ScrollPosition> {
        self.scroll.scroll_position()
    }

    fn bring_into_view(&mut self, ask: BringIntoViewAsk) -> Option<ScrollLanding> {
        self.scroll.bring_into_view(ask)
    }

    fn a11y_actions(&self) -> A11yActions {
        self.scroll.a11y_actions()
    }

    fn on_a11y_action(&mut self, action: A11yAction) -> bool {
        let answered = self.scroll.on_a11y_action(action);
        if answered && let Some(wake) = &self.wake {
            wake();
        }
        answered
    }

    fn on_pointer_event(&mut self, ctx: &mut EventCtx, event: &PointerEvent) -> EventResponse {
        let answer = self.scroll.on_pointer_event(ctx, event);
        if matches!(answer, EventResponse::Handled)
            && let Some(wake) = &self.wake
        {
            wake();
        }
        answer
    }

    fn size_of_set(&self) -> Option<usize> {
        Some(self.state.lock().expect("virtual list state").rows)
    }
}

/// The app's door over a [`VirtualList`]: the scroll story's handle beside
/// the window's state.
///
/// The offset moves through the embedded list's doors (wheel, AT asks,
/// [`Self::scroll_to_index`] and [`Self::scroll_by_rows`]); the window
/// follows on [`Self::mount_window`], which the app calls from its patch
/// hook after a scroll.
#[derive(Clone)]
pub struct VirtualListHandle {
    scroll: ListHandle,
    state: Arc<Mutex<WindowState>>,
    build: Rc<RowBuilder>,
}

#[expect(
    clippy::expect_used,
    reason = "the window state's lock is only poisoned by a panic inside a short critical section; the guarded state is then unrecoverable and the panic is the contract (ADR-0172)"
)]
impl VirtualListHandle {
    /// The declared row count.
    ///
    /// # Panics
    ///
    /// If the window state's lock is poisoned.
    #[must_use]
    pub fn rows(&self) -> usize {
        self.state.lock().expect("virtual list state").rows
    }

    /// The current vertical scroll offset.
    ///
    /// # Panics
    ///
    /// If the embedded list's scroll state lock is poisoned.
    #[must_use]
    pub fn offset(&self) -> f32 {
        self.scroll.offset()
    }

    /// The window the current offset names (no mount).
    ///
    /// # Panics
    ///
    /// If the window state's lock is poisoned.
    #[must_use]
    pub fn window(&self) -> VirtualWindow {
        let state = self.state.lock().expect("virtual list state");
        state.window(self.scroll.offset())
    }

    /// The mounted row indices, ascending (empty before the first mount).
    ///
    /// # Panics
    ///
    /// If the window state's lock is poisoned.
    #[must_use]
    pub fn mounted(&self) -> Vec<usize> {
        let mut rows: Vec<usize> = self
            .state
            .lock()
            .expect("virtual list state")
            .pool
            .iter()
            .map(|row| row.index)
            .collect();
        rows.sort_unstable();
        rows
    }

    /// The mounted `(index, row node)` pairs, ascending by index.
    ///
    /// # Panics
    ///
    /// If the window state's lock is poisoned.
    #[must_use]
    pub fn mounted_rows(&self) -> Vec<(usize, NodeId)> {
        let mut rows: Vec<(usize, NodeId)> = self
            .state
            .lock()
            .expect("virtual list state")
            .pool
            .iter()
            .map(|row| (row.index, row.row))
            .collect();
        rows.sort_unstable();
        rows
    }

    /// Re-declares the row count: the window recomputes on the next mount,
    /// and the scroll span follows (the embedded list's content height).
    ///
    /// # Panics
    ///
    /// If the window state's lock is poisoned.
    pub fn set_row_count(&self, rows: usize) {
        let mut state = self.state.lock().expect("virtual list state");
        state.rows = rows;
        let height = usize_to_f32(rows) * state.row_height;
        drop(state);
        self.scroll.set_content_height(height);
    }

    /// Moves the offset so row `index` is in the window (clamped to the
    /// declared count and to the scroll span): the scroll-to-index door.
    /// The caller mounts the window it names.
    ///
    /// # Panics
    ///
    /// If the window state's lock is poisoned.
    pub fn scroll_to_index(&self, index: usize) {
        let state = self.state.lock().expect("virtual list state");
        let last = state.rows.saturating_sub(1);
        let index = index.min(last);
        let offset = usize_to_f32(index) * state.row_height;
        drop(state);
        self.scroll.scroll_to(offset);
    }

    /// Moves the offset by `rows` rows (negative = up), clamped by the
    /// scroll span.
    ///
    /// # Panics
    ///
    /// If the window state's lock is poisoned.
    pub fn scroll_by_rows(&self, rows: isize) {
        let state = self.state.lock().expect("virtual list state");
        let row_height = state.row_height;
        drop(state);
        let delta = if rows >= 0 {
            usize_to_f32(rows.unsigned_abs()) * row_height
        } else {
            -usize_to_f32(rows.unsigned_abs()) * row_height
        };
        self.scroll.scroll_to(self.scroll.offset() + delta);
    }

    /// Mounts the current window under `parent` and returns it.
    ///
    /// The pool is fixed at the window's length: a row that stays in the
    /// window keeps its node (and its content), a row that enters recycles a
    /// row node that left (its index word rewritten, its content rebuilt by
    /// the builder), and the surplus is unmounted. The children are ordered
    /// by row index, so the column lays the window out top to bottom and the
    /// scroll translation moves it as one strip.
    ///
    /// # Panics
    ///
    /// If the window state's lock is poisoned, or `parent` is not a live
    /// node (an arena invariant, not a runtime condition).
    pub fn mount_window(&self, arena: &mut Arena, parent: NodeId) -> VirtualWindow {
        let window = self.window();
        let build = Rc::clone(&self.build);
        let (row_height, row_role, lead, pool) = {
            let state = self.state.lock().expect("virtual list state");
            (
                state.row_height,
                state.row_role,
                state.lead,
                state.pool.clone(),
            )
        };
        // The lead spacer: the first mounted row's true y in the content.
        let lead = if let Some(node) = lead {
            {
                let mut guard = arena.mutate(node);
                if let Some(spacer) = guard.widget_mut().as_any_mut().downcast_mut::<Spacer>() {
                    spacer.set_size(usize_to_f32(window.first()) * row_height);
                }
                guard.request(Change::LAYOUT);
            }
            node
        } else {
            let node = arena.add_child(
                parent,
                Box::new(Spacer::new(usize_to_f32(window.first()) * row_height)),
            );
            self.state.lock().expect("virtual list state").lead = Some(node);
            node
        };
        // The pool's rows staying, leaving, and entering.
        let mut kept: Vec<PooledRow> = pool
            .iter()
            .copied()
            .filter(|row| window.contains(row.index))
            .collect();
        let mut leaving: Vec<PooledRow> = pool
            .iter()
            .copied()
            .filter(|row| !window.contains(row.index))
            .collect();
        let mut entering: Vec<usize> = window
            .indices()
            .filter(|index| !kept.iter().any(|row| row.index == *index))
            .collect();
        // Recycle a leaving row node for an entering row: one node, its
        // place word rewritten and its content rebuilt.
        while let Some(slot) = leaving.pop() {
            let Some(index) = entering.pop() else {
                leaving.push(slot);
                break;
            };
            {
                let mut guard = arena.mutate(slot.row);
                if let Some(row) = guard.widget_mut().as_any_mut().downcast_mut::<VirtualRow>() {
                    row.set_index(index);
                }
                guard.request(Change::A11Y);
            }
            if let Some(old) = arena.children(slot.row).first().copied() {
                arena.remove_subtree(old);
            }
            arena.add_child(slot.row, build(index));
            kept.push(PooledRow {
                index,
                row: slot.row,
            });
        }
        // The surplus leaves; the surplus enters as fresh mounts.
        for slot in leaving {
            arena.remove_subtree(slot.row);
        }
        for index in entering {
            let row = arena.add_child(
                parent,
                Box::new(VirtualRow::new(index, row_role, row_height)),
            );
            arena.add_child(row, build(index));
            kept.push(PooledRow { index, row });
        }
        // The column's order is the row order: the lead, then the window.
        kept.sort_unstable_by_key(|row| row.index);
        let mut order = Vec::with_capacity(kept.len() + 1);
        order.push(lead);
        order.extend(kept.iter().map(|row| row.row));
        arena.reorder_children(parent, &order);
        self.state.lock().expect("virtual list state").pool = kept;
        window
    }
}

#[cfg(test)]
mod tests {
    use super::window_of;

    #[test]
    fn the_window_is_bounded_by_the_viewport_never_the_rows() {
        // 100k rows, a 400-pixel viewport of 20-pixel rows, overscan 2.
        let window = window_of(100_000, 20.0, 2, 400.0, 0.0);
        assert_eq!(window.len(), 25, "21 visible rows plus two each side");
        assert_eq!(window.first(), 0);
        assert_eq!(window.end(), 25);
        // The length is constant for the whole scroll (the pool is one size).
        for offset in [100.0, 1_000.0, 500_000.0, 1_999_000.0] {
            assert_eq!(
                window_of(100_000, 20.0, 2, 400.0, offset).len(),
                25,
                "the window keeps its length at {offset}"
            );
        }
    }

    #[test]
    fn the_window_clamps_at_both_ends() {
        let top = window_of(100_000, 20.0, 2, 400.0, -50.0);
        assert_eq!(top.first(), 0, "the top clamps at the first row");
        let bottom = window_of(100_000, 20.0, 2, 400.0, 10_000_000.0);
        assert_eq!(bottom.end(), 100_000, "the bottom clamps at the last row");
        assert_eq!(bottom.first(), 100_000 - 25, "the last window shifts up");
    }

    #[test]
    fn a_degenerate_declaration_names_no_row() {
        assert!(window_of(0, 20.0, 2, 400.0, 0.0).is_empty(), "no rows");
        assert!(window_of(10, 0.0, 2, 400.0, 0.0).is_empty(), "no height");
        assert!(
            window_of(10, f32::NAN, 2, 400.0, 0.0).is_empty(),
            "no division by a non-finite height"
        );
        assert!(
            window_of(10, 20.0, 2, 400.0, f32::NAN).is_empty(),
            "a non-finite offset names nothing"
        );
        // Fewer rows than the window: every row mounts, once.
        let short = window_of(3, 20.0, 2, 400.0, 0.0);
        assert_eq!((short.first(), short.end()), (0, 3));
    }
}
