# ADR-0195: M241 scope — system and explicit font fallback chains

- **Status:** Accepted (2026-12-21)
- **Implements:** `docs/roadmap-production.md` §5, row M241 (release train R7)
- **Builds on:** ADR-4 (the text stack: parley/fontique/swash), ADR-0189
  (M239's bidi seam), ADR-0011 (the corpus rule)
- **Companion suite:** `crates/alacer-testing/tests/m241_exit_criteria.rs`
- **Companion snapshot:** `crates/alacer-testing/blessed/m241_multiscript_paragraph.png`

## Decision

The text stack already asked fontique for a fallback per script: parley
itemizes a paragraph into script segments, sets a `FallbackKey` (script +
language) before matching each segment, and fontique answers with the
collection's fallback map or the operating system's own chain. What did not
exist was any way to *see* that resolution, any way for an app to *steer* it,
and any proof that a paragraph mixing scripts shapes with covering fonts
instead of tofu. The roadmap's gap line said exactly this: "`fontique` named
but no fallback-chain API".

M241 exposes the chain and proves it, in `alacer-text`:

**The algorithm (the shaper's, now documented).**

1. Parley itemizes the run by script (and emoji-ness) and shapes one
   segment at a time.
2. For each segment it queries fontique with the requested family list,
   then the fallback families for `(script, language)`; an emoji segment
   also appends `GenericFamily::Emoji`.
3. fontique answers the fallback key from its fallback map when the app set
   one, otherwise from the OS system chain (`fallback_families`), caching the
   answer per script.
4. The first font in that order whose character map covers the cluster wins;
   if nothing covers it, the shaper's last-resort font shapes the glyph
   (`.notdef`).

**The explicit list.** `TextContext::set_fallback_families` installs an
ordered list of family names. Every shape then requests
`[SystemUi, …app list]`: fontique tries *every requested family* before it
consults the per-script fallback chain, so the app list takes precedence over
the system chain while the system chain still backs the scripts the app
fonts do not cover. The list is trimmed, de-duplicated (first occurrence
wins) and global to the thread's `TextContext` (the app-wide shaping
context); changing it clears the layout cache, because a shape is keyed by
text, size and width and the families are part of the shape. `clear_…`
returns to the system chain alone. The list is a preference, never a
replacement: an unknown family name is skipped by fontique's name lookup.

**The resolution as data.** `system_fallback(script)` and
`generic_families(generic)` answer fontique's chain as family names in
preference order; `effective_fallback(script)` is the app list followed by
the system chain, without repeats; `covering_family`/`covering_families`
scan the installed collection for a font whose charmap covers a character;
`layout_runs` shapes and answers one `TextRun` per resolved font with its
source range, interned font tag, resolved family name and glyph ids
(`has_notdef` is the tofu predicate). These are diagnostic doors: they do
not change shaping.

**The proof** (`m241_exit_criteria.rs`):

- every script the host covers shapes its exemplar without a `.notdef`
  glyph, resolved to a named family;
- the multi-script paragraph ("Hello 漢字 こんにちは 😀 ∑ مرحبا שלום नमस्ते")
  is shaped run by run: the runs tile the paragraph, no covered script has
  tofu, and a script whose system chain head differs from the UI family
  resolves to a different font than Latin does (a script the UI font itself
  covers, such as the common symbol, is allowed to share it);
- an explicit family that covers Han and is *not* the system chain's head
  wins when installed, and heads the effective chain;
- a changed list invalidates the cache;
- the paragraph is rendered headlessly and blessed as a PNG.

**Per-host availability, recorded not faked.** Coverage is a property of the
machine, so the suite degrades honestly: a script with no covering font is
**skipped with its name on stderr**, never silently passed.
`ALACER_FONT_FALLBACK_STRICT=1` turns every skip into a failure for hosts
whose font set is known. Latin is never skipped: every text-drawing host has
a Latin font. On the recording host (macOS) all cases ran:

| Script     | Resolved family (system chain head / run) |
| ---------- | ----------------------------------------- |
| Latin      | System Font                               |
| Han (CJK)  | Heiti SC                                  |
| Kana       | Hiragino Sans                             |
| Emoji      | Apple Color Emoji (generic)                |
| Symbols    | System Font (covered by the UI font)       |
| Arabic     | Geeza Pro                                 |
| Hebrew     | Lucida Grande                             |
| Devanagari | Kohinoor Devanagari                        |

## Consequences

- An app can prefer its own fonts for every script with one call, and the
  system chain still covers what the app fonts miss.
- Fallback is now observable: a test asserts the font each run resolved to
  and the absence of tofu, instead of trusting a snapshot's pixels.
- The suite's skip messages are the per-OS record. A host that lacks a font
  says so by name; strict mode is the CI escape when the font set is known.
- **Not done here.** No custom font registration (M242); no color emoji or
  complex-script shaping (M243 — Apple Color Emoji is a bitmap font, so the
  outline rasterizer draws no ink for it, though the run resolves and shapes
  without tofu); no per-widget or per-range family list (the context's list
  is global, as shaping is); no language selection at the widget tier (the
  shaper uses parley's default language); fontique's collection-level
  `set_fallbacks` map is not mutated by Alacer (the app list rides the family
  stack, keeping the system chain intact).
- **UNVERIFIED on Linux/Windows.** The algorithm is the adopted cores'; this
  cut's snapshot and coverage record are from macOS only. Linux and Windows
  font sets differ (fontconfig/Noto vs Segoe), which is exactly what the
  skip-and-name policy and the per-OS snapshot tolerance exist for.
