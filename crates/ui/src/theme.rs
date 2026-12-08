//! Themes: named colours, text styles and widget styles per state, from a JSON file with a schema, with a
//! high-contrast section and the engine's default theme (Clarifications, default theme metrics).

mod file;

use crate::env::{Contrast, TextScale};
use file::{Section, ThemeFile};
use game::text::FontId;
use game::{Atlas, Rgba};
use std::fmt;

const DEFAULT_JSON: &str = include_str!("theme/default.json");

/// A theme file that failed to parse or validate. Displays as `<file>:<line>:<column>: <pointer>: <message>`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ThemeError {
    pub file: String,
    /// A JSON pointer to the value at fault, empty for the whole file.
    pub pointer: String,
    pub line: Option<u32>,
    pub column: Option<u32>,
    pub message: String,
}

impl fmt::Display for ThemeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let (line, column) = (self.line.unwrap_or(0), self.column.unwrap_or(0));
        let (file, pointer, message) = (&self.file, &self.pointer, &self.message);
        write!(f, "{file}:{line}:{column}: {pointer}: {message}")
    }
}

impl std::error::Error for ThemeError {}

/// A validated theme: the normal section and the high-contrast section laid over it.
#[derive(Clone, Debug)]
pub struct Theme {
    sections: [Section; 2],
    atlas: Option<&'static Atlas>,
}

impl Default for Theme {
    fn default() -> Theme {
        Theme::from_json("default.json", DEFAULT_JSON, None).expect("the default theme is valid")
    }
}

impl Theme {
    /// Parses and validates a theme file named `file` (for messages). Sprite names resolve in `atlas` when given.
    pub fn from_json(
        file: &str,
        json: &str,
        atlas: Option<&'static Atlas>,
    ) -> Result<Theme, ThemeError> {
        let parsed: ThemeFile = serde_json::from_str(json).map_err(|e| ThemeError {
            file: file.to_string(),
            pointer: String::new(),
            line: u32::try_from(e.line()).ok().filter(|&l| l > 0),
            column: u32::try_from(e.column()).ok().filter(|&c| c > 0),
            message: e.to_string(),
        })?;
        let normal = parsed.section();
        let high = parsed
            .high_contrast
            .as_ref()
            .map_or_else(|| normal.clone(), |h| normal.under(h));
        let theme = Theme {
            sections: [normal, high],
            atlas,
        };
        theme.validate(file, json)?;
        Ok(theme)
    }

    /// The theme file's JSON schema.
    pub fn schema() -> schemars::Schema {
        schemars::schema_for!(ThemeFile)
    }

    fn section(&self, contrast: Contrast) -> &Section {
        &self.sections[usize::from(contrast == Contrast::High)]
    }

    /// The colour called `name`, or a literal `#rrggbb` or `#rrggbbaa`.
    pub fn color(&self, name: &str, contrast: Contrast) -> Option<Rgba> {
        match name.strip_prefix('#') {
            Some(hex) => parse_hex(hex),
            None => parse_hex(self.section(contrast).colors.get(name)?.strip_prefix('#')?),
        }
    }

    /// The focus ring's colour.
    pub fn focus_color(&self, contrast: Contrast) -> Rgba {
        let name = self.section(contrast).focus.as_deref().unwrap_or("focus");
        self.color(name, contrast)
            .unwrap_or(Rgba::new(255, 255, 0, 255))
    }

    /// The text style a widget uses: its class when the class names a text style, else `body`.
    pub fn text_style<'a>(&self, class: Option<&'a str>) -> &'a str {
        match class {
            Some(c) if self.sections[0].text.contains_key(c) => c,
            _ => "body",
        }
    }

    /// The size `style` asks for at `scale`: its size at 100% (`body`'s for an unknown style) times the
    /// scale, rounded down.
    pub fn scaled_px(&self, style: &str, scale: TextScale) -> u16 {
        let text = &self.sections[0].text;
        let px = text.get(style).or_else(|| text.get("body")).copied();
        let px = u32::from(px.unwrap_or(24)) * scale.percent() / 100;
        u16::try_from(px).unwrap_or(u16::MAX)
    }

    /// The packed size drawn for `style` at `scale` (Fixed rule 13): the largest packed size at or below
    /// [`Theme::scaled_px`], else the smallest packed size.
    pub fn text_px(&self, style: &str, scale: TextScale) -> u16 {
        packed_px(self.scaled_px(style, scale))
    }

    pub fn atlas(&self) -> Option<&'static Atlas> {
        self.atlas
    }

    fn validate(&self, file: &str, _json: &str) -> Result<(), ThemeError> {
        let fail = |pointer: String, message: String| ThemeError {
            file: file.to_string(),
            pointer,
            line: None,
            column: None,
            message,
        };
        for (i, section) in self.sections.iter().enumerate() {
            let base = if i == 0 { "" } else { "/high_contrast" };
            for (name, value) in &section.colors {
                if value.strip_prefix('#').and_then(parse_hex).is_none() {
                    let msg = format!("{value:?} is not a colour: write #rrggbb or #rrggbbaa");
                    return Err(fail(format!("{base}/colors/{name}"), msg));
                }
            }
        }
        Ok(())
    }
}

/// The largest size the default font is packed at that is at most `px`, else its smallest.
pub fn packed_px(px: u16) -> u16 {
    let sizes: Vec<u16> = FontId::DEFAULT.font().sizes().collect();
    let below = sizes.iter().copied().filter(|&s| s <= px).max();
    below.unwrap_or_else(|| sizes.iter().copied().min().unwrap_or(px))
}

fn parse_hex(hex: &str) -> Option<Rgba> {
    if !(hex.len() == 6 || hex.len() == 8) || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let byte = |i: usize| u8::from_str_radix(&hex[i..i + 2], 16).ok();
    let a = if hex.len() == 8 { byte(6)? } else { 255 };
    Some(Rgba::new(byte(0)?, byte(2)?, byte(4)?, a))
}
