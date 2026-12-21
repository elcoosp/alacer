# ADR-0192: M187 scope — the theme tokens are typed, density is a variant, the old constants are aliases

- **Status:** Accepted (2026-12-21)
- **Implements:** `docs/roadmap-production.md` §5, row M187
- **Inputs:** ADR-0079 (the theme seam), ADR-0188 (M182: the sealed surface), `docs/production/api-surface.md`
- **Companion suite:** `crates/alacer-testing/tests/m187_exit_criteria.rs`

## Context

The widget canon borrowed its defaults from ten compile-time constants in
`alacer_widgets::theme` (`SURFACE`, `PANEL`, `ACCENT`, `ACCENT_PRESSED`,
`SELECTION`, `TEXT`, `TEXT_MUTED`, `BORDER`, `FONT_SIZE`, `LINE_HEIGHT`)
plus bare numbers for spacing and corner radius scattered through the
widgets. M73 (ADR-0079) made the *paint* half a runtime seam
(`ThemeSeam`/`Palette`), but the constants stayed the vocabulary, spacing and
radius had no names at all, and there was no density variant.

The freeze needs one typed surface: a token set an app or a future theme
export can read, a density variant that selects a spacing scale, and the old
names kept compiling as deprecated aliases so no consumer breaks on the cut.

## The token table

`alacer_core::theme::ThemeTokens` is the full set; `ThemeTokens::COMFORTABLE`
is the canon and `ThemeTokens::COMPACT` differs only in its spacing and
density.

### Colors (`Palette::CANON`, unchanged from M73)

| Token | Value (RGBA) | Consumers |
| --- | --- | --- |
| `surface` | `245,246,248,255` | window background; the registry's absent `panel` color; harness clear color; platform clear color |
| `panel` | `255,255,255,255` | raised containers; an input's own background; gallery/table panels |
| `accent` | `37,99,235,255` | primary fill; focused rail; active accent |
| `accent_pressed` | `29,78,216,255` | the accent while pressed |
| `selection` | `37,99,235,64` | text-selection highlight |
| `text` | `15,23,42,255` | body text |
| `text_muted` | `100,116,139,255` | muted text; unavailable label |
| `border` | `203,213,225,255` | hairlines; unfocused rail; unavailable fill |
| `on_accent` | `255,255,255,255` | text on the accent |

Access: the named `Palette` fields (already typed) and `Palette::CANON`.

### Spacing (`Spacing`, selected by `Density`)

| Step | Comfortable | Compact | Consumers |
| --- | --- | --- | --- |
| `xs` | 2.0 | 1.0 | link/tab/tree/spin-button padding; tree and table gaps |
| `sm` | 4.0 | 2.0 | checkbox/radio/slider/switch/meter/progress padding; tree gap |
| `md` | 8.0 | 4.0 | menu and text-input padding; table gap |
| `lg` | 12.0 | 8.0 | gallery and group separation |
| `xl` | 16.0 | 12.0 | section separation |

Access: `Spacing::step(SpaceStep)` and `Density::spacing()`.

### Radius (`Radius::CANON`)

| Step | Value | Consumers |
| --- | --- | --- |
| `sm` | 2.0 | spin-button surfaces |
| `md` | 4.0 | checkbox box; menu surface |
| `lg` | 6.0 | button surface |
| `pill` | 999.0 | a clamped-to-half-extent sentinel for pills and thumbs |

Access: `Radius::step(RadiusStep)`.

### Typography (`Typography::CANON`)

| Token | Value | Consumers |
| --- | --- | --- |
| `body` | 16.0 | every text-bearing widget's default font size |
| `line_height` | 1.25 | text layout's line-height multiplier (text input measurement) |

### Density

`Density::{Comfortable, Compact}` is a variant over the spacing scale only.
The rule: `Density::spacing()` resolves `Spacing::COMFORTABLE` or
`Spacing::COMPACT`; `ThemeTokens::with_density` replaces the spacing and the
density field and copies every other token unchanged. `Comfortable` is the
`Default` and the canon; every compact step is strictly smaller than its
comfortable counterpart, so the scale moves monotonically. Density never
repaints a color, retunes a radius, or rescales type.

## The deprecation map

The constants stay in `alacer_widgets::theme` as `#[deprecated]` aliases; the
old names compile, and each note names its replacement.

| Deprecated constant | Replaced by |
| --- | --- |
| `SURFACE` | `Palette::CANON.surface` |
| `PANEL` | `Palette::CANON.panel` |
| `ACCENT` | `Palette::CANON.accent` |
| `ACCENT_PRESSED` | `Palette::CANON.accent_pressed` |
| `SELECTION` | `Palette::CANON.selection` |
| `TEXT` | `Palette::CANON.text` |
| `TEXT_MUTED` | `Palette::CANON.text_muted` |
| `BORDER` | `Palette::CANON.border` |
| `FONT_SIZE` | `Typography::CANON.body` |
| `LINE_HEIGHT` | `Typography::CANON.line_height` |

The workspace's own consumers moved to the tokens; the two tests whose
subject *is* the alias pin (`alacer-widgets`' canon-pin test and
`m73_exit_criteria.rs`' `m73_the_canon_palette_pins_the_constants`) carry a
local `#[allow(deprecated)]` so the pin keeps asserting alias equality rather
than becoming a tautology.

## Consequences

- A consumer reads one typed set (`ThemeTokens`) and a density variant,
  instead of ten constants and bare numbers.
- The default density is byte-identical to the pre-M187 paint: the m187
  suite renders the gallery frame twice through the harness and compares the
  pixel buffers, and `ThemeTokens::default()` is pinned to
  `ThemeTokens::COMFORTABLE`.
- The aliases are a one-minor deprecation runway (M190's semver policy); a
  removal is a later, announced change.
- **Not done here.** No runtime density seam on `PaintCtx` (density is a
  token variant, not a per-frame fact); no JSON/CSS-vars export (M277); no
  contrast checking (M277/M280); widgets still read the comfortable scale by
  default, so a compact app composes with `ThemeTokens::COMPACT` rather than
  a pipeline switch.
