# Performance

Alacer's performance story is a method, not a number: shared workloads, a
fixed rig, 5-run medians, idiomatic competitors, and every claim labeled
either *measured* or *[budget]*.

The five workloads the workspace tracks:

| # | Workload | What it tests |
| --- | --- | --- |
| W1 | 10k-node tree, 10%/frame style churn | incremental layout vs full rebuild |
| W2 | 1k paragraphs, width jitter | text relayout stability |
| W3 | 1k animated nodes at vsync | journal replay + translation-only updates |
| W4 | input-to-paint latency | coalescing + phase budgets |
| W5 | 10k signals, 1k memos | one rerun per write batch |

The headline measured results on the recorded host:

- **14.82×** incremental relayout over a full rebuild at 10,000 nodes.
- **40.36×** on a 50-event pointer storm: one coalesced dispatch.
- **1.10 ms** for 10k-node churn against egui 0.37's 20.7 ms (18.8×) and
  Masonry 0.4's 4.57 ms (4.2×), same host, 5-run medians.

The losses are published too: Masonry wins the text-jitter workload, and
both competitors beat the full software-raster animation frame on the
GPU-less rig. Every number carries its scope.

Every cache has an eviction policy *and a test that proves it*, and the
warm-path allocation budget is zero heap allocations, enforced by the
allocation ledger.

Read
[architecture §14 (performance architecture)](https://github.com/elcoosp/alacer/blob/main/docs/architecture.md#14-performance-architecture)
and
[§14.1 (the method, before the numbers)](https://github.com/elcoosp/alacer/blob/main/docs/architecture.md#141-the-method-before-the-numbers).
