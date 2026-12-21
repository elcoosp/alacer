# ADR-0213: M285 scope — the OS facts reach motion, transparency and contrast, and the high-contrast variant is audited

- **Status:** Accepted (2026-12-21)
- **Implements:** `docs/roadmap-production.md` §5, row M285
- **Inputs:** ADR-0206 (M251: the animation timeline and its reduced-motion policy), ADR-0083 (the reduced-motion fact), ADR-0085 (the high-contrast fact), ADR-0158 (the reduced-transparency fact), ADR-0192 (M187: the theme token table), ADR-0208 (M280: the WCAG 2.2 AA mapping and the contrast failures)
- **Companion suite:** `crates/alacer-testing/tests/m285_exit_criteria.rs`

## Context

M251 built the motion timeline and gave it a reduced-motion policy, M280
measured the canon palette and found four pairs below AA, and the OS facts
(reduced motion, high contrast, reduced transparency) have been resolved
into `PaintCtx` since ADRs 0083/0085/0158. What no milestone had done was
make conformance executable: prove that the reduced-motion fact really
skips *every* animation, give the transparency fact a theme behavior, and
give the contrast findings an accessible palette that is actually measured.

The canon sweep found no ad-hoc animation to route. `alacer-widgets/src`
holds no `Instant`, no `SystemTime`, no `std::time` read and no elapsed-time
math; the only motion-bearing widget surface is `Canvas`, whose painter is
handed the frame's facts, and the only other animated-looking state is
`Label`'s app-set compose opacity, which is a static value, not a clock. So
the motion work is not a refactor: it is binding the fact to the frame and
proving the timeline's policy over the whole animation vocabulary.

## Decision

### The facts → behavior table

Each fact is resolved once per pass by the pipeline and consulted at one
place. This milestone owns the row's third column for the three facts it
names; `dark`, `accent` and `text_scale` keep their existing consumers.

| Fact (seam method) | Resolved into | Behavior when the fact is **on** | Behavior when **off** |
| --- | --- | --- | --- |
| reduced motion (`SettingSeam::reduced_motion`) | `PaintCtx::reduced_motion`; `Timeline::set_reduced_motion` / `Timeline::tick_with_reduced_motion` | The next tick **completes** every running animation: end value, exactly its one property mask, finished, then idle. No intermediate frame is ever sampled. A mid-flight flip completes on the very next frame. | The animation advances by the clock delta and finishes at its own duration; the first tick is only the baseline. |
| reduced transparency (`SettingSeam::reduced_transparency`) | `PaintCtx::reduced_transparency`; `Palette::with_reduced_transparency` | The palette's one translucent role (`selection`) is composited over `surface` and made opaque (`a = 255`). Nothing behind it shows through; the painted color on the surface is unchanged. | The palette is returned unchanged: the selection keeps its translucent accent tint (`a = 64`). |
| high contrast (`SettingSeam::high_contrast`) | `PaintCtx::high_contrast`; `Palette::for_high_contrast` | The palette is `Palette::HIGH_CONTRAST`, the audited variant below. | The palette is `Palette::CANON`, byte for byte. |

`Palette::resolved(high_contrast, reduced_transparency)` applies both theme
facts at once. The facts reach a theme through the composition seam the
pipeline already owns (`SettingComposer::palette(dark, reduced_motion,
high_contrast, accent, reduced_transparency, text_scale)`), exactly as the
M75/M80/M154 compositions do; the suite installs such a composition and
proves a flip lands the variant in the widgets' `PaintCtx`.

### Motion: the fact rides the frame

`Timeline::tick_with_reduced_motion(clock, reduced)` is `set_reduced_motion`
followed by `tick`, added so an app loop can pass the fact it read in the
same breath as the clock read: no animation advances without consulting the
fact. The policy itself is M251's and unchanged. The conformance matrix
proves it over the full vocabulary:

- three animation kinds — scalar tween, color tween (with an easing), and a
  critically damped spring;
- four animated properties — `Color`, `Opacity`, `Transform` (all `PAINT`)
  and `Geometry` (`LAYOUT`);
- twelve combinations, each completing on the first fact-aware tick with
  **zero elapsed frames**: exactly one report, `finished`, the end value,
  the property's one mask, then an idle tick that requests nothing.

The control case pins the other side: with the fact off, the same first tick
leaves the tween at its start value, still running, requesting nothing
because nothing moved.

### Transparency: the fill becomes opaque, the paint does not move

The palette has exactly one translucent role, the selection highlight. When
the OS asks for reduced transparency, `with_reduced_transparency(true)`
replaces it with `selection.over(surface)`: the same source-over composite a
renderer performs, now baked into an opaque color. The painted pixels on the
surface are identical; only the alpha representation changes, so nothing
behind the selection can show through. The composite primitive is
`Color::over` in core, and the M280 audit's `wcag::composite` now delegates
to it, so the contrast measurement and the transparency resolution can never
disagree about what a translucent color looks like.

This intentionally does not touch `Label`'s compose opacity: that is an
app-authored fade, not an OS surface, and the fact's documented question is
translucency of painted surfaces.

### High contrast: an audited variant, never a canon change

`Palette::HIGH_CONTRAST` is a dark palette: black surface, a mid-gray panel
that is a distinct surface, white body text, a light muted ink, a light
boundary, a bright blue accent with black ink on it. `ThemeTokens::HIGH_CONTRAST`
is that palette with every canon scale (spacing, radius, typography,
density) unchanged. The canon palette and the blessed snapshot corpus do not
move: `for_high_contrast(false)` is `Palette::CANON`.

The M280 pair table is reused verbatim in names, order and content kinds;
the variant's table only changes the palette and holds every non-exempt pair
`Required` (the four canon `AcceptedFailure`s included). Measured with the
M280 WCAG formula:

| Pair | Kind | Min | High-contrast ratio | Canon |
| --- | --- | --- | --- | --- |
| text on surface | text | 4.5 | **21.00:1** | passes |
| text on panel | text | 4.5 | **6.90:1** | passes |
| muted text on panel | text | 4.5 | **5.22:1** | passes |
| muted text on surface | text | 4.5 | **15.91:1** | 4.40:1 accepted failure |
| on-accent text on accent | text | 4.5 | **9.38:1** | passes |
| on-accent text on accent-pressed | text | 4.5 | **6.88:1** | passes |
| accent text on surface | text | 4.5 | **9.38:1** | passes |
| text on selection | text | 4.5 | **14.06:1** | passes |
| disabled label on disabled fill | text | 4.5 | 1.64:1 — **exempt** | exempt |
| accent fill on surface | non-text | 3.0 | **9.38:1** | passes |
| accent outline on panel | non-text | 3.0 | **3.08:1** | passes |
| light indicator on accent | non-text | 3.0 | **9.38:1** | passes |
| border outline on surface | non-text | 3.0 | **9.68:1** | 1.37:1 accepted failure |
| border outline on panel | non-text | 3.0 | **3.18:1** | 1.48:1 accepted failure |
| menu surface on window surface | non-text | 3.0 | **3.04:1** | 1.08:1 accepted failure |

The disabled label is the one exemption and stays one: WCAG exempts
inactive components, and no palette can make a single boundary role both a
visible outline (light on the backgrounds) and a readable disabled fill
against that same outline. The suite asserts the exemption is honest (its
ratio is below AA) rather than pretending it passes.

### The suite

`crates/alacer-testing/tests/m285_exit_criteria.rs` is the exit gate:

- `reduced_motion_completes_every_animation_in_zero_frames` — the 12-case
  matrix above;
- `motion_allowed_still_starts_at_the_beginning` and
  `a_mid_flight_flip_completes_on_the_next_frame` — the controls;
- `the_widget_canon_has_no_ad_hoc_animation_math` — the source sweep;
- `the_canvas_painter_sees_the_flipped_facts_and_the_composed_palette` — the
  facts end to end through the pipeline and a real composition;
- `the_high_contrast_palette_passes_every_required_pair`,
  `the_high_contrast_disabled_label_is_still_exempt`,
  `the_default_palette_is_unchanged` and `transparency_toggles_the_surface_opacity`.

## Consequences

- Reduced motion is now proven over every animation kind and property, not
  one example: the timeline's policy is the canon's answer and the
  fact-aware tick is the one frame door an app needs.
- Reduced transparency has a defined theme behavior with a shared composite
  primitive; the selection's alpha is the only thing it moves.
- The M280 contrast failures have a measured accessible alternative. They
  remain failures of the **default** palette (the canon is unchanged, the
  M284 owner still decides whether to re-bless), but a consumer can now opt
  into a variant where every required pair passes.
- The high-contrast palette does not automatically install itself: like
  every palette decision it rides the composition seam, and the suite shows
  the composition that follows the facts.
- **Not done here.** No canon palette value changed and no snapshot was
  re-blessed; no focus ring or target size was fixed (M284); the disabled
  pair stays exempt; `Label`'s app fade is not reinterpreted as a surface;
  and the real-GPU contrast of the variant is a rendered-pixel question the
  headless harness approximates, not a display measurement.
