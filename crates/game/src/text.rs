//! Text: the metrics of a packed font (made by `cargo xtask fonts`), all in fixed point or whole pixels, so game
//! logic and `state` can measure and lay out text deterministically. The atlas pixels are the renderer's concern.
//!
//! Text names a [`FontId`], which is a chain of fonts: a first font and up to seven fallbacks. Each character is
//! drawn, measured and wrapped with the first font in the chain that has a glyph for it; line metrics always come
//! from the first font. There is no system font lookup: the chain holds only fonts the game embeds, the engine's
//! [`DEFAULT_FONT`] included when the game lists it.

use crate::prelude::*;
use content::once::Once;
use fixed::Fx;

mod layout;
pub use layout::{Align, LayoutRoom, Line, PlacedGlyph, TextLayout, layout, layout_into, measure};

/// The engine's default font (Atkinson Hyperlegible, SIL OFL 1.1) at 12, 16, 20, 24, 32, 40, 48 and 64 px: the
/// metrics table.
///
/// A build with `--cfg linterna_no_default_font` leaves the table and both atlases empty, because every text item
/// names this font and so links 280 KB of it. It is for hosts that draw text with a font of their own. Measuring text
/// with the default font panics in such a build (a game that does so cannot be translated for a Game Boy anyway, as it
/// reads the table with floats).
#[cfg(not(linterna_no_default_font))]
pub const DEFAULT_FONT_JSON: &str = include_str!("../fonts/default.json");
/// The default font's glyph atlas: an 8-bit grayscale PNG of coverage.
#[cfg(not(linterna_no_default_font))]
pub const DEFAULT_FONT_ATLAS: &[u8] = include_bytes!("../fonts/default.png");
/// The same atlas as ink or no ink, which a one-bit renderer draws from without unpacking anything: rows from the top, a
/// bit a pixel, set from half its coverage up, the leftmost in the top bit of a byte, each row padded to 32 pixels.
#[cfg(not(linterna_no_default_font))]
pub const DEFAULT_FONT_BITS: &[u8] = include_bytes!("../fonts/default.bits");

#[cfg(linterna_no_default_font)]
pub const DEFAULT_FONT_JSON: &str = "";
#[cfg(linterna_no_default_font)]
pub const DEFAULT_FONT_ATLAS: &[u8] = &[];
#[cfg(linterna_no_default_font)]
pub const DEFAULT_FONT_BITS: &[u8] = &[];

/// One glyph at one size. `left` and `top` place the bitmap's top-left corner relative to the pen on the baseline
/// (`top` counts up from the baseline); `atlas` is that corner in the atlas. A glyph with no pixels (a space) has
/// zero `width` and `height`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Glyph {
    pub ch: char,
    pub advance: Fx,
    pub left: i32,
    pub top: i32,
    pub width: u32,
    pub height: u32,
    pub atlas: [u32; 2],
}

/// A font at one pixel size: line metrics (`descent` is negative, below the baseline) and the glyphs, with a
/// replacement glyph standing in for every character the size does not have.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FontSize {
    pub px: u16,
    pub ascent: Fx,
    pub descent: Fx,
    pub line_height: Fx,
    glyphs: Vec<Glyph>,
    replacement: usize,
}

/// Why packed font metrics could not be used.
#[derive(thiserror::Error, Debug)]
pub enum FontError {
    #[error("font metrics are not valid: {0}")]
    Json(String),
    #[error("replacement {0:?} has no glyph at {1} px")]
    NoReplacement(char, u16),
    #[error("{0:#x} is not a character")]
    BadChar(u32),
}

impl FontSize {
    /// Sorts `glyphs` by character (the first of any duplicates wins). Fails if `replacement` is not among them.
    pub fn new(
        px: u16,
        ascent: Fx,
        descent: Fx,
        line_height: Fx,
        replacement: char,
        mut glyphs: Vec<Glyph>,
    ) -> Result<FontSize, FontError> {
        glyphs.sort_by_key(|g| g.ch);
        glyphs.dedup_by_key(|g| g.ch);
        let replacement = glyphs
            .binary_search_by_key(&replacement, |g| g.ch)
            .map_err(|_| FontError::NoReplacement(replacement, px))?;
        Ok(FontSize {
            px,
            ascent,
            descent,
            line_height,
            glyphs,
            replacement,
        })
    }

    /// True when `ch` has its own glyph at this size.
    pub fn has(&self, ch: char) -> bool {
        self.find(ch).is_some()
    }

    fn find(&self, ch: char) -> Option<&Glyph> {
        let i = self.glyphs.binary_search_by_key(&ch, |g| g.ch).ok()?;
        Some(&self.glyphs[i])
    }

    /// The glyph for `ch`, or the replacement glyph when this size has none. Never panics.
    pub fn glyph(&self, ch: char) -> &Glyph {
        match self.glyphs.binary_search_by_key(&ch, |g| g.ch) {
            Ok(i) => &self.glyphs[i],
            Err(_) => &self.glyphs[self.replacement],
        }
    }

    /// The character whose glyph stands in for missing ones.
    pub fn replacement(&self) -> char {
        self.glyphs[self.replacement].ch
    }

    /// Every glyph, sorted by character.
    pub fn glyphs(&self) -> &[Glyph] {
        &self.glyphs
    }
}

/// The most fonts a chain holds, its first font included.
pub const MAX_CHAIN: usize = 8;

/// A chain of fonts at one pixel size: the first font gives the line metrics (copied into the public fields), and
/// each character uses the first font in the chain with a glyph for it. A fallback slot is `None` when that font
/// was not packed at this size; it keeps its slot, so a glyph's [`PlacedGlyph::font`] always names its position in
/// the chain (0 is the first font).
#[derive(Clone, Copy)]
pub struct FontChain<'a> {
    pub px: u16,
    pub ascent: Fx,
    pub descent: Fx,
    pub line_height: Fx,
    first: &'a FontSize,
    fallbacks: [Option<&'a FontSize>; MAX_CHAIN - 1],
}

impl<'a> FontChain<'a> {
    /// `first`, then `fallbacks` in order. Fallbacks past the seventh are ignored.
    pub fn new(first: &'a FontSize, fallbacks: &[Option<&'a FontSize>]) -> FontChain<'a> {
        let mut slots = [None; MAX_CHAIN - 1];
        for (slot, font) in slots.iter_mut().zip(fallbacks) {
            *slot = *font;
        }
        FontChain {
            px: first.px,
            ascent: first.ascent,
            descent: first.descent,
            line_height: first.line_height,
            first,
            fallbacks: slots,
        }
    }

    /// The font in `slot` (0 is the first font), or `None` past the chain or where the font lacks this size.
    pub fn font(&self, slot: usize) -> Option<&'a FontSize> {
        match slot {
            0 => Some(self.first),
            _ => self.fallbacks.get(slot - 1).copied().flatten(),
        }
    }

    /// The slot and glyph that draw `ch`: the first font with a glyph for it, else the first font's replacement.
    pub fn pick(&self, ch: char) -> (u8, &'a Glyph) {
        if let Some(g) = self.first.find(ch) {
            return (0, g);
        }
        for (i, font) in self.fallbacks.iter().enumerate() {
            if let Some(g) = font.and_then(|f| f.find(ch)) {
                return (i as u8 + 1, g);
            }
        }
        (0, self.first.glyph(ch))
    }

    /// The glyph that draws `ch` (see [`FontChain::pick`]).
    pub fn glyph(&self, ch: char) -> &'a Glyph {
        self.pick(ch).1
    }

    /// True when some font in the chain has its own glyph for `ch`.
    pub fn has(&self, ch: char) -> bool {
        self.first.has(ch) || self.fallbacks.iter().flatten().any(|f| f.has(ch))
    }
}

impl<'a> From<&'a FontSize> for FontChain<'a> {
    fn from(font: &'a FontSize) -> FontChain<'a> {
        FontChain::new(font, &[])
    }
}

impl core::fmt::Debug for FontChain<'_> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        let fallbacks: Vec<bool> = self.fallbacks.iter().map(Option::is_some).collect();
        write!(
            f,
            "FontChain({} px, fallbacks present {fallbacks:?})",
            self.px
        )
    }
}

/// A packed font: its name, the atlas size in pixels and each declared pixel size.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Font {
    pub name: String,
    pub atlas_size: [u32; 2],
    sizes: Vec<FontSize>,
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct FontJson {
    name: String,
    replacement: char,
    atlas: [u32; 2],
    sizes: Vec<SizeJson>,
}

/// A glyph row: `[codepoint, advance_q16, left, top, width, height, atlas_x, atlas_y]`.
type GlyphRow = (u32, i32, i32, i32, u32, u32, u32, u32);

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct SizeJson {
    px: u16,
    ascent_q16: i32,
    descent_q16: i32,
    line_height_q16: i32,
    glyphs: Vec<GlyphRow>,
}

impl Font {
    /// Reads a metrics table written by `cargo xtask fonts`.
    pub fn from_json(json: &str) -> Result<Font, FontError> {
        let raw: FontJson =
            serde_json::from_str(json).map_err(|e| FontError::Json(e.to_string()))?;
        let mut sizes = Vec::new();
        for s in raw.sizes {
            let mut glyphs = Vec::new();
            for (code, advance, left, top, width, height, x, y) in s.glyphs {
                glyphs.push(Glyph {
                    ch: char::from_u32(code).ok_or(FontError::BadChar(code))?,
                    advance: Fx(advance),
                    left,
                    top,
                    width,
                    height,
                    atlas: [x, y],
                });
            }
            sizes.push(FontSize::new(
                s.px,
                Fx(s.ascent_q16),
                Fx(s.descent_q16),
                Fx(s.line_height_q16),
                raw.replacement,
                glyphs,
            )?);
        }
        Ok(Font {
            name: raw.name,
            atlas_size: raw.atlas,
            sizes,
        })
    }

    /// The font at exactly `px` pixels, if it was packed at that size.
    pub fn size(&self, px: u16) -> Option<&FontSize> {
        self.sizes.iter().find(|s| s.px == px)
    }

    /// The packed pixel sizes, in declared order.
    pub fn sizes(&self) -> impl Iterator<Item = u16> + '_ {
        self.sizes.iter().map(|s| s.px)
    }

    /// The packed size text at `px` draws from: `px` itself when the font was packed at it, else the nearest
    /// packed size (the larger on a tie), which the renderer scales to `px`. `None` for 0 px or a font packed at
    /// no size, the only text that cannot draw.
    pub fn nearest_size(&self, px: u16) -> Option<u16> {
        if px == 0 {
            return None;
        }
        self.sizes()
            .min_by_key(|&s| (s.abs_diff(px), core::cmp::Reverse(s)))
    }
}

/// The engine's default font, parsed from [`DEFAULT_FONT_JSON`].
pub fn default_font() -> Font {
    Font::from_json(DEFAULT_FONT_JSON).expect("the committed default font metrics parse")
}

/// A packed font as embedded in a program: its metrics table and its coverage atlas PNG, parsed once on first use.
pub struct FontAsset {
    pub json: &'static str,
    pub atlas: &'static [u8],
    parsed: Once<Font>,
}

impl FontAsset {
    pub const fn new(json: &'static str, atlas: &'static [u8]) -> FontAsset {
        FontAsset {
            json,
            atlas,
            parsed: Once::new(),
        }
    }

    /// The parsed font. Panics if the metrics do not parse, which the packer and its tests rule out.
    pub fn font(&'static self) -> &'static Font {
        self.parsed
            .get_or_init(|| Font::from_json(self.json).expect("packed font metrics parse"))
    }
}

/// The engine's default font.
pub static DEFAULT_FONT: FontAsset = FontAsset::new(DEFAULT_FONT_JSON, DEFAULT_FONT_ATLAS);

/// The fonts a text item draws with: a first font and its fallbacks, in order (see [`FontChain`]). Two ids are
/// equal when they name the same assets in the same order.
#[derive(Clone, Copy)]
pub struct FontId {
    first: &'static FontAsset,
    fallbacks: &'static [&'static FontAsset],
}

impl FontId {
    pub const DEFAULT: FontId = FontId::new(&DEFAULT_FONT);

    /// `asset` with no fallbacks.
    pub const fn new(asset: &'static FontAsset) -> FontId {
        FontId {
            first: asset,
            fallbacks: &[],
        }
    }

    /// This id's first font with `fallbacks` after it, replacing any it had: for example
    /// `FontId::new(&TITLE).with_fallbacks(&[&CJK, &DEFAULT_FONT])`. Panics (at compile time in a `const`) with
    /// more than seven fallbacks.
    pub const fn with_fallbacks(self, fallbacks: &'static [&'static FontAsset]) -> FontId {
        assert!(
            fallbacks.len() < MAX_CHAIN,
            "a font chain holds at most seven fallbacks"
        );
        FontId {
            first: self.first,
            fallbacks,
        }
    }

    /// The first font's asset.
    pub fn asset(self) -> &'static FontAsset {
        self.first
    }

    pub fn fallbacks(self) -> &'static [&'static FontAsset] {
        self.fallbacks
    }

    /// Every asset in the chain, the first font first.
    pub fn assets(self) -> impl Iterator<Item = &'static FontAsset> {
        core::iter::once(self.first).chain(self.fallbacks.iter().copied())
    }

    /// The first font, parsed. Panics if the asset's metrics do not parse, which the packer and its tests rule out.
    pub fn font(self) -> &'static Font {
        self.first.font()
    }

    /// The chain at `px`, or `None` when the first font was not packed at that size. Fallbacks not packed at `px`
    /// are skipped.
    pub fn chain(self, px: u16) -> Option<FontChain<'static>> {
        let mut fallbacks = [None; MAX_CHAIN - 1];
        for (slot, asset) in fallbacks.iter_mut().zip(self.fallbacks) {
            *slot = asset.font().size(px);
        }
        Some(FontChain::new(self.font().size(px)?, &fallbacks))
    }

    /// The size `[width, height]`, in pixels, of `text` drawn at `px` without wrapping: its widest line and its lines
    /// times the line height, as a text item lays it out (an outline effect draws past it by its width). `None` when
    /// the first font was not packed at that size.
    pub fn measure(self, px: u16, text: &str) -> Option<[Fx; 2]> {
        let laid = self.layout(px, text, None, Align::Left)?;
        Some([laid.width, laid.height])
    }

    /// Text at any size as the renderer draws it: laid out at [`Font::nearest_size`] of the first font (with
    /// `max_width` converted to that size), and that size. Every length in the layout is in pixels of that size;
    /// multiply by `px / size` for pixels at `px`. Exactly [`FontId::layout`] when the font was packed at `px`.
    /// `None` only for text that cannot draw (0 px, or a first font packed at no size).
    pub fn scaled_layout(
        self,
        px: u16,
        text: &str,
        max_width: Option<Fx>,
        align: Align,
    ) -> Option<(TextLayout, u16)> {
        let mut room = LayoutRoom::default();
        let size = self.scaled_layout_into(px, text, max_width, align, &mut room)?;
        Some((room.laid, size))
    }

    /// [`FontId::scaled_layout`] into `room`, for a renderer that lays out text every frame: the size it was laid out
    /// at. When it is `None`, `room` still holds the text before.
    pub fn scaled_layout_into(
        self,
        px: u16,
        text: &str,
        max_width: Option<Fx>,
        align: Align,
        room: &mut LayoutRoom,
    ) -> Option<u16> {
        let size = self.font().nearest_size(px)?;
        let max_width = max_width.map(|w| scale(w, size, px));
        layout_into(self.chain(size)?, text, max_width, align, room);
        Some(size)
    }

    /// [`FontId::measure`] for text at any size, as the renderer draws it (see [`FontId::scaled_layout`]): the size
    /// `[width, height]` in pixels at `px`. `None` only for text that cannot draw.
    pub fn measure_scaled(self, px: u16, text: &str) -> Option<[Fx; 2]> {
        let (laid, size) = self.scaled_layout(px, text, None, Align::Left)?;
        Some([scale(laid.width, px, size), scale(laid.height, px, size)])
    }

    /// [`layout`] with the chain at `px`, or `None` when the first font was not packed at that size.
    pub fn layout(
        self,
        px: u16,
        text: &str,
        max_width: Option<Fx>,
        align: Align,
    ) -> Option<TextLayout> {
        Some(layout(self.chain(px)?, text, max_width, align))
    }
}

/// `value * to / from`, rounded toward zero, in whole fixed-point steps (`from` is never 0).
fn scale(value: Fx, to: u16, from: u16) -> Fx {
    let scaled = i64::from(value.0) * i64::from(to) / i64::from(from.max(1));
    Fx(scaled.clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32)
}

impl Default for FontId {
    fn default() -> FontId {
        FontId::DEFAULT
    }
}

impl PartialEq for FontId {
    fn eq(&self, other: &FontId) -> bool {
        let same = |a: &FontAsset, b: &FontAsset| core::ptr::eq(a, b);
        same(self.first, other.first)
            && self.fallbacks.len() == other.fallbacks.len()
            && self
                .fallbacks
                .iter()
                .zip(other.fallbacks)
                .all(|(a, b)| same(a, b))
    }
}

impl Eq for FontId {}

impl core::fmt::Debug for FontId {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        let names: Vec<String> = self
            .assets()
            .map(|a| format!("{:?}", a.font().name))
            .collect();
        write!(f, "FontId({})", names.join(", "))
    }
}
