//! Font fallback chains (M241, ADR-0195).
//!
//! The shaper already asks fontique for a system fallback per script when a
//! requested family lacks a character: parley itemizes into script segments
//! and sets the fallback key before matching, so a CJK, emoji, symbol,
//! Arabic/Hebrew or Devanagari run shapes with the font the OS resolves for
//! it. What this module adds is the two things that were missing:
//!
//! - **an app fallback list**: ordered family names the app installs on the
//!   [`TextContext`]. They join every shape's family list after the system UI
//!   family, so the shaper tries them *before* the per-script system chain
//!   (fontique only consults fallbacks once every requested family is
//!   exhausted) — explicit preference wins, system coverage still backs it;
//! - **the resolution as data**: [`TextContext::system_fallback`],
//!   [`TextContext::generic_families`] and
//!   [`TextContext::covering_family`] answer what the host actually has, so
//!   a test can assert per-run fonts and no-tofu honestly, and skip with a
//!   named script instead of silently passing when a font is absent.
//!
//! Per-OS availability is a fact of the host, never faked: the suite skips a
//! script the host cannot cover, naming it (ADR-0195).

use crate::TextContext;
use parley::FontContext;
use parley::fontique::{FallbackKey, FamilyId, QueryFamily, QueryStatus};

pub use parley::fontique::{GenericFamily, Script};

impl TextContext {
    /// Installs the app fallback list (M241, ADR-0195): ordered family names,
    /// tried after the system UI family and before fontique's per-script
    /// system fallback chain.
    ///
    /// Names are trimmed, empties dropped and repeats removed (first
    /// occurrence wins), so the list reads exactly as the shaper tries it.
    /// A changed list invalidates the layout cache — a shape is keyed by
    /// text, size and width only, and the families are part of the shape.
    /// Answers whether the list changed (`false` for an equal list, the
    /// idle rule).
    pub fn set_fallback_families<I, S>(&mut self, families: I) -> bool
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        let mut next: Vec<String> = Vec::new();
        for name in families {
            let name = name.into();
            let name = name.trim();
            if name.is_empty() || next.iter().any(|existing| existing == name) {
                continue;
            }
            next.push(name.to_owned());
        }
        if next == self.fallback {
            return false;
        }
        self.fallback = next;
        self.cache.clear();
        true
    }

    /// Drops the app fallback list, returning to the system chain alone.
    /// Answers whether anything changed.
    pub fn clear_fallback_families(&mut self) -> bool {
        if self.fallback.is_empty() {
            return false;
        }
        self.fallback.clear();
        self.cache.clear();
        true
    }

    /// The installed app fallback list, in the order the shaper tries it.
    #[must_use]
    pub fn fallback_families(&self) -> &[String] {
        &self.fallback
    }

    /// The system fallback chain fontique resolves for `script`, as family
    /// names in preference order (the chain parley consults per script
    /// segment when the requested families lack coverage).
    ///
    /// Empty when the OS has no fallback for the script.
    #[must_use]
    pub fn system_fallback(&mut self, script: Script) -> Vec<String> {
        let ids: Vec<FamilyId> = self
            .font
            .collection
            .fallback_families(FallbackKey::from(script))
            .collect();
        self.family_names_of(&ids)
    }

    /// The families registered for a generic family (e.g. [`GenericFamily::Emoji`],
    /// [`GenericFamily::SystemUi`]), as names in preference order.
    #[must_use]
    pub fn generic_families(&mut self, generic: GenericFamily) -> Vec<String> {
        let ids: Vec<FamilyId> = self.font.collection.generic_families(generic).collect();
        self.family_names_of(&ids)
    }

    /// The effective fallback order for `script`: the app list first, then
    /// the system chain, without repeats.
    #[must_use]
    pub fn effective_fallback(&mut self, script: Script) -> Vec<String> {
        let mut chain = self.fallback.clone();
        for family in self.system_fallback(script) {
            if !chain.contains(&family) {
                chain.push(family);
            }
        }
        chain
    }

    /// The first installed family whose font covers `ch`, if any (M241's
    /// honest coverage probe). `None` means the host has no covering font:
    /// the suite then skips the script, naming it, rather than failing on a
    /// font the OS never shipped or passing on tofu.
    #[must_use]
    pub fn covering_family(&mut self, ch: char) -> Option<String> {
        self.covering_families(ch).into_iter().next()
    }

    /// Every installed family whose font covers `ch`, in collection order.
    /// The full list is what a precedence test needs: it can pick a covering
    /// family the system chain would not have chosen.
    #[must_use]
    pub fn covering_families(&mut self, ch: char) -> Vec<String> {
        let index = self.family_index();
        let mut found = Vec::new();
        {
            let FontContext {
                collection,
                source_cache,
            } = &mut self.font;
            let mut query = collection.query(source_cache);
            query.set_families(index.iter().map(|(id, _)| QueryFamily::Id(*id)));
            query.matches_with(|font| {
                if font.charmap().is_some_and(|map| map.map(ch).is_some())
                    && let Some(name) = family_of(&index, font.family.0)
                    && !found.contains(&name)
                {
                    found.push(name);
                }
                QueryStatus::Continue
            });
        }
        found
    }
}

/// The family name for `blob_id` through the collection, cached.
impl TextContext {
    /// Answers the resolved family name of a shaped font blob id: the
    /// collection is scanned once per blob and remembered.
    ///
    /// Every family's every face is compared by the identity of its source
    /// bytes (a path-backed source loads through the source cache once), so
    /// the answer does not depend on the weight or style the shape matched.
    pub(crate) fn family_name(&mut self, blob_id: u64) -> Option<String> {
        if let Some(cached) = self.family_names.get(&blob_id) {
            return cached.clone();
        }
        let mut found = None;
        let FontContext {
            collection,
            source_cache,
        } = &mut self.font;
        let ids: Vec<FamilyId> = collection.family_ids().collect();
        'families: for id in ids {
            let Some(name) = collection.family_name(id).map(str::to_owned) else {
                continue;
            };
            let Some(info) = collection.family(id) else {
                continue;
            };
            for font in info.fonts() {
                if source_cache
                    .get(font.source())
                    .is_some_and(|blob| blob.id() == blob_id)
                {
                    found = Some(name);
                    break 'families;
                }
            }
        }
        self.family_names.insert(blob_id, found.clone());
        found
    }

    /// Every installed family as `(id, name)`, in collection order.
    fn family_index(&mut self) -> Vec<(FamilyId, String)> {
        let ids: Vec<FamilyId> = self.font.collection.family_ids().collect();
        ids.into_iter()
            .filter_map(|id| {
                self.font
                    .collection
                    .family_name(id)
                    .map(|name| (id, name.to_owned()))
            })
            .collect()
    }

    /// Resolves family ids to names; an id the collection cannot name reads
    /// as its numeric identity rather than disappearing.
    fn family_names_of(&mut self, ids: &[FamilyId]) -> Vec<String> {
        ids.iter()
            .map(|id| {
                self.font
                    .collection
                    .family_name(*id)
                    .map_or_else(|| format!("<family {}>", id.to_u64()), str::to_owned)
            })
            .collect()
    }
}

/// The name of family `id` in an index built by `family_index`.
fn family_of(index: &[(FamilyId, String)], id: FamilyId) -> Option<String> {
    index
        .iter()
        .find(|(family, _)| *family == id)
        .map(|(_, name)| name.clone())
}

#[cfg(test)]
mod tests {
    use super::Script;
    use crate::TextContext;

    #[test]
    fn the_app_list_is_normalized_and_reported() {
        let mut ctx = TextContext::new();
        assert!(
            ctx.fallback_families().is_empty(),
            "the absence is the base"
        );
        assert!(
            ctx.set_fallback_families(["  Inter  ", "", "Inter", "Noto Sans CJK"]),
            "a new list lands"
        );
        assert_eq!(
            ctx.fallback_families(),
            ["Inter", "Noto Sans CJK"],
            "trimmed, empties dropped, first occurrence wins"
        );
        assert!(
            !ctx.set_fallback_families(["Inter", "Noto Sans CJK"]),
            "an equal list lands nothing (the idle rule)"
        );
        assert!(ctx.clear_fallback_families(), "the list clears");
        assert!(
            !ctx.clear_fallback_families(),
            "clearing the absence is idle"
        );
    }

    #[test]
    fn a_new_list_invalidates_the_layout_cache() {
        let mut ctx = TextContext::new();
        let _ = ctx.layout_text("cache me", 16.0, None);
        assert!(!ctx.cache().is_empty());
        assert!(ctx.set_fallback_families(["Inter"]));
        assert!(
            ctx.cache().is_empty(),
            "the families are part of the shape, so the cache starts over"
        );
    }

    #[test]
    fn latin_coverage_is_always_present() {
        let mut ctx = TextContext::new();
        assert!(
            ctx.covering_family('A').is_some(),
            "every host that can draw text at all has a Latin font"
        );
    }

    #[test]
    fn the_system_chain_answers_family_names() {
        let mut ctx = TextContext::new();
        // Latin: the system UI generic family must resolve somewhere.
        let ui = ctx.generic_families(parley::fontique::GenericFamily::SystemUi);
        assert!(
            !ui.is_empty(),
            "the system UI family resolves on every host"
        );
        // The chain for a script is names, never numeric placeholders, for
        // the families the collection knows.
        let chain = ctx.system_fallback(Script::from_bytes(*b"Latn"));
        for family in &chain {
            assert!(
                !family.starts_with("<family "),
                "a resolved fallback family is named: {family}"
            );
        }
    }

    #[test]
    fn the_effective_chain_puts_the_app_list_first() {
        let mut ctx = TextContext::new();
        assert!(ctx.set_fallback_families(["Alacer Test Inter"]));
        let effective = ctx.effective_fallback(Script::from_bytes(*b"Latn"));
        assert_eq!(
            effective.first().map(String::as_str),
            Some("Alacer Test Inter"),
            "the app list takes precedence over the system chain"
        );
    }
}
