//! Colors: plain 8-bit RGBA, converted to renderer-native formats at the edges.

/// An 8-bit-per-channel RGBA color.
///
/// Storage is non-premultiplied; renderers convert at the boundary.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
#[non_exhaustive]
pub struct Color {
    /// Red channel, 0–255.
    pub r: u8,
    /// Green channel, 0–255.
    pub g: u8,
    /// Blue channel, 0–255.
    pub b: u8,
    /// Alpha channel, 0–255; 0 is fully transparent.
    pub a: u8,
}

impl Color {
    /// Builds a color from components.
    #[must_use]
    pub const fn new(r: u8, g: u8, b: u8, a: u8) -> Self {
        Self { r, g, b, a }
    }

    /// Builds a fully opaque color.
    #[must_use]
    pub const fn rgb(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b, a: 255 }
    }

    /// Fully opaque white.
    pub const WHITE: Self = Self::rgb(255, 255, 255);
    /// Fully opaque black.
    pub const BLACK: Self = Self::rgb(0, 0, 0);
    /// Fully transparent.
    pub const TRANSPARENT: Self = Self::new(0, 0, 0, 0);

    /// Returns this color with a new alpha channel.
    #[must_use]
    pub const fn with_alpha(self, a: u8) -> Self {
        Self { a, ..self }
    }

    /// Composites this (possibly translucent) color over an opaque
    /// `background`: source-over in non-premultiplied 8-bit RGBA, the
    /// result fully opaque.
    ///
    /// The painted color is the same one a renderer blends on screen, so
    /// replacing a translucent fill with `fill.over(background)` changes
    /// only the alpha channel's *representation*: the pixels on that
    /// background are identical, and nothing behind it shows through.
    /// This is the primitive a reduced-transparency resolution uses.
    #[must_use]
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "the rounded convex combination of two 0..=255 channels is provably in 0..=255"
    )]
    pub fn over(self, background: Self) -> Self {
        let alpha = f64::from(self.a) / 255.0;
        let mix = |front: u8, back: u8| {
            let value = f64::from(front).mul_add(alpha, f64::from(back) * (1.0 - alpha));
            value.round() as u8
        };
        Self::new(
            mix(self.r, background.r),
            mix(self.g, background.g),
            mix(self.b, background.b),
            255,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::Color;

    #[test]
    fn with_alpha_preserves_channels() {
        let c = Color::rgb(10, 20, 30).with_alpha(99);
        assert_eq!(c, Color::new(10, 20, 30, 99));
    }

    #[test]
    fn over_composites_and_returns_an_opaque_color() {
        let background = Color::rgb(200, 100, 50);
        assert_eq!(
            Color::rgb(10, 20, 30).over(background),
            Color::rgb(10, 20, 30),
            "an opaque foreground is its own composite"
        );
        assert_eq!(
            Color::TRANSPARENT.over(background),
            background.with_alpha(255),
            "a transparent foreground is the background"
        );
        let half = Color::new(0, 0, 0, 128).over(Color::WHITE);
        assert_eq!(half.a, 255, "the composite is opaque");
        assert_eq!(half, Color::rgb(127, 127, 127));
    }
}
