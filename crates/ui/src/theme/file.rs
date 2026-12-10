//! The theme file's shape: what `Theme::from_json` reads and `Theme::schema` describes.

use schemars::JsonSchema;
use serde::Deserialize;
use std::collections::BTreeMap;

/// A theme file: named colours, text styles, the focus ring colour and widget styles, with an optional
/// high-contrast section whose values override them.
#[derive(Clone, Debug, Default, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct ThemeFile {
    #[serde(default)]
    pub colors: BTreeMap<String, String>,
    #[serde(default)]
    pub text: BTreeMap<String, u16>,
    #[serde(default)]
    pub focus: Option<String>,
    #[serde(default)]
    pub styles: BTreeMap<String, StyleSet>,
    #[serde(default)]
    pub high_contrast: Option<Section>,
    /// A presentation cue (`hover`, `drag_start`, `drop_rejected`, `scroll`) to the sound the host plays for it.
    #[serde(default)]
    pub cues: BTreeMap<String, String>,
}

impl ThemeFile {
    pub fn section(&self) -> Section {
        Section {
            colors: self.colors.clone(),
            text: self.text.clone(),
            focus: self.focus.clone(),
            styles: self.styles.clone(),
        }
    }
}

/// The high-contrast section: the same values as the top level, each overriding it.
#[derive(Clone, Debug, Default, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct Section {
    /// Colour name to `#rrggbb` or `#rrggbbaa`.
    #[serde(default)]
    pub colors: BTreeMap<String, String>,
    /// Text style name to its size in pixels at 100%.
    #[serde(default)]
    pub text: BTreeMap<String, u16>,
    /// The focus ring's colour: a colour name or `#rrggbb`.
    #[serde(default)]
    pub focus: Option<String>,
    /// `role`, `.class` or `role.class` to its styles by state.
    #[serde(default)]
    pub styles: BTreeMap<String, StyleSet>,
}

/// A style for each widget state; a state left out, and any value left out of a state, comes from `normal`.
#[derive(Clone, Debug, Default, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct StyleSet {
    #[serde(default)]
    pub normal: StyleFile,
    pub hovered: Option<StyleFile>,
    pub focused: Option<StyleFile>,
    pub pressed: Option<StyleFile>,
    pub disabled: Option<StyleFile>,
    pub selected: Option<StyleFile>,
    pub checked: Option<StyleFile>,
}

/// One state's look. Colours are colour names or `#rrggbb`/`#rrggbbaa`.
#[derive(Clone, Debug, Default, PartialEq, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct StyleFile {
    pub fill: Option<String>,
    /// A nine-slice sprite from the game's atlas, by name.
    pub sprite: Option<String>,
    pub border: Option<String>,
    pub border_width: Option<u16>,
    pub text: Option<String>,
    /// Top, right, bottom, left, in virtual pixels.
    pub padding: Option<[u16; 4]>,
}

impl StyleFile {
    /// `self` with every value `top` sets replaced.
    pub fn under(&self, top: &StyleFile) -> StyleFile {
        StyleFile {
            fill: top.fill.clone().or_else(|| self.fill.clone()),
            sprite: top.sprite.clone().or_else(|| self.sprite.clone()),
            border: top.border.clone().or_else(|| self.border.clone()),
            border_width: top.border_width.or(self.border_width),
            text: top.text.clone().or_else(|| self.text.clone()),
            padding: top.padding.or(self.padding),
        }
    }
}

impl StyleSet {
    pub fn state(&self, i: usize) -> Option<&StyleFile> {
        [
            Some(&self.normal),
            self.hovered.as_ref(),
            self.focused.as_ref(),
            self.pressed.as_ref(),
            self.disabled.as_ref(),
            self.selected.as_ref(),
            self.checked.as_ref(),
        ][i]
    }

    /// `self` with every state of `top` laid over it.
    pub fn under(&self, top: &StyleSet) -> StyleSet {
        let merge = |a: &Option<StyleFile>, b: &Option<StyleFile>| match (a, b) {
            (Some(a), Some(b)) => Some(a.under(b)),
            (a, b) => b.clone().or_else(|| a.clone()),
        };
        StyleSet {
            normal: self.normal.under(&top.normal),
            hovered: merge(&self.hovered, &top.hovered),
            focused: merge(&self.focused, &top.focused),
            pressed: merge(&self.pressed, &top.pressed),
            disabled: merge(&self.disabled, &top.disabled),
            selected: merge(&self.selected, &top.selected),
            checked: merge(&self.checked, &top.checked),
        }
    }
}

impl Section {
    /// `self` with `top`'s colours, sizes, focus colour and styles laid over it.
    pub fn under(&self, top: &Section) -> Section {
        let mut out = self.clone();
        out.colors.extend(top.colors.clone());
        out.text.extend(top.text.clone());
        if top.focus.is_some() {
            out.focus = top.focus.clone();
        }
        for (key, set) in &top.styles {
            let merged = out
                .styles
                .get(key)
                .map_or_else(|| set.clone(), |s| s.under(set));
            out.styles.insert(key.clone(), merged);
        }
        out
    }
}
