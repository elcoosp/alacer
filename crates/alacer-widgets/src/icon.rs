//! The icon tier (M267, ADR-0233): a picture the app names, from SVG or a
//! raster file, painted through the image primitive.
//!
//! The M138 [`crate::Image`] carries pixels the app already has. An icon is
//! the other shape: the app has a *source* (an inline SVG string, an SVG
//! file's bytes, a PNG or a JPEG) and a *box*, and the widget turns the one
//! into the other. The decoding is the adopted cores' work (A2): `usvg`
//! parses the SVG into a renderable tree, `resvg` rasterizes it through
//! `tiny-skia`, and `image` decodes PNG/JPEG. This crate owns only the
//! composition: the request, the refusal, the cache, and the scene
//! primitive.
//!
//! Rasterizing is the expensive part, so the widget caches: a raster is
//! keyed by `(source hash, width, height)` and the cache is a bounded LRU
//! (the default is [`Icon::DEFAULT_CACHE_CAPACITY`] entries). The source
//! hash covers the bytes *and* the requested tint, so a recolored icon is a
//! different key rather than a stale hit. Hit, miss and entry counts are
//! readable through [`Icon::cache_stats`] for tests and diagnostics.
//!
//! The paint path is the existing scene vocabulary: a rasterized icon is
//! one [`alacer_core::scene::Image`] primitive, exactly as if the app had
//! embedded the bytes itself. The widget adds no primitive and the renderer
//! learns nothing new.

use alacer_core::color::Color;
use alacer_core::geom::{Point, Rect, Size};
use alacer_core::num::{f32_to_u32, u32_to_f32};
use alacer_core::scene::{Image as ImagePrimitive, ImageSampling, PaintCtx};
use alacer_core::style::{MeasureSpec, Style};
use alacer_core::widget::{EventResponse, LabelSource, Role, Widget};
use rustc_hash::{FxHashMap, FxHasher};
use std::cell::RefCell;
use std::collections::VecDeque;
use std::fmt;
use std::hash::{Hash, Hasher};
use std::rc::Rc;
use std::sync::Arc;

/// The largest icon edge the rasterizer will allocate, in pixels. A bigger
/// request is a named refusal, never an allocation the app did not ask for.
pub const MAX_ICON_DIMENSION: u32 = 4096;

/// The default themed icon edge, in logical pixels.
pub const DEFAULT_ICON_SIZE: f32 = 16.0;

/// The default icon cache capacity, in rasters.
pub const DEFAULT_ICON_CACHE_CAPACITY: usize = 32;

/// A rasterized icon: premultiplied RGBA8, row-major, exactly
/// `width · height · 4` bytes long — the byte contract
/// [`alacer_core::scene::Image`] spells.
#[derive(Clone)]
pub struct Raster {
    bytes: Arc<[u8]>,
    width: u32,
    height: u32,
}

impl Raster {
    /// The premultiplied RGBA8 bytes the image primitive carries.
    #[must_use]
    pub fn bytes(&self) -> &Arc<[u8]> {
        &self.bytes
    }

    /// The raster's width in pixels.
    #[must_use]
    pub const fn width(&self) -> u32 {
        self.width
    }

    /// The raster's height in pixels.
    #[must_use]
    pub const fn height(&self) -> u32 {
        self.height
    }

    /// Whether any pixel is non-transparent — the "did the SVG draw
    /// anything" question a snapshot or a test asks.
    #[must_use]
    pub fn has_visible_pixels(&self) -> bool {
        self.bytes
            .as_chunks::<4>()
            .0
            .iter()
            .any(|pixel| pixel[3] != 0)
    }
}

impl fmt::Debug for Raster {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Raster")
            .field("width", &self.width)
            .field("height", &self.height)
            .field("bytes", &self.bytes.len())
            .finish()
    }
}

/// Where an icon's pixels come from.
#[derive(Clone)]
pub enum IconSource {
    /// SVG source, parsed by `usvg` and rasterized by `resvg`.
    Svg(Arc<[u8]>),
    /// An encoded raster (PNG or JPEG), decoded by `image`.
    Raster(Arc<[u8]>),
}

impl IconSource {
    /// An SVG source from bytes.
    #[must_use]
    pub fn svg(bytes: impl Into<Arc<[u8]>>) -> Self {
        Self::Svg(bytes.into())
    }

    /// An SVG source from a string slice.
    #[must_use]
    pub fn svg_str(source: &str) -> Self {
        Self::Svg(Arc::from(source.as_bytes()))
    }

    /// An encoded PNG/JPEG source from bytes.
    #[must_use]
    pub fn raster(bytes: impl Into<Arc<[u8]>>) -> Self {
        Self::Raster(bytes.into())
    }

    /// The raw source bytes.
    #[must_use]
    pub fn bytes(&self) -> &Arc<[u8]> {
        match self {
            Self::Svg(bytes) | Self::Raster(bytes) => bytes,
        }
    }

    /// The key hash: the source kind and bytes, plus the tint the caller
    /// asked for (a recolored icon is a different raster, so it is a
    /// different key).
    fn hash(&self, tint: Option<Color>) -> u64 {
        let mut hasher = FxHasher::default();
        match self {
            Self::Svg(bytes) => {
                0_u8.hash(&mut hasher);
                bytes.hash(&mut hasher);
            }
            Self::Raster(bytes) => {
                1_u8.hash(&mut hasher);
                bytes.hash(&mut hasher);
            }
        }
        if let Some(color) = tint {
            color.r.hash(&mut hasher);
            color.g.hash(&mut hasher);
            color.b.hash(&mut hasher);
            color.a.hash(&mut hasher);
        } else {
            u8::MAX.hash(&mut hasher);
        }
        hasher.finish()
    }

    /// Decodes and rasterizes at `width × height`.
    fn rasterize(
        &self,
        width: u32,
        height: u32,
        tint: Option<Color>,
    ) -> Result<Arc<Raster>, IconError> {
        if width == 0 || height == 0 {
            return Err(IconError::EmptySize);
        }
        if width > MAX_ICON_DIMENSION || height > MAX_ICON_DIMENSION {
            return Err(IconError::TooLarge { width, height });
        }
        match self {
            Self::Svg(bytes) => rasterize_svg(bytes, width, height, tint),
            Self::Raster(bytes) => decode_raster(bytes, tint),
        }
    }
}

impl fmt::Debug for IconSource {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Svg(bytes) => f.debug_tuple("Svg").field(&bytes.len()).finish(),
            Self::Raster(bytes) => f.debug_tuple("Raster").field(&bytes.len()).finish(),
        }
    }
}

/// Why an icon could not be rasterized. Every variant is a named refusal:
/// the widget paints nothing, it never guesses a pixel and never panics.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum IconError {
    /// The icon carries no source at all.
    #[error("the icon has no source")]
    NoSource,
    /// The requested box has a zero edge.
    #[error("the icon box is empty: both dimensions must be non-zero")]
    EmptySize,
    /// The requested box exceeds [`MAX_ICON_DIMENSION`].
    #[error("the icon request {width}x{height} exceeds the {MAX_ICON_DIMENSION}px edge")]
    TooLarge {
        /// The requested width.
        width: u32,
        /// The requested height.
        height: u32,
    },
    /// The SVG did not parse.
    #[error("the SVG could not be parsed: {0}")]
    Svg(#[from] usvg::Error),
    /// The encoded raster did not decode.
    #[error("the raster could not be decoded: {0}")]
    Raster(#[from] image::ImageError),
    /// The decoded raster has a zero edge.
    #[error("the decoded raster is empty")]
    EmptyRaster,
}

/// The cache's counters: what a test or a diagnostic reads.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct IconCacheStats {
    /// Lookups that found a cached raster.
    pub hits: u64,
    /// Lookups that had to rasterize.
    pub misses: u64,
    /// Rasters currently held.
    pub entries: usize,
}

/// The cache key: the source hash (bytes + tint) and the requested box.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
struct CacheKey {
    source: u64,
    width: u32,
    height: u32,
}

/// A bounded LRU of rasterized icons, keyed by `(source hash, width,
/// height)`.
///
/// The cache is process-local and not persisted: the hash is a `FxHasher`
/// digest, stable within one run and deliberately not a durable identity.
#[derive(Debug)]
pub struct IconCache {
    capacity: usize,
    entries: FxHashMap<CacheKey, Arc<Raster>>,
    /// Oldest first; a hit moves its key to the back.
    order: VecDeque<CacheKey>,
    hits: u64,
    misses: u64,
}

impl IconCache {
    /// A cache holding at most `capacity` rasters (at least one; a zero
    /// request is clamped, because a cache that holds nothing would
    /// rasterize every frame).
    #[must_use]
    pub fn new(capacity: usize) -> Self {
        Self {
            capacity: capacity.max(1),
            entries: FxHashMap::default(),
            order: VecDeque::new(),
            hits: 0,
            misses: 0,
        }
    }

    /// The configured capacity.
    #[must_use]
    pub const fn capacity(&self) -> usize {
        self.capacity
    }

    /// Rasters currently held.
    #[must_use]
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Whether the cache holds nothing.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// The hit/miss/entry counters.
    #[must_use]
    pub fn stats(&self) -> IconCacheStats {
        IconCacheStats {
            hits: self.hits,
            misses: self.misses,
            entries: self.entries.len(),
        }
    }

    /// Drops every entry; the counters keep their history.
    pub fn clear(&mut self) {
        self.entries.clear();
        self.order.clear();
    }

    /// Rasterizes `source` at `width × height`, or answers the cached
    /// raster when the same key was seen before. A hit moves the key to
    /// the most-recent end; a miss inserts and evicts the least-recent
    /// entry once the capacity is exceeded.
    ///
    /// # Errors
    ///
    /// The source's own refusal ([`IconError`]): an empty box, an oversized
    /// box, a malformed SVG, an undecodable raster.
    pub fn rasterize(
        &mut self,
        source: &IconSource,
        width: u32,
        height: u32,
        tint: Option<Color>,
    ) -> Result<Arc<Raster>, IconError> {
        let key = CacheKey {
            source: source.hash(tint),
            width,
            height,
        };
        if let Some(cached) = self.entries.get(&key).cloned() {
            self.hits += 1;
            self.touch(key);
            return Ok(cached);
        }
        self.misses += 1;
        let raster = source.rasterize(width, height, tint)?;
        self.entries.insert(key, Arc::clone(&raster));
        self.order.push_back(key);
        while self.entries.len() > self.capacity {
            if let Some(oldest) = self.order.pop_front() {
                self.entries.remove(&oldest);
            }
        }
        Ok(raster)
    }

    /// Moves `key` to the most-recent end.
    fn touch(&mut self, key: CacheKey) {
        if let Some(position) = self.order.iter().position(|entry| *entry == key) {
            self.order.remove(position);
        }
        self.order.push_back(key);
    }
}

/// The themed icon vocabulary: the small inline SVGs the canon's controls
/// draw. Each is a 24×24 viewBox, monochrome (the tint supplies the color),
/// and documented beside its source.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum IconName {
    /// A tick: "done", "selected", "valid".
    Check,
    /// A downward caret: "opens a popup", the combo box's arrow.
    ChevronDown,
    /// An X: "dismiss", "clear".
    Close,
    /// A magnifier: "search".
    Search,
}

impl IconName {
    /// Every themed icon, for exhaustiveness tests and pickers.
    pub const ALL: [Self; 4] = [Self::Check, Self::ChevronDown, Self::Close, Self::Search];

    /// The icon's human name (the accessible-word default).
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Check => "Check",
            Self::ChevronDown => "Chevron down",
            Self::Close => "Close",
            Self::Search => "Search",
        }
    }

    /// The inline SVG source: a 24×24 shape drawn in opaque black, so the
    /// tint's alpha-preserving recolor lands cleanly.
    #[must_use]
    pub const fn source(self) -> &'static str {
        match self {
            Self::Check => {
                r##"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="#000" stroke-width="2.5" stroke-linecap="round" stroke-linejoin="round"><path d="M20 6 9 17l-5-5"/></svg>"##
            }
            Self::ChevronDown => {
                r##"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="#000" stroke-width="2.5" stroke-linecap="round" stroke-linejoin="round"><path d="m6 9 6 6 6-6"/></svg>"##
            }
            Self::Close => {
                r##"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="#000" stroke-width="2.5" stroke-linecap="round" stroke-linejoin="round"><path d="M18 6 6 18M6 6l12 12"/></svg>"##
            }
            Self::Search => {
                r##"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="#000" stroke-width="2.5" stroke-linecap="round" stroke-linejoin="round"><circle cx="11" cy="11" r="7"/><path d="m21 21-4.3-4.3"/></svg>"##
            }
        }
    }
}

/// A named icon widget: SVG or raster source, a requested box, a tint and
/// a bounded raster cache.
///
/// # Examples
///
/// ```rust
/// use alacer_core::widget::{Role, Widget};
/// use alacer_widgets::{Icon, IconName};
///
/// let icon = Icon::themed(IconName::Check);
/// assert_eq!(icon.role(), Role::Image);
/// assert_eq!(icon.label().resolve(), "Check");
/// let raster = icon.raster_at(24, 24).expect("the themed SVG rasterizes");
/// assert!(raster.has_visible_pixels());
/// ```
///
/// # Accessibility
///
/// Role `image`; the accessible name is the icon's name (mandatory — an
/// unnamed picture is a blank, ADR-5), with an optional description beside
/// it. It exposes no value or states, advertises no actions, and holds no
/// focus: an icon inside a control is decoration the control's own name
/// already covers.
///
/// # Keyboard
///
/// None: it is not focusable.
pub struct Icon {
    name: String,
    description: Option<String>,
    source: Option<IconSource>,
    tint: Option<Color>,
    width: Option<f32>,
    height: Option<f32>,
    style: Style,
    sampling: ImageSampling,
    cache: Rc<RefCell<IconCache>>,
}

impl Icon {
    /// The default cache capacity the constructors use.
    pub const DEFAULT_CACHE_CAPACITY: usize = DEFAULT_ICON_CACHE_CAPACITY;

    /// An icon named `name` with no source yet (the honest blank until one
    /// is set).
    #[must_use]
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            description: None,
            source: None,
            tint: None,
            width: None,
            height: None,
            style: Style::default(),
            sampling: ImageSampling::Bilinear,
            cache: Rc::new(RefCell::new(IconCache::new(Self::DEFAULT_CACHE_CAPACITY))),
        }
    }

    /// An icon named `name` from SVG source.
    #[must_use]
    pub fn svg(name: impl Into<String>, source: &str) -> Self {
        Self::new(name).source(IconSource::svg_str(source))
    }

    /// An icon named `name` from SVG bytes.
    #[must_use]
    pub fn svg_bytes(name: impl Into<String>, bytes: impl Into<Arc<[u8]>>) -> Self {
        Self::new(name).source(IconSource::svg(bytes))
    }

    /// An icon named `name` from an encoded PNG/JPEG raster.
    #[must_use]
    pub fn raster(name: impl Into<String>, bytes: impl Into<Arc<[u8]>>) -> Self {
        Self::new(name).source(IconSource::raster(bytes))
    }

    /// A themed icon, named by the vocabulary's own word.
    #[must_use]
    pub fn themed(icon: IconName) -> Self {
        Self::new(icon.name()).source(IconSource::svg_str(icon.source()))
    }

    /// A themed icon under a caller-chosen accessible name.
    #[must_use]
    pub fn themed_named(name: impl Into<String>, icon: IconName) -> Self {
        Self::new(name).source(IconSource::svg_str(icon.source()))
    }

    /// Sets the source.
    #[must_use]
    pub fn source(mut self, source: IconSource) -> Self {
        self.source = Some(source);
        self
    }

    /// The alt text beside the name (the M95 description tier): `None` is
    /// the honest absence.
    #[must_use]
    pub fn description(mut self, description: impl Into<String>) -> Self {
        self.description = Some(description.into());
        self
    }

    /// The requested box, in logical pixels. It sets the layout size and
    /// the raster size; without it the icon fills its laid-out box.
    #[must_use]
    pub fn size(mut self, width: f32, height: f32) -> Self {
        self.width = Some(width);
        self.height = Some(height);
        self.style.size.width = Some(width);
        self.style.size.height = Some(height);
        self
    }

    /// Recolors the icon, preserving its alpha (the themed set is
    /// monochrome, so the tint is the whole color).
    #[must_use]
    pub fn color(mut self, color: Color) -> Self {
        self.tint = Some(color);
        self
    }

    /// How the raster samples when the box scales it; the default is
    /// [`ImageSampling::Bilinear`] (a scaled icon reads smoothly).
    #[must_use]
    pub fn sampling(mut self, sampling: ImageSampling) -> Self {
        self.sampling = sampling;
        self
    }

    /// The cache capacity, in rasters (at least one).
    #[must_use]
    pub fn cache_capacity(mut self, capacity: usize) -> Self {
        self.cache = Rc::new(RefCell::new(IconCache::new(capacity)));
        self
    }

    /// Shares an already-built cache (the app hoists one across icons the
    /// way it hoists a canvas painter).
    #[must_use]
    pub fn shared_cache(mut self, cache: Rc<RefCell<IconCache>>) -> Self {
        self.cache = cache;
        self
    }

    /// Layout styles.
    #[must_use]
    pub fn style(mut self, style: Style) -> Self {
        self.style = style;
        self
    }

    /// The cache's counters, for tests and diagnostics.
    #[must_use]
    pub fn cache_stats(&self) -> IconCacheStats {
        self.cache.borrow().stats()
    }

    /// Rasterizes at `width × height` through the cache (the public door the
    /// paint path and tests share).
    ///
    /// # Errors
    ///
    /// The source's refusal ([`IconError`]): no source, an empty or
    /// oversized box, a malformed SVG, an undecodable raster.
    pub fn raster_at(&self, width: u32, height: u32) -> Result<Arc<Raster>, IconError> {
        self.raster_at_tint(width, height, self.tint)
    }

    /// Rasterizes with an explicit tint (the paint path: a control whose
    /// color is only known at paint time).
    fn raster_at_tint(
        &self,
        width: u32,
        height: u32,
        tint: Option<Color>,
    ) -> Result<Arc<Raster>, IconError> {
        let source = self.source.as_ref().ok_or(IconError::NoSource)?;
        self.cache
            .borrow_mut()
            .rasterize(source, width, height, tint)
    }

    /// Paints the icon into `dst` (node-local coordinates), tinted by
    /// `tint` when the caller supplies one.
    pub fn paint_at(&self, ctx: &mut PaintCtx<'_>, dst: Rect, tint: Option<Color>) {
        let width = f32_to_u32(dst.size.width).max(1);
        let height = f32_to_u32(dst.size.height).max(1);
        let Ok(raster) = self.raster_at_tint(width, height, tint) else {
            // The named refusal already happened; the frame paints nothing,
            // never a guessed pixel.
            return;
        };
        ctx.push_image(ImagePrimitive {
            bytes: Arc::clone(raster.bytes()),
            width: raster.width(),
            height: raster.height(),
            src: Rect::new(
                Point::zero(),
                Size::new(u32_to_f32(raster.width()), u32_to_f32(raster.height())),
            ),
            dst,
            clip: None,
            sampling: self.sampling,
        });
    }

    /// Replaces the accessible name in place (view reconciliation).
    pub fn set_name(&mut self, name: impl Into<String>) {
        self.name = name.into();
    }

    /// Replaces the source in place; answers whether it moved (identity of
    /// the shared bytes, the painter's rule).
    pub fn set_source(&mut self, source: Option<IconSource>) -> bool {
        let moved = match (&self.source, &source) {
            (Some(current), Some(next)) => !Arc::ptr_eq(current.bytes(), next.bytes()),
            (None, Some(_)) | (Some(_), None) => true,
            (None, None) => false,
        };
        if moved {
            self.source = source;
        }
        moved
    }
}

impl Widget for Icon {
    fn as_any_mut(&mut self) -> &mut dyn std::any::Any {
        self
    }

    fn role(&self) -> Role {
        Role::Image
    }

    fn label(&self) -> LabelSource {
        LabelSource::text(self.name.clone())
    }

    fn description(&self) -> Option<&str> {
        self.description.as_deref()
    }

    fn style(&self) -> Style {
        self.style.clone()
    }

    fn paint(&self, ctx: &mut PaintCtx<'_>) {
        let dst = Rect::new(Point::zero(), ctx.size());
        self.paint_at(ctx, dst, self.tint);
    }

    fn measure_spec(&self) -> Option<MeasureSpec> {
        match (self.width, self.height) {
            (Some(width), Some(height)) => Some(MeasureSpec::Fixed(Size::new(width, height))),
            _ => None,
        }
    }

    fn on_pointer_event(
        &mut self,
        _ctx: &mut alacer_core::events::EventCtx,
        _event: &alacer_core::events::PointerEvent,
    ) -> EventResponse {
        EventResponse::Ignored
    }
}

/// Rasterizes SVG source into a premultiplied RGBA8 pixmap of exactly
/// `width × height`, fitting the picture inside the box and centering it.
fn rasterize_svg(
    bytes: &[u8],
    width: u32,
    height: u32,
    tint: Option<Color>,
) -> Result<Arc<Raster>, IconError> {
    let options = usvg::Options::default();
    let tree = usvg::Tree::from_data(bytes, &options)?;
    let mut pixmap = tiny_skia::Pixmap::new(width, height).ok_or(IconError::EmptySize)?;
    let svg = tree.size();
    if svg.width() <= 0.0 || svg.height() <= 0.0 {
        return Err(IconError::EmptySize);
    }
    let scale = (u32_to_f32(width) / svg.width()).min(u32_to_f32(height) / svg.height());
    let dx = (u32_to_f32(width) - svg.width() * scale) * 0.5;
    let dy = (u32_to_f32(height) - svg.height() * scale) * 0.5;
    let transform = tiny_skia::Transform::from_scale(scale, scale).post_translate(dx, dy);
    resvg::render(&tree, transform, &mut pixmap.as_mut());
    let mut data = pixmap.data().to_vec();
    if let Some(color) = tint {
        apply_tint(&mut data, color);
    }
    Ok(Arc::new(Raster {
        bytes: Arc::from(data),
        width,
        height,
    }))
}

/// Decodes an encoded PNG/JPEG and premultiplies it to the image
/// primitive's byte contract.
fn decode_raster(bytes: &[u8], tint: Option<Color>) -> Result<Arc<Raster>, IconError> {
    let decoded = image::load_from_memory(bytes)?;
    let rgba = decoded.into_rgba8();
    let (width, height) = rgba.dimensions();
    if width == 0 || height == 0 {
        return Err(IconError::EmptyRaster);
    }
    let mut data = rgba.into_raw();
    premultiply(&mut data);
    if let Some(color) = tint {
        apply_tint(&mut data, color);
    }
    Ok(Arc::new(Raster {
        bytes: Arc::from(data),
        width,
        height,
    }))
}

/// Straight-alpha RGBA8 → premultiplied RGBA8.
fn premultiply(data: &mut [u8]) {
    for pixel in data.as_chunks_mut::<4>().0 {
        let alpha = u32::from(pixel[3]);
        for channel in &mut pixel[..3] {
            let premultiplied = (u32::from(*channel) * alpha + 127) / 255;
            *channel = u8::try_from(premultiplied).unwrap_or(u8::MAX);
        }
    }
}

/// Replaces every pixel's color with `color`, preserving the source's alpha
/// and premultiplying the tint by it.
fn apply_tint(data: &mut [u8], color: Color) {
    for pixel in data.as_chunks_mut::<4>().0 {
        let alpha = u32::from(pixel[3]) * u32::from(color.a) / 255;
        let scale =
            |channel: u8| u8::try_from((u32::from(channel) * alpha + 127) / 255).unwrap_or(u8::MAX);
        pixel[0] = scale(color.r);
        pixel[1] = scale(color.g);
        pixel[2] = scale(color.b);
        pixel[3] = u8::try_from(alpha).unwrap_or(u8::MAX);
    }
}

#[cfg(test)]
mod tests {
    use super::{Icon, IconCache, IconError, IconName, IconSource, MAX_ICON_DIMENSION, Raster};
    use alacer_core::widget::{Role, Widget};
    use std::sync::Arc;

    #[test]
    fn every_themed_icon_rasterizes_to_visible_pixels() {
        for icon in IconName::ALL {
            let themed = Icon::themed(icon);
            let raster = themed.raster_at(32, 32).expect("the themed SVG rasterizes");
            assert_eq!((raster.width(), raster.height()), (32, 32));
            assert!(raster.has_visible_pixels(), "{} drew nothing", icon.name());
        }
    }

    #[test]
    fn the_cache_hits_the_same_key_and_misses_a_new_one() {
        let icon = Icon::themed(IconName::Check);
        let first = icon.raster_at(24, 24).expect("rasterizes");
        let second = icon.raster_at(24, 24).expect("rasterizes");
        assert!(
            Arc::ptr_eq(&first, &second),
            "the same key reuses the raster"
        );
        let stats = icon.cache_stats();
        assert_eq!(stats.hits, 1);
        assert_eq!(stats.misses, 1);
        assert_eq!(stats.entries, 1);
        let _ = icon.raster_at(16, 16).expect("a new box rasterizes");
        assert_eq!(icon.cache_stats().misses, 2);
    }

    #[test]
    fn the_cache_is_bounded_and_evicts_the_least_recent() {
        let icon = Icon::themed(IconName::Close).cache_capacity(2);
        let _ = icon.raster_at(8, 8).expect("rasterizes");
        let _ = icon.raster_at(9, 9).expect("rasterizes");
        let _ = icon.raster_at(8, 8).expect("a hit refreshes 8x8");
        let _ = icon.raster_at(10, 10).expect("evicts 9x9, not 8x8");
        assert_eq!(icon.cache_stats().entries, 2);
        let _ = icon.raster_at(8, 8).expect("still cached");
        assert_eq!(icon.cache_stats().hits, 2);
    }

    #[test]
    fn an_invalid_svg_is_a_named_refusal() {
        let icon = Icon::svg("Broken", "this is not an SVG");
        let error = icon.raster_at(16, 16).expect_err("refuses");
        assert!(matches!(error, IconError::Svg(_)), "got {error:?}");
    }

    #[test]
    fn an_empty_box_and_an_oversized_one_are_named_refusals() {
        let icon = Icon::themed(IconName::Search);
        assert!(matches!(icon.raster_at(0, 16), Err(IconError::EmptySize)));
        assert!(matches!(
            icon.raster_at(MAX_ICON_DIMENSION + 1, 16),
            Err(IconError::TooLarge { .. })
        ));
    }

    #[test]
    fn a_sourceless_icon_refuses_honestly() {
        let icon = Icon::new("Nothing");
        assert!(matches!(icon.raster_at(16, 16), Err(IconError::NoSource)));
    }

    #[test]
    fn png_and_jpeg_decode_to_premultiplied_rasters() {
        // A 2x2 opaque red PNG and a 2x2 opaque blue JPEG, built by the
        // adopted cores themselves (the encoder side of the same crates).
        let rgba = image::RgbaImage::from_raw(
            2,
            2,
            vec![
                255, 0, 0, 255, 255, 0, 0, 255, 255, 0, 0, 255, 255, 0, 0, 255,
            ],
        )
        .expect("2x2 buffer");
        let mut png = Vec::new();
        image::DynamicImage::ImageRgba8(rgba.clone())
            .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
            .expect("encodes");
        let raster = Icon::raster("PNG", png).raster_at(2, 2).expect("decodes");
        assert_eq!((raster.width(), raster.height()), (2, 2));
        assert!(raster.has_visible_pixels());

        let mut jpeg = Vec::new();
        image::DynamicImage::ImageRgba8(rgba)
            .write_to(
                &mut std::io::Cursor::new(&mut jpeg),
                image::ImageFormat::Jpeg,
            )
            .expect("encodes");
        let raster = Icon::raster("JPEG", jpeg).raster_at(2, 2).expect("decodes");
        assert_eq!((raster.width(), raster.height()), (2, 2));
        assert!(raster.has_visible_pixels());
    }

    #[test]
    fn the_cache_constructor_clamps_and_counts() {
        let mut cache = IconCache::new(0);
        assert_eq!(cache.capacity(), 1);
        assert!(cache.is_empty());
        let raster: Arc<Raster> = cache
            .rasterize(&IconSource::svg_str(IconName::Check.source()), 8, 8, None)
            .expect("rasterizes");
        assert!(!cache.is_empty());
        assert_eq!(cache.len(), 1);
        assert_eq!(cache.stats().misses, 1);
        let again = cache
            .rasterize(&IconSource::svg_str(IconName::Check.source()), 8, 8, None)
            .expect("hits");
        assert!(Arc::ptr_eq(&raster, &again));
        assert_eq!(cache.stats().hits, 1);
        cache.clear();
        assert!(cache.is_empty());
        assert_eq!(cache.stats().hits, 1, "clearing keeps the history");
    }

    #[test]
    fn the_icon_is_the_named_picture_word() {
        let icon = Icon::themed(IconName::Search);
        assert_eq!(icon.role(), Role::Image);
        assert_eq!(icon.label().resolve(), "Search");
        assert!(icon.role().requires_name());
        assert!(!icon.focusable());
    }
}
