//! The virtualized list's scroll benchmark (M264, ADR-0245): one 100k-row
//! declaration, one mounted window, ten one-row scrolls per iteration.
//!
//! The measured unit is the scroll step the app pays for: move the offset by
//! one row and re-sync the window into the arena (the recycled row's place
//! word rewritten, its content rebuilt, the pool re-ordered). The setup
//! mounts the initial window fresh for every iteration, so the timed body
//! always starts from the same shape; the setup is not measured.
//!
//! The case is published in the corpus by the coordinated rule (ADR-0011):
//! its baseline rides `benchmarks/baselines/baselines.json` and its
//! `same-host` regression gate `benchmarks/contracts.json`.

use alacer_core::arena::Arena;
use alacer_widgets::{Label, VirtualList};
use criterion::{BatchSize, Criterion, Throughput, criterion_group, criterion_main};

/// The roadmap row's row count.
const ROWS: usize = 100_000;
/// Uniform row height.
const ROW_HEIGHT: f32 = 24.0;
/// The viewport: 20 rows.
const VIEWPORT: f32 = 480.0;
/// One-row scrolls per measured iteration.
const STEPS: usize = 10;

/// One scroll step at 100k rows: the offset moves one row, the window
/// re-syncs into the arena.
fn bench_scroll_100k(c: &mut Criterion) {
    assert_eq!(ROWS, 100_000, "the milestone's row count");
    let mut group = c.benchmark_group("virtual_list");
    group.throughput(Throughput::Elements(STEPS as u64));
    group.bench_function("scroll_100k", |b| {
        b.iter_batched(
            || {
                let list = VirtualList::new(ROWS, ROW_HEIGHT, VIEWPORT, |index| {
                    Box::new(Label::new(format!("row {index}")))
                });
                let handle = list.handle();
                let mut arena = Arena::new();
                let node = arena.set_root(Box::new(list));
                handle.mount_window(&mut arena, node);
                (arena, handle, node)
            },
            |(mut arena, handle, node)| {
                for _ in 0..STEPS {
                    handle.scroll_by_rows(1);
                    handle.mount_window(&mut arena, node);
                }
            },
            BatchSize::SmallInput,
        );
    });
    group.finish();
}

criterion_group!(benches, bench_scroll_100k);
criterion_main!(benches);
