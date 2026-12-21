//! App font registration (M242, ADR-0226).
//!
//! fontique already owns the font collection: every registered family is a
//! normal member of it, matched by weight, style and width exactly like a
//! system family. What this module adds is the app-facing half:
//!
//! - **registration from bytes or a path**, under a stable family name the
//!   app chooses (never the name inside the file), one face at a time — the
//!   same family name accumulates faces, so a regular, a bold and an italic
//!   file become one family the matcher can pick from;
//! - **the request**: the primary family heads every shape's family list,
//!   and the weight, style and variation axes ride the shaping request.
//!   fontique tries every requested family before the per-script system
//!   chain, so an explicit family wins for the characters it covers while
//!   the M241 fallback still covers the scripts it does not;
//! - **the resolution as data**: [`TextContext::registered_faces`] and
//!   [`TextContext::match_face`] answer what the collection holds and what
//!   the matcher would pick, so a suite can assert a face resolved instead
//!   of trusting a shape's pixels.
//!
//! Variable fonts: parley 0.12 exposes `StyleProperty::FontVariations`, so
//! the axes are wired (`wght`, `wdth`, `slnt`, `ital`, `opsz`, or any custom
//! tag) rather than emulated with named instances (ADR-0226).

use crate::TextContext;
use parley::fontique::{Blob, FontInfoOverride, FontWeight, FontWidth};
use std::path::Path;

pub use parley::FontVariation;
pub use parley::fontique::FontStyle;
pub use parley::setting::Tag;

/// One face of an app font family: the weight and style a registered font
/// file answers.
///
/// Weight is the OpenType scale (1–1000; 100–900 the usual faces, 400 the
/// regular one). Style is fontique's own: normal, italic, or oblique with an
/// optional angle. Width is the font's own (no override is offered).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FontFace {
    /// The face's OpenType weight (1–1000; 400 regular, 700 bold).
    pub weight: u16,
    /// The face's style: normal, italic, or oblique.
    pub style: FontStyle,
}

impl FontFace {
    /// The regular face: weight 400, upright.
    pub const REGULAR: Self = Self {
        weight: 400,
        style: FontStyle::Normal,
    };

    /// A face at `weight` and `style`.
    #[must_use]
    pub const fn new(weight: u16, style: FontStyle) -> Self {
        Self { weight, style }
    }

    /// This face at another weight (the builder door).
    #[must_use]
    pub const fn with_weight(self, weight: u16) -> Self {
        Self { weight, ..self }
    }

    /// This face in another style (the builder door).
    #[must_use]
    pub const fn with_style(self, style: FontStyle) -> Self {
        Self { style, ..self }
    }

    /// The face as fontique's weight type.
    fn fontique_weight(self) -> FontWeight {
        FontWeight::new(f32::from(self.weight))
    }
}

impl Default for FontFace {
    fn default() -> Self {
        Self::REGULAR
    }
}

/// The faces a family holds, deduplicated, in registration order.
///
/// The answer is the collection's truth after matching metadata overrides:
/// a file registered twice under one family appears once per declared face,
/// and a family the collection does not know answers empty.
impl TextContext {
    /// Registers one face of `family` from font bytes.
    ///
    /// The family name is the app's, used verbatim (trimmed) whatever the
    /// file's own family is; registering again under the same name adds a
    /// face to that family rather than replacing it. Answers whether at least
    /// one face landed in the collection (`false` for an empty family name or
    /// bytes no font parser accepts).
    ///
    /// A landed registration clears the layout cache and the family-name
    /// cache: the collection the shapes resolve against changed.
    pub fn register_font_bytes(
        &mut self,
        family: &str,
        bytes: impl Into<Vec<u8>>,
        face: FontFace,
    ) -> bool {
        let family = family.trim();
        if family.is_empty() {
            return false;
        }
        let registered = self.font.collection.register_fonts(
            Blob::from(bytes.into()),
            Some(FontInfoOverride {
                family_name: Some(family),
                width: None,
                style: Some(face.style),
                weight: Some(face.fontique_weight()),
                axes: None,
            }),
        );
        let landed = registered.iter().any(|(_, fonts)| !fonts.is_empty());
        if landed {
            self.cache.clear();
            self.family_names.clear();
        }
        landed
    }

    /// Registers one face of `family` from a font file at `path`.
    ///
    /// The file is read once into memory (fontique keeps the bytes, not the
    /// handle), then registered exactly as [`Self::register_font_bytes`]
    /// does. Answers whether a face landed; an unreadable path is the
    /// caller's `Err`.
    ///
    /// # Errors
    ///
    /// Propagates the [`std::io::Error`] of the file read.
    pub fn register_font_path(
        &mut self,
        family: &str,
        path: impl AsRef<Path>,
        face: FontFace,
    ) -> std::io::Result<bool> {
        let bytes = std::fs::read(path)?;
        Ok(self.register_font_bytes(family, bytes, face))
    }

    /// Installs the app's primary family (M242): the family every shape
    /// requests first, ahead of the system UI family.
    ///
    /// A registered family therefore wins over the system default for every
    /// character it covers; characters it does not cover still fall through
    /// the system chain and the M241 fallback list. `None` (or an empty name)
    /// removes it, returning the system UI family to the head. Answers
    /// whether the request changed (`false` for an equal ask, the idle rule);
    /// a change clears the layout cache, because the families are part of
    /// the shape.
    pub fn set_primary_family(&mut self, family: Option<&str>) -> bool {
        let next = family
            .map(str::trim)
            .filter(|name| !name.is_empty())
            .map(str::to_owned);
        if next == self.primary_family {
            return false;
        }
        self.primary_family = next;
        self.cache.clear();
        true
    }

    /// The installed primary family, in request order.
    #[must_use]
    pub fn primary_family(&self) -> Option<&str> {
        self.primary_family.as_deref()
    }

    /// Installs the requested weight (M242): the shaper matches every
    /// family's faces by it. Answers whether it changed (the idle rule); a
    /// change clears the layout cache.
    pub fn set_font_weight(&mut self, weight: u16) -> bool {
        let next = FontWeight::new(f32::from(weight));
        if next == self.weight {
            return false;
        }
        self.weight = next;
        self.cache.clear();
        true
    }

    /// The requested weight, 400 when unset.
    #[must_use]
    pub fn font_weight(&self) -> u16 {
        weight_u16(self.weight)
    }

    /// Installs the requested style (M242): normal, italic, or oblique.
    /// Answers whether it changed (the idle rule); a change clears the
    /// layout cache.
    pub fn set_font_style(&mut self, style: FontStyle) -> bool {
        if style == self.style {
            return false;
        }
        self.style = style;
        self.cache.clear();
        true
    }

    /// The requested style, normal when unset.
    #[must_use]
    pub const fn font_style(&self) -> FontStyle {
        self.style
    }

    /// Installs the variation axis settings (M242): the OpenType tags the
    /// shaping request carries to a variable font (`wght`, `wdth`, `slnt`,
    /// `ital`, `opsz`, or any custom axis the face declares).
    ///
    /// Entries are normalized: non-finite values dropped (an axis value is a
    /// number, never NaN or an infinity), a repeated tag keeps its last
    /// occurrence (CSS's later-declaration-wins), and the result is sorted by
    /// tag (the order parley's resolver uses). A face without the axis
    /// ignores the setting. Answers whether the list changed (the idle
    /// rule); a change clears the layout cache.
    pub fn set_font_variations<I>(&mut self, variations: I) -> bool
    where
        I: IntoIterator<Item = FontVariation>,
    {
        let mut next: Vec<FontVariation> = Vec::new();
        for variation in variations {
            if !variation.value.is_finite() {
                continue;
            }
            if let Some(existing) = next.iter_mut().find(|held| held.tag == variation.tag) {
                *existing = variation;
            } else {
                next.push(variation);
            }
        }
        next.sort_by_key(|variation| variation.tag);
        if next == self.variations {
            return false;
        }
        self.variations = next;
        self.cache.clear();
        true
    }

    /// The installed variation settings, sorted by tag.
    #[must_use]
    pub fn font_variations(&self) -> &[FontVariation] {
        &self.variations
    }

    /// The faces the collection holds for `family`, deduplicated, in
    /// registration order.
    ///
    /// A collection scan is linear in installed families; this is a
    /// diagnostic door (the m242 suite reads it), not a shaping path.
    #[must_use]
    pub fn registered_faces(&mut self, family: &str) -> Vec<FontFace> {
        let Some(info) = self.font.collection.family_by_name(family) else {
            return Vec::new();
        };
        let mut faces: Vec<FontFace> = Vec::new();
        for font in info.fonts() {
            let face = FontFace {
                weight: weight_u16(font.weight()),
                style: font.style(),
            };
            if !faces.contains(&face) {
                faces.push(face);
            }
        }
        faces
    }

    /// The face fontique's matcher picks for `(family, weight, style)`, or
    /// `None` when the family is unregistered.
    ///
    /// The same nearest-weight matching the shaper uses, read as data: the
    /// suite asserts a registered bold face resolves at 700 instead of
    /// trusting the shape's pixels.
    #[must_use]
    pub fn match_face(&mut self, family: &str, weight: u16, style: FontStyle) -> Option<FontFace> {
        let info = self.font.collection.family_by_name(family)?;
        let font = info.match_font(
            FontWidth::default(),
            style,
            FontWeight::new(f32::from(weight)),
            false,
        )?;
        Some(FontFace {
            weight: weight_u16(font.weight()),
            style: font.style(),
        })
    }
}

/// The OpenType weight as the `u16` the API speaks: rounded and clamped to
/// the 1–1000 scale the format defines.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "font weights are the OpenType 1–1000 scale, clamped before the cast (ADR-0226)"
)]
pub(crate) fn weight_u16(weight: FontWeight) -> u16 {
    weight.value().round().clamp(0.0, 1000.0) as u16
}

#[cfg(test)]
mod tests {
    use super::{FontFace, FontStyle, FontVariation, Tag};
    use crate::TextContext;

    #[test]
    fn faces_are_builders_over_the_regular_base() {
        let face = FontFace::REGULAR
            .with_weight(700)
            .with_style(FontStyle::Italic);
        assert_eq!(face.weight, 700);
        assert_eq!(face.style, FontStyle::Italic);
        assert_eq!(FontFace::default(), FontFace::REGULAR);
    }

    #[test]
    fn the_primary_family_is_normalized_and_heads_the_request() {
        let mut ctx = TextContext::new();
        assert_eq!(ctx.primary_family(), None, "the absence is the base");
        assert!(
            ctx.set_primary_family(Some("  Alacer Test  ")),
            "a new family lands"
        );
        assert_eq!(ctx.primary_family(), Some("Alacer Test"), "trimmed");
        assert!(
            !ctx.set_primary_family(Some("Alacer Test")),
            "an equal ask lands nothing (the idle rule)"
        );
        assert!(
            ctx.set_primary_family(Some("   ")),
            "a blank name is the absence ask"
        );
        assert_eq!(ctx.primary_family(), None);
        assert!(
            !ctx.set_primary_family(None),
            "clearing the absence is idle"
        );
    }

    #[test]
    fn weight_and_style_requests_report_and_invalidate() {
        let mut ctx = TextContext::new();
        let _ = ctx.layout_text("cache me", 16.0, None);
        assert_eq!(ctx.font_weight(), 400);
        assert_eq!(ctx.font_style(), FontStyle::Normal);
        assert!(ctx.set_font_weight(700), "a new weight lands");
        assert_eq!(ctx.font_weight(), 700);
        assert!(
            !ctx.set_font_weight(700),
            "an equal weight lands nothing (the idle rule)"
        );
        assert!(
            ctx.cache().is_empty(),
            "the weight is part of the shape, so the cache starts over"
        );
        assert!(
            ctx.set_font_style(FontStyle::Oblique(Some(14.0))),
            "a new style lands"
        );
        assert_eq!(ctx.font_style(), FontStyle::Oblique(Some(14.0)));
        assert!(!ctx.set_font_style(FontStyle::Oblique(Some(14.0))));
    }

    #[test]
    fn variations_are_normalized_sorted_and_deduplicated() {
        let mut ctx = TextContext::new();
        let weight = Tag::new(b"wght");
        let width = Tag::new(b"wdth");
        assert!(
            ctx.set_font_variations([
                FontVariation::new(weight, 300.0),
                FontVariation::new(width, 75.0),
                FontVariation::new(weight, 700.0),
                FontVariation::new(Tag::new(b"slnt"), f32::NAN),
            ]),
            "a new list lands"
        );
        let installed = ctx.font_variations().to_vec();
        assert_eq!(
            installed,
            [
                FontVariation::new(width, 75.0),
                FontVariation::new(weight, 700.0),
            ],
            "the later weight wins, the NaN axis is dropped, tags sort"
        );
        assert!(
            !ctx.set_font_variations(installed),
            "an equal list lands nothing (the idle rule)"
        );
    }

    #[test]
    fn an_empty_family_or_unparsable_bytes_registers_nothing() {
        let mut ctx = TextContext::new();
        assert!(
            !ctx.register_font_bytes("", vec![0, 1, 2, 3], FontFace::REGULAR),
            "an empty family name is refused"
        );
        assert!(
            !ctx.register_font_bytes("Alacer Junk", vec![0, 1, 2, 3], FontFace::REGULAR),
            "bytes no font parser accepts register no face"
        );
        assert_eq!(ctx.registered_faces("Alacer Junk"), []);
        assert_eq!(ctx.match_face("Alacer Junk", 400, FontStyle::Normal), None);
    }
}
