# ADR-0233: M267 scope — SVG icons and raster formats

- **Status:** Accepted (2026-12-21)
- **Implements:** `docs/roadmap-production.md` §5, row M267
- **Inputs:** ADR-0142 (M138: the image tier), ADR-0193 (M188: the `Widget` extension contract), ADR-9 (workspace layering), `docs/architecture.md` §9.1 (the scene journal's primitive vocabulary)
- **Companion suite:** `crates/alacer-testing/tests/m267_exit_criteria.rs`

## Context

The M138 `Image` widget carries pixels the app already has: the app embeds
premultiplied RGBA8 bytes and the widget pushes one image primitive. It has
no story for the far more common case, an app holding a *source* rather than
a pixmap: an inline SVG for a toolbar glyph, an SVG file, a PNG or a JPEG
loaded from disk. Writing a parser or a decoder here would be the framework
owning a hard problem it should adopt (A2), so this milestone adopts the
proven cores and owns only the composition.

The row assigns `widgets/render`. The crate DAG (ADR-9) allows
`alacer-widgets` to depend on `alacer-core` and `alacer-view` only, so the
widget-tier implementation lives in `alacer-widgets`; `alacer-render`
consumes the resulting image primitive unchanged and needs no new code. The
icon is a widget, and the rasterizer's output is the vocabulary the renderer
already draws.

## Decision

### The adopted cores (A2/A5, never forked)

| Crate | Version | Features | Job |
| --- | --- | --- | --- |
| `usvg` | 0.49.0 | `default-features = false` | Parse SVG into a renderable tree |
| `resvg` | 0.49.0 | `default-features = false` | Rasterize the tree through `tiny-skia` |
| `image` | 0.25.10 | `default-features = false`, `png`, `jpeg` | Decode PNG and JPEG |
| `tiny-skia` | 0.12.0 | workspace | The pixmap the SVG renders into |

The versions are the newest cached in the local registry and all declare an
MSRV below the workspace's (`usvg`/`resvg` 1.85, `image` 1.88). The feature
cuts are deliberate: `usvg`'s text, system-font, SVGZ and writer features are
off (icons are shapes, not text documents), `resvg`'s raster-images feature
is off (the SVG never embeds a bitmap here), and `image` enables exactly the
two formats the milestone names.

### The widget

`Icon` (in `alacer-widgets`) is a named picture (`Role::Image`, mandatory
name per ADR-5, no focus, no actions) with an `IconSource`:

- `IconSource::Svg(Arc<[u8]>)` — parsed by `usvg`, fitted into the requested
  box preserving aspect ratio and centered, rasterized by `resvg` into a
  premultiplied RGBA8 pixmap of exactly the requested size.
- `IconSource::Raster(Arc<[u8]>)` — decoded by `image` from PNG or JPEG,
  converted to RGBA8 and premultiplied. The decoded bitmap keeps its natural
  dimensions; the image primitive's destination rect does any scaling.

Paint is the existing vocabulary: one `alacer_core::scene::Image` primitive
with the rasterized bytes. The renderer learns nothing new.

### The cache policy

Rasterizing is the expensive step, so `IconCache` is a bounded LRU:

- **Key:** `(source hash, width, height)`. The source hash is an
  `FxHasher` digest of the source kind, the source bytes and the requested
  tint (a recolored icon is a different raster, so it must be a different
  key). The hash is process-local, never persisted.
- **Capacity:** `Icon::DEFAULT_CACHE_CAPACITY` (32) by default; `new`
  clamps a zero request to one, `cache_capacity` and `shared_cache` let an
  app size or hoist it.
- **Policy:** a hit moves the key to the most-recent end and counts a hit;
  a miss rasterizes, inserts and evicts the least-recent key while over
  capacity. A failed rasterize counts a miss and caches nothing.
- **Observability:** `Icon::cache_stats` returns `{ hits, misses, entries }`;
  `clear` empties the map but keeps the counters' history.

### The icon vocabulary

`IconName` is the themed set: four 24×24 monochrome inline SVGs, drawn in
opaque black so a tint can recolor them while preserving alpha.

| Variant | Word | Shape |
| --- | --- | --- |
| `Check` | Check | A tick (`M20 6 9 17l-5-5`) |
| `ChevronDown` | Chevron down | A downward caret (`m6 9 6 6 6-6`) |
| `Close` | Close | An X (`M18 6 6 18M6 6l12 12`) |
| `Search` | Search | A magnifier (circle + handle) |

`IconName::ALL` is the exhaustive list. The set is used by a real control:
`Button::icon(IconName)` paints the icon before its label at the button's own
text color and widens its measured box; the label stays the accessible name
(the icon is decoration the name already covers).

### Refusals

`IconError` is the named taxonomy: `NoSource`, `EmptySize`,
`TooLarge` (over `MAX_ICON_DIMENSION`, 4096 px), `Svg`, `Raster`,
`EmptyRaster`. A malformed SVG or an undecodable raster paints nothing; it
never panics and never guesses a pixel.

## Consequences

- An app can present an SVG or a PNG/JPEG through the same image primitive it
  already used for raw pixels.
- The cache makes repeated frames cheap and makes a recolored icon a cache
  miss rather than a stale hit.
- The adopted cores stay upstream's: no parser, no decoder and no fork lives
  in this repository (A5).
- **Not done here.** No SVG text (the `usvg` text feature is off, so a text
  element renders as the parser's default rather than through Alacer's text
  stack); no SVGZ, embedded raster images, GIF or WebP; no SMIL/CSS animation
  (an icon is one static frame); no tint field on the image primitive (the
  tint is baked into the cached raster); the raster source is not resized
  during decode (the destination rect scales it).
