# ADR-0274: M235 scope — the Windows chrome states only what the toolkit owns

- **Status:** Accepted (2026-12-23)
- **Implements:** `docs/roadmap-production.md` §5, row M235
- **Companion suite:** `crates/alacer-testing/tests/m235_exit_criteria.rs`

## Context

The Windows window had winit's defaults. The tempting reading of "DWM dark
mode, snap layouts, min/max" is four knobs; the honest one is one knob and
two OS behaviors: the dark titlebar material (a theme the toolkit can ask
for), the rounded-corner preference (a DWM attribute winit exposes), while
snap layouts belong to the caption buttons and minimize/maximize to the
lifecycle (M214). A fake knob for the OS's own behavior would be worse
than none.

## Decision

- `dark_titlebar` applies on every OS with a titlebar (the macOS-only block
  was the accident): `with_theme(Some(Theme::Dark))`.
- `WindowConfig::with_rounded_corners(bool)` (default true) maps to
  `CornerPreference::Round`/`DoNotRound` under `#[cfg(target_os = "windows")]`
  at the one `attributes()` door. Other platforms carry the setting.
- Snap layouts and min/max are documented as OS/lifecycle behavior, not
  configuration.
- The DWM material (backdrop) stays the OS default; a future row can add it
  if an app needs Mica/Acrylic.
- What DWM actually draws is a manual check on a Windows host: `[H]`,
  **UNVERIFIED** here (this host is macOS).

## Consequences

- The stated surface is exactly what the toolkit controls.
- The live leg is a recorded ask, not a claim.
- The dark material is one shared setting, so macOS and Windows cannot
  drift.
