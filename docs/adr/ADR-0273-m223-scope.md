# ADR-0273: M223 scope — the titlebar is configuration, the chrome is the OS's

- **Status:** Accepted (2026-12-23)
- **Implements:** `docs/roadmap-production.md` §5, row M223
- **Companion API:** `alacer_platform::{WindowConfig, TitlebarStyle}`
- **Companion suite:** `crates/alacer-testing/tests/m223_exit_criteria.rs`

## Context

The macOS window used winit's default chrome: a titled bar with traffic
lights outside the content. Production apps need the three other shapes
(a transparent bar over full-size content for a custom header, a hidden
bar, and the overlay style tools use), plus the forced dark material for
apps with their own dark palette. The attributes exist in winit's macOS
extension; what was missing was the configuration vocabulary and the one
mapping point.

## Decision

- `TitlebarStyle { Visible (default), Transparent, Hidden, Overlay }` and
  `WindowConfig::with_titlebar` / `with_dark_titlebar`, `#[non_exhaustive]`
  (the vocabulary can grow with a style).
- The mapping lives at the one `attributes()` door, under
  `#[cfg(target_os = "macos")]`: `Transparent` → transparent bar +
  full-size content; `Hidden` → hidden bar; `Overlay` → transparent bar +
  hidden buttons + full-size content; `Visible` → nothing. The dark
  chrome is `with_theme(Some(Theme::Dark))`.
- On other platforms the setting is carried but inert - the window
  manager owns the chrome (Windows is M235) - and that is documented, not
  silently ignored.
- What the OS actually draws (traffic lights over content, the dark
  material, fullscreen behavior) is a manual check on a real display:
  `[H]`, **UNVERIFIED** here.

## Consequences

- The configuration is tested style by style; the visual result needs a
  human on a Mac.
- A style added later has one arm to extend and one UI table to update.
- The fullscreen interplay is M214's; this row only changes the chrome.
