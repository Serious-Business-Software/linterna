//! Text: the metrics of a packed font (made by `cargo xtask fonts`), all in fixed point or whole pixels, so game
//! logic and `state` can measure and lay out text deterministically. The atlas pixels are the renderer's concern.

use fixed::Fx;
use std::sync::OnceLock;

mod layout;
pub use layout::{Align, Line, PlacedGlyph, TextLayout, layout, measure};

/// The engine's default font (Atkinson Hyperlegible, SIL OFL 1.1) at 12, 16, 20, 24, 32, 40, 48 and 64 px: the
/// metrics table.
pub const DEFAULT_FONT_JSON: &str = include_str!("../fonts/default.json");
/// The default font's glyph atlas: an 8-bit grayscale PNG of coverage.
pub const DEFAULT_FONT_ATLAS: &[u8] = include_bytes!("../fonts/default.png");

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
        self.glyphs.binary_search_by_key(&ch, |g| g.ch).is_ok()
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
}

/// The engine's default font, parsed from [`DEFAULT_FONT_JSON`].
pub fn default_font() -> Font {
    Font::from_json(DEFAULT_FONT_JSON).expect("the committed default font metrics parse")
}

/// A packed font as embedded in a program: its metrics table and its coverage atlas PNG, parsed once on first use.
pub struct FontAsset {
    pub json: &'static str,
    pub atlas: &'static [u8],
    parsed: OnceLock<Font>,
}

impl FontAsset {
    pub const fn new(json: &'static str, atlas: &'static [u8]) -> FontAsset {
        FontAsset {
            json,
            atlas,
            parsed: OnceLock::new(),
        }
    }
}

/// The engine's default font.
pub static DEFAULT_FONT: FontAsset = FontAsset::new(DEFAULT_FONT_JSON, DEFAULT_FONT_ATLAS);

/// A font a text item draws with. Two ids are equal when they name the same asset.
#[derive(Clone, Copy)]
pub struct FontId(&'static FontAsset);

impl FontId {
    pub const DEFAULT: FontId = FontId(&DEFAULT_FONT);

    pub const fn new(asset: &'static FontAsset) -> FontId {
        FontId(asset)
    }

    pub fn asset(self) -> &'static FontAsset {
        self.0
    }

    /// The parsed font. Panics if the asset's metrics do not parse, which the packer and its tests rule out.
    pub fn font(self) -> &'static Font {
        let asset = self.0;
        asset
            .parsed
            .get_or_init(|| Font::from_json(asset.json).expect("packed font metrics parse"))
    }

    /// The size `[width, height]`, in pixels, of `text` drawn at `px` without wrapping: its widest line and its lines
    /// times the line height, as a text item lays it out (an outline effect draws past it by its width). `None` when
    /// the font was not packed at that size.
    pub fn measure(self, px: u16, text: &str) -> Option<[Fx; 2]> {
        let laid = self.layout(px, text, None, Align::Left)?;
        Some([laid.width, laid.height])
    }

    /// [`layout`] at `px`, or `None` when the font was not packed at that size.
    pub fn layout(
        self,
        px: u16,
        text: &str,
        max_width: Option<Fx>,
        align: Align,
    ) -> Option<TextLayout> {
        Some(layout(self.font().size(px)?, text, max_width, align))
    }
}

impl PartialEq for FontId {
    fn eq(&self, other: &FontId) -> bool {
        std::ptr::eq(self.0, other.0)
    }
}

impl Eq for FontId {}

impl std::fmt::Debug for FontId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "FontId({:?})", self.font().name)
    }
}
