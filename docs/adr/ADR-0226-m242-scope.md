# ADR-0226: M242 scope — app font registration, faces, and variation axes

- **Status:** Accepted (2026-12-21)
- **Implements:** `docs/roadmap-production.md` §5, row M242 (release train R7)
- **Builds on:** ADR-4 (the text stack: parley/fontique/swash), ADR-0195
  (M241's fallback chains), ADR-0011 (the corpus rule)
- **Companion suite:** `crates/alacer-testing/tests/m242_exit_criteria.rs`
- **Companion example:** `crates/alacer/examples/custom_font.rs`

## Decision

The roadmap's gap line read "`fontique` named but no fallback-chain API" for
M241/M242. M241 exposed and proved the fallback chain; what remained was no
way for an app to bring its own font at all. fontique's collection has
carried `register_fonts(blob, FontInfoOverride)` all along — an app could
hand it bytes under an overridden family name, weight and style — but
alacer-text exposed none of it, so an app's own font could only be used by
installing it into the OS.

M242 exposes registration, the request, and the resolution as data, in
`crates/alacer-text/src/fonts.rs`:

**The registration API.**

- `FontFace { weight: u16, style: FontStyle }` names one face: the OpenType
  weight (1–1000; 100–900 the usual faces, 400 regular, 700 bold) and
  fontique's style (normal, italic, or oblique with an optional angle).
  `FontFace::REGULAR`, `new`, `with_weight`, `with_style` are the constructors.
- `TextContext::register_font_bytes(family, bytes, face) -> bool` registers
  one face from bytes.
- `TextContext::register_font_path(family, path, face) -> io::Result<bool>`
  reads the file once (fontique keeps the bytes, not the handle) and
  registers it the same way.
- The family name is the **app's**, trimmed and used verbatim through
  `FontInfoOverride::family_name`; the name inside the file never leaks into
  the request. Registering again under the same name **appends a face** to
  that family (fontique merges by family id), so regular, bold and italic
  files become one family the matcher can pick from.
- An empty family name registers nothing; bytes no font parser accepts
  register nothing (the scanner's honest empty answer). A landed
  registration clears the layout cache and the family-name cache: the
  collection the shapes resolve against changed.

**The request.**

- `set_primary_family(Option<&str>)` installs the app family at the **head**
  of every shape's family list; `primary_family()` reads it back. The list is
  now `[primary, SystemUi, …M241 fallback]`.
- `set_font_weight(u16)` (`font_weight()`), `set_font_style(FontStyle)`
  (`font_style()`) and `set_font_variations(iter)` (`font_variations()`) ride
  the shaping request as `StyleProperty::FontWeight`, `FontStyle` and
  `FontVariations`. Every setter follows the house idle rule: an equal ask
  answers `false` and changes nothing, a changed ask answers `true` and
  clears the layout cache (a shape is keyed by text, size and width; the
  font request is part of the shape).

**Precedence.** fontique tries *every requested family* before the
per-script system fallback chain. An explicit family therefore wins for the
characters it covers; the system UI family and the M241 app fallback list
still back the scripts it does not, and the per-script system chain still
covers what none of them carry. Unregistered family names are skipped by the
name lookup, so a request never fails for naming a font the host lacks.

**The axes decision: wired.** parley 0.12 exposes
`StyleProperty::FontVariations(FontVariations::List(&[FontVariation]))`
(`parlance`'s `{ tag, value }`), so M242 wires real variation settings rather
than emulating axes with named instances. Entries are normalized: non-finite
values are dropped (an axis value is a number, never NaN or an infinity), a
repeated tag keeps its last occurrence (CSS's later-declaration-wins), and
the list is sorted by tag (the order parley's resolver uses). A face without
the axis ignores the setting; `wght`, `wdth`, `slnt`, `ital`, `opsz` and any
custom tag ride the same list. `FontVariation` and `Tag` are re-exported from
`alacer_text::fonts` beside `FontStyle`, so a consumer needs no direct
parley dependency to name an axis.

**The resolution as data.** `registered_faces(family)` answers the collection's
faces for a family (deduplicated, registration order) and
`match_face(family, weight, style)` answers the face fontique's matcher would
pick — the same nearest-weight matching the shaper uses. Both are diagnostic
doors: they do not change shaping.

**The proof** (`m242_exit_criteria.rs`):

- a registered family resolves for its declared weight and style: both faces
  are in `registered_faces`, `match_face` returns each exactly, and a shape at
  400/normal and at 700/italic resolves the registered family;
- an unregistered family falls back: Latin shapes without tofu and never
  resolves to the requested name;
- a registered family wins over the system default: the same text resolves the
  system family before `set_primary_family` and the registered family after;
- the same text in two different font files shapes different glyph ids — the
  shaping really used the font, not a lookalike family name.

**Per-OS limits, recorded not faked.** The repo ships no font binary (a search
of `crates/alacer-testing/blessed` and the assets found none), so the suite and
the example read font files from the host. The suite tries well-known files per
OS (`/System/Library/Fonts/…` on macOS, `/usr/share/fonts/…` on Linux,
`C:\Windows\Fonts\…` on Windows) and then walks the platform font directories
to a bounded depth, preferring small single-face files over `.ttc`
collections. A host with no usable font file is **skipped with its name on
stderr**, never silently passed; `ALACER_FONT_STRICT=1` turns a skip into a
failure. On the recording host (macOS) all four cases ran.

## Consequences

- An app can ship its own fonts and request them with one call each, and the
  system chain still covers what they miss.
- Registration is metadata-driven: the same file may be declared as several
  faces (the suite does exactly this), and a face's weight/style participates
  in fontique's matching like any system face.
- Variation axes are real settings, not named-instance guesses; a variable
  font's axis is one `set_font_variations` call away.
- **Not done here.** No per-widget or per-range family/weight/style request
  (the context's request is global, as shaping is); no width (`wdth` as a
  face attribute) override; no font feature (`liga`, `kern`, …) request; no
  face unloading; no color-font handling (M243); no live-window verification
  of the example (it is built, not run, in headless CI). The example loads a
  system font because no font binary is bundled: embedding one with
  `include_bytes!` is the same two calls, and an app with a licensed font
  does exactly that.
- **UNVERIFIED on Linux/Windows.** The algorithm is the adopted cores'; this
  cut's run is from macOS only. Linux and Windows font sets differ
  (fontconfig/Noto vs Segoe), which is exactly what the path candidates and
  the skip-and-name policy exist for.
