//! The font registry: interned font tags shared by layout, rasterization, and
//! the scene journal.
//!
//! A glyph carries a `font_id: u64`; renderers resolve it to actual bytes
//! here. Interning deduplicates by blob identity so each font file is held
//! exactly once.
//!
//! The registry keeps the shared [`FontData`] handle, not a private copy of
//! its bytes (M258): a font blob is already an `Arc`-backed resource, so a
//! clone is a refcount bump. Copying the bytes (the pre-M258 shape) doubled
//! the resident cost of the system UI font, ~7.9 MB on macOS. The legacy
//! [`FontRegistry::font_data`] accessor still answers owned bytes, but only
//! when a caller asks for them; the render path resolves through
//! [`FontRegistry::font`].

use parley::FontData;
use rustc_hash::FxHashMap;
use std::sync::Arc;

/// Interned font storage: tag → shared font handle (bytes + collection index).
///
/// Deduplication uses the blob's own unique id (linebender resource handles
/// carry one) — no pointer arithmetic, no byte copying.
#[derive(Debug, Default)]
pub struct FontRegistry {
    by_blob: FxHashMap<u64, u64>,
    fonts: Vec<(u64, FontData)>,
}

impl FontRegistry {
    /// An empty registry.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Interns a parley font, returning its stable tag.
    ///
    /// The registry keeps a clone of the shared handle; the bytes are not
    /// copied.
    ///
    /// # Panics
    ///
    /// Never for real input: the registry cannot hold more than `usize::MAX`
    /// fonts, which fits `u64` on every supported target (ADR-0172).
    #[must_use]
    pub fn intern(&mut self, font: &FontData) -> u64 {
        let blob_id = font.data.id();
        if let Some(&id) = self.by_blob.get(&blob_id) {
            return id;
        }
        #[expect(
            clippy::expect_used,
            reason = "a registry of at most usize::MAX fonts fits u64 on every supported target (ADR-0172)"
        )]
        let id = u64::try_from(self.fonts.len()).expect("font registry fits u64");
        self.by_blob.insert(blob_id, id);
        self.fonts.push((id, font.clone()));
        id
    }

    /// Resolves a font tag to owned bytes and its collection index.
    ///
    /// This copies the blob's bytes; the render path uses [`Self::font`],
    /// which shares them.
    #[must_use]
    pub fn font_data(&self, id: u64) -> Option<(Arc<[u8]>, u32)> {
        self.font(id).map(|font| {
            let bytes: Arc<[u8]> = Arc::from(font.data.as_ref());
            (bytes, font.index)
        })
    }

    /// Resolves a font tag to the shared font handle, without copying bytes.
    #[must_use]
    pub(crate) fn font(&self, id: u64) -> Option<FontData> {
        self.fonts
            .iter()
            .find(|(tag, _)| *tag == id)
            .map(|(_, font)| font.clone())
    }

    /// Number of interned fonts.
    #[must_use]
    pub fn len(&self) -> usize {
        self.fonts.len()
    }

    /// `true` when no font is interned.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.fonts.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::FontRegistry;
    use parley::FontData;
    use std::sync::Arc;

    fn fake_font(tag: u8) -> FontData {
        FontData::new(
            linebender_resource_handle::Blob::new(
                Arc::new(vec![tag, 1, 2, 3, 4].into_boxed_slice())
                    as Arc<dyn AsRef<[u8]> + Send + Sync>,
            ),
            0,
        )
    }

    #[test]
    fn interning_the_same_blob_is_stable() {
        let mut registry = FontRegistry::new();
        let font = fake_font(7);
        let a = registry.intern(&font);
        let b = registry.intern(&font);
        assert_eq!(a, b, "same blob → same tag");
        assert_eq!(registry.len(), 1);
    }

    #[test]
    fn distinct_blobs_get_distinct_tags() {
        let mut registry = FontRegistry::new();
        let a = registry.intern(&fake_font(1));
        let b = registry.intern(&fake_font(2));
        assert_ne!(a, b);
        assert_eq!(registry.len(), 2);
    }

    #[test]
    fn resolution_returns_bytes_and_index() {
        let mut registry = FontRegistry::new();
        let id = registry.intern(&fake_font(9));
        let (data, index) = registry.font_data(id).expect("interned");
        assert_eq!(data.as_ref(), &[9, 1, 2, 3, 4]);
        assert_eq!(index, 0);
        assert!(registry.font_data(999).is_none());
    }
}
