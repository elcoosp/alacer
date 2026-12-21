//! Text layout benchmarks: cold shape vs cached lookup.

use alacer_core::style::TextSpec;
use alacer_text::TextContext;
use criterion::{BenchmarkId, Criterion, Throughput, criterion_group, criterion_main};
use std::hint::black_box;

fn bench_layout(c: &mut Criterion) {
    let mut group = c.benchmark_group("text/layout");
    for words in [1_usize, 10, 100] {
        let text = (0..words)
            .map(|i| format!("word{i}"))
            .collect::<Vec<_>>()
            .join(" ");
        let spec = TextSpec {
            text: text.clone(),
            font_id: 0,
            font_size: 16.0,
        };
        group.throughput(Throughput::Bytes(text.len() as u64));

        group.bench_with_input(BenchmarkId::new("cold", words), &text, |b, text| {
            b.iter(|| {
                let mut ctx = TextContext::new();
                let layout = ctx.layout_text(text, 16.0, None);
                black_box(layout);
            });
        });

        group.bench_with_input(BenchmarkId::new("cached", words), &spec, |b, spec| {
            let mut ctx = TextContext::new();
            let _ = ctx.layout_text(&spec.text, 16.0, None);
            b.iter(|| {
                let layout = ctx.layout_text(&spec.text, 16.0, None);
                black_box(layout);
            });
        });
    }
    group.finish();
}

/// The W2 multi-script corpus (M248): one paragraph mixing Latin, CJK,
/// Arabic and emoji, shaped at a few sizes. `shape_mixed` is a cold shape
/// (a fresh context per iteration); `cached_mixed` is the same paragraph
/// re-laid through a warm context, the cache-hit floor the budget prices.
fn bench_w2_i18n(c: &mut Criterion) {
    const MIXED: &str = "Alacer shapes a mixed paragraph: 日本語のテキスト, العربية, \
                         emoji 🎉🌍 and back to Latin. Every run resolves its own font.";
    let mut group = c.benchmark_group("w2_i18n");
    group.throughput(Throughput::Bytes(MIXED.len() as u64));
    for size in [12.0_f32, 16.0, 24.0] {
        group.bench_with_input(BenchmarkId::new("shape_mixed", size), &size, |b, &size| {
            b.iter(|| {
                let mut ctx = TextContext::new();
                black_box(ctx.layout_text(MIXED, size, None));
            });
        });
        group.bench_with_input(BenchmarkId::new("cached_mixed", size), &size, |b, &size| {
            let mut ctx = TextContext::new();
            let _ = ctx.layout_text(MIXED, size, None);
            b.iter(|| {
                black_box(ctx.layout_text(MIXED, size, None));
            });
        });
    }
    group.finish();
}

fn bench_measure(c: &mut Criterion) {
    let mut group = c.benchmark_group("text/measure");
    group.throughput(Throughput::Elements(1));
    group.bench_function("measure_cached", |b| {
        let mut ctx = TextContext::new();
        let spec = TextSpec {
            text: "the quick brown fox".to_string(),
            font_id: 0,
            font_size: 14.0,
        };
        let _ = ctx.measure(&spec, None);
        b.iter(|| {
            let size = ctx.measure(&spec, None);
            black_box(size);
        });
    });
    // The text-scale effect's price (ADR-0160): a landed flip moves every
    // cache key to the effective sizes, so each distinct run re-shapes
    // once at the multiplier — the cold path the flip pays per run, the
    // shape the declared sizes name multiplied. Priced beside
    // `measure_cached` so the ask's cost is readable as the delta to the
    // cache-hit floor.
    group.bench_function("measure_scaled_cold", |b| {
        let spec = TextSpec {
            text: "the quick brown fox".to_string(),
            font_id: 0,
            font_size: 16.0,
        };
        b.iter(|| {
            let mut ctx = TextContext::new();
            ctx.set_scale(1.25);
            let size = ctx.measure(&spec, None);
            black_box(size);
        });
    });
    group.finish();
}

criterion_group!(benches, bench_layout, bench_w2_i18n, bench_measure);
criterion_main!(benches);
