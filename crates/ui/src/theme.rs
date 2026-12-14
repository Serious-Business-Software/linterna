//! Themes: named colours, text styles and widget styles per state, from a JSON file with a schema, with a
//! high-contrast section and the engine's default theme (Clarifications, default theme metrics).

mod check;
mod file;
mod locate;
mod watch;

pub use check::{EDGE_RATIO, TEXT_RATIO, luminance, ratio};
pub use watch::ThemeWatch;

use crate::UiCue;
use crate::env::{Contrast, TextScale};
use file::{Section, StyleFile, ThemeFile};
use game::text::FontId;
use game::widget::Role;
use game::{Atlas, Rgba};
use std::collections::BTreeMap;
use std::fmt;

const DEFAULT_JSON: &str = include_str!("theme/default.json");

/// The thickness of every scroll bar in virtual pixels (Clarifications, default theme metrics). A scroll area
/// whose content overflows reserves this much of its content box, across its axis, for the bar.
pub const SCROLL_BAR: i32 = 6;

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

/// The state a widget is drawn in, which picks the style.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum WidgetState {
    Normal,
    Hovered,
    Focused,
    Pressed,
    Disabled,
    Selected,
    Checked,
}

impl WidgetState {
    pub const ALL: [WidgetState; 7] = [
        WidgetState::Normal,
        WidgetState::Hovered,
        WidgetState::Focused,
        WidgetState::Pressed,
        WidgetState::Disabled,
        WidgetState::Selected,
        WidgetState::Checked,
    ];
}

/// One widget's resolved look in one state and contrast.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Style {
    pub fill: Option<Rgba>,
    pub sprite: Option<String>,
    pub border: Option<Rgba>,
    pub border_width: u16,
    pub text: Rgba,
    /// Top, right, bottom, left.
    pub padding: [u16; 4],
}

/// A validated theme: the normal section and the high-contrast section laid over it.
#[derive(Clone, Debug)]
pub struct Theme {
    sections: [Section; 2],
    atlas: Option<&'static Atlas>,
    cues: BTreeMap<String, String>,
    font: FontId,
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
        let parsed: ThemeFile = serde_json::from_str(json).map_err(|e| {
            let (line, column) = (u32::try_from(e.line()).ok(), u32::try_from(e.column()).ok());
            let (line, column) = (line.filter(|&l| l > 0), column.filter(|&c| c > 0));
            let pointer = match (e.classify(), line, column) {
                (serde_json::error::Category::Data, Some(l), Some(c)) => {
                    locate::pointer_at(json, l, c)
                }
                _ => String::new(),
            };
            let message = e.to_string();
            let file = file.to_string();
            ThemeError {
                file,
                pointer,
                line,
                column,
                message,
            }
        })?;
        let normal = parsed.section();
        let high = parsed
            .high_contrast
            .as_ref()
            .map_or_else(|| normal.clone(), |h| normal.under(h));
        let theme = Theme {
            sections: [normal, high],
            atlas,
            cues: parsed.cues.clone(),
            font: FontId::DEFAULT,
        };
        check::validate(&theme, &parsed, file, json)?;
        Ok(theme)
    }

    /// [`Theme::from_json`], or at startup the default theme and the error when the file is invalid.
    pub fn load(
        file: &str,
        json: &str,
        atlas: Option<&'static Atlas>,
    ) -> (Theme, Option<ThemeError>) {
        match Theme::from_json(file, json, atlas) {
            Ok(theme) => (theme, None),
            Err(e) => (Theme::default(), Some(e)),
        }
    }

    /// This theme drawing its text with `font`, a font and its fallbacks: every label, field, tab and rich text
    /// span measures, wraps and draws with the first font in the chain that has each character. Text sizes snap to
    /// the sizes the chain's first font is packed at.
    pub fn with_font(mut self, font: FontId) -> Theme {
        self.font = font;
        self
    }

    /// The font chain UI text draws with: [`FontId::DEFAULT`] unless [`Theme::with_font`] chose another.
    pub fn font(&self) -> FontId {
        self.font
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

    /// The sound the theme's cue table names for `cue`, if any (Fixed rule 20).
    pub fn cue_sound(&self, cue: UiCue) -> Option<&str> {
        self.cues.get(cue.name()).map(String::as_str)
    }

    /// The focus ring's colour.
    pub fn focus_color(&self, contrast: Contrast) -> Rgba {
        let name = self.section(contrast).focus.as_deref().unwrap_or("focus");
        self.color(name, contrast)
            .unwrap_or(Rgba::new(255, 255, 0, 255))
    }

    /// The style for `key` (a role name such as `button`, or `tooltip`) with an optional class: the role's
    /// style, then the class's (`.class`), then both (`role.class`), each for `normal` and then for `state`.
    pub fn style_for(
        &self,
        key: &str,
        class: Option<&str>,
        state: WidgetState,
        contrast: Contrast,
    ) -> Style {
        let section = self.section(contrast);
        let keys = [
            Some(key.to_string()),
            class.map(|c| format!(".{c}")),
            class.map(|c| format!("{key}.{c}")),
        ];
        let sets: Vec<_> = keys
            .iter()
            .flatten()
            .filter_map(|k| section.styles.get(k))
            .collect();
        let mut merged = StyleFile::default();
        for i in [0, state as usize] {
            for set in &sets {
                if let Some(s) = set.state(i) {
                    merged = merged.under(s);
                }
            }
        }
        let color = |n: &Option<String>| n.as_deref().and_then(|n| self.color(n, contrast));
        Style {
            fill: color(&merged.fill),
            sprite: merged.sprite,
            border: color(&merged.border),
            border_width: merged.border_width.unwrap_or(0),
            text: color(&merged.text)
                .or_else(|| self.color("text", contrast))
                .unwrap_or(Rgba::new(255, 255, 255, 255)),
            padding: merged.padding.unwrap_or([0; 4]),
        }
    }

    pub fn style(&self, role: Role, class: Option<&str>, state: WidgetState, c: Contrast) -> Style {
        self.style_for(role.name(), class, state, c)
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

    /// The packed size drawn for `style` at `scale` (Fixed rule 13): the largest size the theme's first font is
    /// packed at at or below [`Theme::scaled_px`], else its smallest packed size.
    pub fn text_px(&self, style: &str, scale: TextScale) -> u16 {
        packed_in(self.font, self.scaled_px(style, scale))
    }

    pub fn atlas(&self) -> Option<&'static Atlas> {
        self.atlas
    }
}

/// The largest size the default font is packed at that is at most `px`, else its smallest.
pub fn packed_px(px: u16) -> u16 {
    packed_in(FontId::DEFAULT, px)
}

/// The largest size the first font of `font` is packed at that is at most `px`, else its smallest.
pub(crate) fn packed_in(font: FontId, px: u16) -> u16 {
    let sizes: Vec<u16> = font.font().sizes().collect();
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
