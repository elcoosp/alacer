#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]
//! The 100k-node stress corpus (M255, ADR-0227): the documented tree shape's
//! arena walk and its W1 pair, so the milestone's budgets are regression-gated
//! by criterion like every other measured claim (ADR-0011).
//!
//! Shape: a root column over [`SECTIONS`] fixed-size sections of [`LEAVES`]
//! label leaves each — exactly 100,000 live nodes ([`NODES`]). The sections are
//! fixed-size, so leaf churn stays local: that is what makes the incremental
//! relayout cheaper than a full rebuild of the same tree.

use alacer_core::arena::{Arena, NodeId};
use alacer_core::geom::Size;
use alacer_core::mask::Change;
use alacer_core::passes::LayoutEngine;
use alacer_core::style::{MeasureFn, MeasureSpec, Style, TextSpec};
use alacer_core::widget::{LabelSource, Role, Widget};
use alacer_layout::LayoutHost;
use criterion::{Criterion, Throughput, criterion_group, criterion_main};
use rustc_hash::FxHashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

const SECTIONS: usize = 271;
const LEAVES: usize = 368;
const NODES: usize = 1 + SECTIONS + SECTIONS * LEAVES;
const CHURN_SECTIONS: usize = 27;
const VIEWPORT: Size = Size::new(800.0, 600.0);

struct FixedMeasure;

impl MeasureFn for FixedMeasure {
    fn measure(&self, _spec: &TextSpec, _max: Option<f32>) -> Size {
        Size::new(40.0, 18.0)
    }
}

struct Column;

impl Widget for Column {
    fn as_any_mut(&mut self) -> &mut dyn std::any::Any {
        self
    }
    fn role(&self) -> Role {
        Role::Container
    }
    fn label(&self) -> LabelSource {
        LabelSource::text("column")
    }
    fn style(&self) -> Style {
        Style::column()
    }
}

struct Section;

impl Widget for Section {
    fn as_any_mut(&mut self) -> &mut dyn std::any::Any {
        self
    }
    fn role(&self) -> Role {
        Role::Container
    }
    fn label(&self) -> LabelSource {
        LabelSource::text("section")
    }
    fn style(&self) -> Style {
        Style {
            size: alacer_core::style::Size2 {
                width: Some(780.0),
                height: Some(580.0),
            },
            ..Style::column()
        }
    }
}

struct Leaf {
    cell: Arc<Mutex<Style>>,
}

impl Widget for Leaf {
    fn as_any_mut(&mut self) -> &mut dyn std::any::Any {
        self
    }
    fn role(&self) -> Role {
        Role::Label
    }
    fn label(&self) -> LabelSource {
        LabelSource::text("leaf")
    }
    fn style(&self) -> Style {
        self.cell.lock().expect("style cell").clone()
    }
    fn measure_spec(&self) -> Option<MeasureSpec> {
        Some(MeasureSpec::Text(TextSpec {
            text: "Item".to_string(),
            font_id: 0,
            font_size: 14.0,
        }))
    }
}

struct Tree {
    arena: Arena,
    root: NodeId,
    sections: Vec<NodeId>,
    leaves: Vec<NodeId>,
    cells: Vec<Arc<Mutex<Style>>>,
}

fn build() -> Tree {
    let mut arena = Arena::new();
    let root = arena.set_root(Box::new(Column));
    let mut sections = Vec::with_capacity(SECTIONS);
    let mut leaves = Vec::with_capacity(SECTIONS * LEAVES);
    let mut cells = Vec::with_capacity(SECTIONS * LEAVES);
    for _ in 0..SECTIONS {
        let section = arena.add_child(root, Box::new(Section));
        sections.push(section);
        for _ in 0..LEAVES {
            let cell = Arc::new(Mutex::new(Style::default()));
            arena.add_child(
                section,
                Box::new(Leaf {
                    cell: Arc::clone(&cell),
                }),
            );
            leaves.push(*arena.children(section).last().expect("attached"));
            cells.push(cell);
        }
    }
    Tree {
        arena,
        root,
        sections,
        leaves,
        cells,
    }
}

fn everything_dirty(tree: &Tree) -> FxHashMap<NodeId, Change> {
    tree.sections
        .iter()
        .chain(tree.leaves.iter())
        .map(|id| (*id, Change::STRUCTURE))
        .chain(std::iter::once((tree.root, Change::STRUCTURE)))
        .collect()
}

fn churn(tree: &mut Tree, first: usize, frame: usize) -> FxHashMap<NodeId, Change> {
    let grow = alacer_core::num::usize_to_f32(frame % 4) / 2.0;
    let mut dirty = FxHashMap::default();
    for offset in 0..CHURN_SECTIONS {
        let section = (first + offset) % SECTIONS;
        let start = section * LEAVES;
        for idx in start..start + LEAVES {
            *tree.cells[idx].lock().expect("style cell") = Style {
                grow,
                ..Style::default()
            };
            let leaf = tree.leaves[idx];
            let mut guard = tree.arena.mutate(leaf);
            guard.request(Change::LAYOUT);
            dirty.insert(leaf, Change::LAYOUT);
        }
    }
    dirty
}

fn bench_stress(c: &mut Criterion) {
    assert_eq!(NODES, 100_000, "the stress shape is exactly 100k nodes");
    let mut group = c.benchmark_group("stress");
    group.sample_size(10);
    group.measurement_time(Duration::from_secs(5));

    let mut tree = build();
    group.throughput(Throughput::Elements(NODES as u64));
    group.bench_function("arena_walk_100k", |b| {
        b.iter(|| {
            let mut count = 0_usize;
            tree.arena.for_each_pre_order(&mut |_, _| count += 1);
            assert_eq!(count, NODES);
        });
    });

    // Incremental: one persistent engine, ~10% churn per iteration.
    let mut incremental = LayoutHost::new(Arc::new(FixedMeasure));
    let initial = everything_dirty(&tree);
    incremental
        .sync_and_layout(&mut tree.arena, tree.root, &initial, VIEWPORT)
        .expect("initial layout");
    let mut frame = 0_usize;
    group.bench_function("layout_incremental_100k", |b| {
        b.iter(|| {
            let first = (frame * CHURN_SECTIONS) % SECTIONS;
            let dirty = churn(&mut tree, first, frame);
            frame += 1;
            incremental
                .sync_and_layout(&mut tree.arena, tree.root, &dirty, VIEWPORT)
                .expect("incremental frame");
        });
    });

    // Full: a fresh engine and every node dirty, per iteration.
    let mut full_tree = build();
    let all_dirty = everything_dirty(&full_tree);
    group.bench_function("layout_full_100k", |b| {
        b.iter(|| {
            let mut host = LayoutHost::new(Arc::new(FixedMeasure));
            host.sync_and_layout(&mut full_tree.arena, full_tree.root, &all_dirty, VIEWPORT)
                .expect("full relayout");
        });
    });

    group.finish();
}

criterion_group!(benches, bench_stress);
criterion_main!(benches);
