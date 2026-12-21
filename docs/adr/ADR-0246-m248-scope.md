# ADR-0246: M248 scope — script-keyed shaping cache and the W2 i18n corpus

- **Status:** Accepted (2026-12-21)
- **Implements:** `docs/roadmap-production.md` §5, row M248 (release train R7)
- **Builds on:** ADR-4 (the text stack: parley/fontique/swash), ADR-0195
  (M241's fallback chains), ADR-0226 (M242's font request), ADR-0011 (the
  corpus rule), ADR-0012 (the W2 text-dense workload)
- **Companion suite:** `crates/alacer-testing/tests/m248_exit_criteria.rs`

## Decision

The layout cache keyed text, size and width. That was the whole shape when
one context had one font: the family list, the weight, the style and the
variation axes lived on the context, not in the key. M241/M242 made them
request state, and M243 made a mixed paragraph resolve several fonts at once.
A key that names only text and size can then serve a shape that was resolved
against a different font request; the setters cleared the cache, but a clear
is a policy, not an identity, and two scripts in one font or two fonts for one
script had no key-level answer. M248 makes the key name every input.

### The key

`CacheKey` (`crates/alacer-text/src/cache.rs`) is a `Hash + Eq` struct of

| Component | Field | How it is derived | Why it changes the shape |
| --------- | ----- | ----------------- | ----------------------- |
| Text | `content: u64` | FxHash of the text | Different characters, different glyphs and clusters |
| Script | `script: u64` | FxHash of every character's Unicode `Script` (ICU4X), in order | Itemization and fallback resolve per script; a mixed paragraph is not one run |
| Font family | `FontKey.family: u64` | FxHash of `[primary family?], "system-ui" marker, [app fallback list…]` | The family list is what fontique matches before the per-script chain |
| Font weight | `FontKey.weight: u16` | The requested OpenType weight | The matcher picks a different face |
| Font style | `FontKey.style: u64` | `normal` 0, `italic` 1, `oblique` `1 << 32` with the angle's bits below it (`u32::MAX` for no angle) | The matcher picks a different face, and the angle is part of the ask |
| Font variations | `FontKey.variations: u64` | FxHash of each axis tag's bytes and value bits | Variable axes move the outlines and advances |
| Font size | `size_bits: u32` | `f32::to_bits` of the *effective* size (`declared × text scale`) | Advances and metrics scale with it |
| Layout width | `width_bucket: u32` | `None` → 0; `Some(w)` → `floor(max(w,0)/8)×8` as `u32`, plus 1 | Wrapping changes line breaks and the measured height |

Two constructors:

- `CacheKey::with_font(text, size, width, FontKey)` is the shaping door;
  `TextContext::layout_text` calls it with `TextContext::font_key()`.
- `CacheKey::new(text, size, width)` is the font-neutral form (the zero
  `FontKey`), kept for caches that do not vary fonts and for the existing
  M175 suite. It is not the shaping path.

`FontKey::new`, `style_code` and `font_fingerprints` are public beside the
key, so a consumer (and the suite) can vary one component at a time.

### The script fingerprint

The script component is computed per character from ICU4X's `Script`
property (`icu_properties`, the same ICU4X 2.4 release train the segmenter
and locale adapters already ride), mapped onto the shaping vocabulary's ISO
15924 tag and hashed in order. A mixed Latin + CJK + emoji + Arabic paragraph
therefore keys apart from any single-script text. `Common` and `Inherited`
characters hash as themselves, so the fingerprint keeps the exact script
sequence the shaper itemizes. The text hash already separates different
strings; the script hash makes the script an explicit, inspectable key
component rather than an accident of the text bytes.

### The font fingerprint

`TextContext::font_key` hashes the family list the shaper actually requests
(primary family, the system UI generic as a constant marker, then the app
fallback list), the weight, the style code and the normalized
variation list. This is the same list `family_list()` builds for parley, so
the key and the request cannot drift. The text-scale multiplier is applied
before keying, as before: the effective size is the identity.

### The corpus

`crates/alacer-text/benches/layout.rs` gains the `w2_i18n` group: one
paragraph mixing Latin, CJK, Arabic and emoji, shaped at 12, 16 and 24 px.
Each size has two cases:

- `shape_mixed/{12,16,24}` — a cold shape (a fresh `TextContext` per
  iteration): the shaping cost of the multi-script paragraph;
- `cached_mixed/{12,16,24}` — the same paragraph through a warm context:
  the cache-hit floor, script fingerprinting included.

Both are added by the coordinated rule (ADR-0011): each case has a published
baseline in `benchmarks/baselines/baselines.json` and a same-host regression
gate in `benchmarks/contracts.json`. The corpus grows **212 → 218**. The
ratchet's `corpus_pin` is left for the ratchet owner; this cut does not edit
`docs/roadmap-production.toml`.

The exit gate's budget is `w2_i18n_cache_hit_speedup`: `shape_mixed/16 ÷
cached_mixed/16 ≥ 100×` on the same host and corpus. It is a ratio inside the
new corpus, so it is host-independent, unlike the per-case nanosecond gates.

### Measured medians

Host: **macOS arm64 (Apple Silicon), Darwin 25.6.0, 10 cores**, fingerprint
`7318e385163e60b2`. Criterion defaults (100 samples), recorded 2026-12-21.

| Case | Median | Mean | Median absolute deviation |
| ---- | ------ | ---- | ------------------------- |
| `w2_i18n/shape_mixed/12` | 42,513,261 ns | 42,965,235 ns | 238,730 ns |
| `w2_i18n/shape_mixed/16` | 42,934,417 ns | 45,062,219 ns | 546,369 ns |
| `w2_i18n/shape_mixed/24` | 43,088,031 ns | 46,456,770 ns | 467,343 ns |
| `w2_i18n/cached_mixed/12` | 245.3 ns | 246.8 ns | 2.5 ns |
| `w2_i18n/cached_mixed/16` | 284.6 ns | 326.2 ns | 59.8 ns |
| `w2_i18n/cached_mixed/24` | 245.8 ns | 311.0 ns | 8.4 ns |

The 16 px pair is **150,865×**: 42,934,417 ns cold against 285 ns cached.

The published snapshot's older entries were recorded on the Linux Xeon rig in
`baselines.json`'s `host` field; these six were recorded on the macOS host
above. Same-host regression gates skip across that mismatch by design
(`check_perf_contracts.py`), and the new budget is a ratio, so the mixed-host
snapshot never turns absolute nanoseconds into a contract.

## Consequences

- A cache entry now names the script, the font request, the size, the text
  and the width. Two scripts in one font, two fonts for one script, and two
  sizes cannot collide, and the suite pins each of those pairs.
- The font setters still clear the cache: a registration can change what a
  family name resolves to without changing the name, so the clear remains
  the honest invalidation even though the request is now in the key.
- The script fingerprint is paid on every lookup, hits included. On the
  recorded host a hit on the ~150-character mixed paragraph is 245–285 ns,
  against ~39 ns for the one-word cached case that preceded it; the budget
  prices the hit against the cold shape, where the difference is five orders
  of magnitude.
- **Not done here.** No per-range or per-widget font request (the context's
  request is global); no cache partitioning by script (one LRU still holds
  every script's entries); no W2 jitter re-measurement of the mixed corpus
  inside the layout engine (the new cases shape through `alacer-text`
  directly); the ratchet pin and the STATUS/CLAIMS lines are the ratchet
  owner's edit, not this one.
- **UNVERIFIED on Linux/Windows.** The algorithm is host-independent, but
  this cut's numbers are from macOS only. The multi-script paragraph's font
  coverage differs by host (Noto vs Segoe vs Apple families), so the cold
  medians are expected to differ; the cache-hit ratio is the stable claim.
