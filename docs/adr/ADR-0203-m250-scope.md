# ADR-0203: M250 scope — the a11y language tier: the document language and inherited runs

- **Status:** Accepted (2026-12-21)
- **Implements:** `docs/roadmap-production.md` §5, row M250 (release train R7)
- **Builds on:** ADR-0127 (M123: the `Language` word and its AccessKit property), ADR-0200 (M245: the localization seam and `Locale`), ADR-0087 (the presence rule: `None` is an honest absence), ADR-5 (the AccessKit contract)
- **Companion suite:** `crates/alacer-testing/tests/m250_exit_criteria.rs`

## Context

M123 gave a widget a way to say which language its text is written in:
`Widget::language()` is a defaulted hook, `Label` and `Heading` override it,
and the sink maps the word onto AccessKit's `Language` property. What the
tree could not say was the language of the *document*: the language every
run is voiced in when nothing declares one. A multilingual app had to tag
each widget by hand, and a tree with no tags at all left the AT to guess.

The missing half is the inheritance relation AccessKit's own contract
already assumes. Its `Language` property is documented as: *"An IETF
language tag. Only set this when it differs from the parent."* A consumer
walks up from a node to the nearest ancestor that set a tag; the root's tag
is the document's language. M250 fills in both ends of that walk: the
document tag at the root, and the declared tags that override it.

The row also assigns `core`, because the document language is not an a11y
invention: it is the locale the message seam formats in. M245 landed
`Locale` and the catalog but no *active* locale — the language the app is
currently showing. That is the fact the a11y tier announces.

## Decision

### The document default

`alacer_core::l10n` gains the active-locale seam beside the plural-rules
seam:

- `install_active_locale(Locale)` installs the thread's document locale
  (re-installing replaces it, so a language switch installs again).
- `active_locale() -> Option<Locale>` reads it.

The a11y sink resolves the document language as
`active_locale().unwrap_or_default()`: the installed locale, or `en`
(`Locale::default()`, the same tail every `Locale::fallback_chain` ends at)
when no assembly site installed one. Absence is not an error here: an app
that never localized is an English document, and saying so is the truth.

### The inheritance rule

- A node's **declared** tag is `Widget::language()`. It is the node's own
  word and rides the snapshot unchanged.
- A node that declares nothing sets nothing. It is voiced in the nearest
  declaring ancestor's language, or the document language when no ancestor
  declares one. Inheritance is therefore *by descent through the tree*, the
  same relation AccessKit's contract names, and it crosses containers,
  headings, labels and the pipeline's announcement region alike.
- The root's own declared tag, when it has one, *is* the document language:
  the app's word at the root wins over the seam's. When the root declares
  nothing, the sink writes the document language there.

The snapshot's `TreeNode::language` stays the declared word (`None` when
none): the document default is not copied onto every descendant. This is a
correctness rule, not a style one. The sink re-emits only the ids in the
a11y delta, so a materialized inherited tag on a descendant would go stale
the moment its ancestor changed language and only the ancestor was
re-emitted. Setting a tag only where it differs is what keeps an incremental
tree truthful.

### The AccessKit mapping

AccessKit's `Language` property, unchanged from M123's mapping:

- The root node carries the document language (`en`, or the active locale's
  normalized tag such as `ja-jp`).
- A widget with a declared tag carries that tag verbatim (`fr-FR` stays
  `fr-FR`: the app's spelling is the word, BCP 47 being case-insensitive).
- Every other node carries no `Language`, and the consumer inherits.

`TreeUpdate` remains the only tree the sink produces; no second channel.

## Consequences

- An AT now voices an untagged tree in the document's language, and a
  declared run in its own, with the inheritance the platform contract
  already specifies.
- The M123 suite stays true without weakening: the declared-word assertions
  (`None` for an untagged label, the tag for a tagged one) are exactly the
  snapshot's contract, and the document default lives at the root.
- A language switch is an install away: `install_active_locale` moves the
  document tag the next full tree build reads. Requesting the re-announcement
  when it changes mid-session is the platform's delta, not a new pipeline
  pass.
- **Not done here.** No bidi/RTL (M239–M240 owns it); no per-run tag *inside*
  one label's text (the unit is the node, as the roadmap's "per-run lang on
  nodes" reads); no locale negotiation, likely-subtags or script detection
  (`Locale` is deliberately not a full BCP 47 canonicalization, ADR-0200).
