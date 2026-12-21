# ADR-0220: M277 scope — the token table exports as a stable schema, and the theme audits its own contrast

- **Status:** Accepted (2026-12-21)
- **Implements:** `docs/roadmap-production.md` §5, row M277
- **Inputs:** ADR-0192 (M187: the typed theme token table), ADR-0208 (M280: the WCAG 2.2 AA mapping and the contrast math), ADR-0213 (M285: the high-contrast variant), ADR-0079 (the theme seam), ADR-0188 (M182: the sealed public surface)
- **Companion suite:** `crates/alacer-testing/tests/m277_exit_criteria.rs`
- **Companion example:** `crates/alacer/examples/theme_export.rs`

## Context

M187 gave the theme a typed vocabulary (`ThemeTokens`, `Palette`, `Spacing`,
`Radius`, `Typography`, `Density`) and M280 wrote the WCAG contrast math in
`alacer_testing::wcag` to audit the canon. Both facts stop at the crate
boundary that matters least for an app author: the token table had no
machine-readable export, and an app could not check its own palette without
depending on the testing harness.

The ask is two exports and one audit, all in `alacer-core`:

1. the token table as JSON, a documented stable schema;
2. the same table as CSS custom properties, for a web view or a design tool;
3. the WCAG ratio and an AA audit on `ThemeTokens` itself.

The repo has one contrast implementation, and this milestone must not make a
second: the math moves into core's color module and `alacer_testing::wcag`
re-exports it, so M280's vocabulary keeps its names while the formula is
written once.

## Decision

### JSON: `alacer.theme-tokens` version 1

`ThemeTokens::to_json()` is a pure function that writes this document by
hand (core has no serde dependency, and none is added):

```json
{
  "schema": "alacer.theme-tokens",
  "version": 1,
  "density": "comfortable",
  "color": {
    "surface": "#F5F6F8",
    "panel": "#FFFFFF",
    "accent": "#2563EB",
    "accent_pressed": "#1D4ED8",
    "selection": "#2563EB40",
    "text": "#0F172A",
    "text_muted": "#64748B",
    "border": "#CBD5E1",
    "on_accent": "#FFFFFF"
  },
  "spacing_px": { "xs": 2, "sm": 4, "md": 8, "lg": 12, "xl": 16 },
  "radius_px": { "sm": 2, "md": 4, "lg": 6, "pill": 999 },
  "typography": { "body_px": 16, "line_height": 1.25 }
}
```

The schema's rules, which are the compatibility promise:

- `schema` and `version` identify the document; a breaking shape change
  bumps `version` and adds a key, it never silently renames one.
- Colors are uppercase hex strings: `#RRGGBB` when the alpha is `255`,
  `#RRGGBBAA` otherwise. The canon's only translucent token is `selection`
  (alpha 64), so the eight-digit form appears exactly there. Six digits mean
  opaque, never "alpha omitted".
- Units live in the key names, not in the values: `spacing_px` and
  `radius_px` are logical pixels, `typography.body_px` is pixels, and
  `typography.line_height` is the unitless multiplier.
- Numbers are JSON numbers (f32's shortest round-tripping decimal form). A
  non-finite token serializes as `null`, because JSON has no NaN or
  infinity; the shipped tokens are all finite.
- `density` is `"comfortable"` or `"compact"` and names the variant the
  spacing scale was resolved from.

Key order is fixed by the writer for reproducibility. Consumers must key by
name, not position.

### CSS: the `--alacer-*` vocabulary

`ThemeTokens::to_css()` writes one `:root` block with exactly one
declaration per token:

```css
:root {
  --alacer-color-surface: #F5F6F8;
  --alacer-color-accent-pressed: #1D4ED8;
  --alacer-spacing-md: 8px;
  --alacer-radius-pill: 999px;
  --alacer-typography-body: 16px;
  --alacer-typography-line-height: 1.25;
  --alacer-density: comfortable;
}
```

The naming rule is `--alacer-<group>-<token>`, with the Rust field's snake
case becoming kebab case (`accent_pressed` → `accent-pressed`,
`text_muted` → `text-muted`, `on_accent` → `on-accent`). Lengths carry their
`px` unit; the line height and the density are unitless. The color values
are the JSON hex rule verbatim, so the two exports never disagree.

### Contrast in the theme API

The formula moves to `alacer_core::color` as the free functions
`relative_luminance` and `contrast_ratio`; `alacer_testing::wcag` re-exports
them and keeps its `composite` wrapper (`Color::over`). The theme adds:

- `ThemeTokens::contrast((foreground, background)) -> f32` — the WCAG ratio,
  compositing both colors to opaque first.
- `ThemeTokens::audit() -> Vec<(&'static str, f32, f32)>` — every *required*
  pair below AA as `(name, ratio, minimum)`; empty means pass.
- `ThemeTokens::assert_aa() -> Result<(), Vec<...>>` — the audit as a
  checked result.

The audited pairs are the theme's documented set: text on surface, text on
panel, muted text on panel and surface, on-accent text on accent and
accent-pressed, accent text on surface, text on the composited selection,
and the non-text accent, indicator, border and popup-surface pairs. The
disabled-label pair is deliberately absent: WCAG exempts inactive
components, and M280/M285 already document why no palette can make one
shared role both an outline and a readable disabled fill. The canon's
failing set is therefore exactly M280's four documented pairs, and the
high-contrast variant's is empty.

`ContrastVerdict` is a public type *alias* for the tuple, not a new struct:
the M182 seal's table (ADR-0188) stays complete without a new
classification row, and the tuple is read, never constructed, by consumers.

## Consequences

- An app can export its palette to a design tool or a web view, and check
  its own AA compliance without pulling in `alacer-testing`.
- The contrast formula has one home; M280's tests still call the same names
  through the re-export, and a drift in either would fail both suites.
- The JSON and CSS exports are pure and allocation-only (`String`), so they
  can run at startup or in a build script with no pipeline.
- **Not done here.** No serde dependency; no import/deserialization path
  (the schema is an export); no CSS file for the high-contrast variant
  beyond the same function over `ThemeTokens::HIGH_CONTRAST`; no HTML demo
  page. The audit reports contrast only — target size, focus visibility and
  the rest of the WCAG matrix stay M280's.
