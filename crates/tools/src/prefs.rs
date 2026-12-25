//! How every tool's panel looks (contract rule 24a): `<dir>/tools/prefs.json`, shared by all tools.

use crate::file::{Fields, MAX_BYTES, ToolError};
use crate::shelf::read_prefs;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::path::{Component, Path, PathBuf};

/// The side of the screen the panel is on.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Side {
    Left,
    #[default]
    Right,
}

/// How a slider block is shown: as a slider, or as a number with buttons that step it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum NumberStyle {
    #[default]
    Slider,
    Stepper,
}

/// The panel's preferences. Every field of the file is optional and has a default.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, JsonSchema)]
pub struct Prefs {
    pub side: Side,
    /// 240 to 640 pixels of the game's virtual screen.
    pub width: u16,
    /// 100, 125, 150 or 200 percent.
    pub text_scale: u16,
    /// A theme file, as a path under the folder that holds `tools/`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub theme: Option<String>,
    pub number_style: NumberStyle,
    pub pause_on_open: bool,
}

impl Default for Prefs {
    fn default() -> Prefs {
        Prefs {
            side: Side::Right,
            width: 360,
            text_scale: 100,
            theme: None,
            number_style: NumberStyle::Slider,
            pause_on_open: false,
        }
    }
}

impl Prefs {
    /// Reads and checks a preferences file's text. The error names the field at fault.
    pub fn parse(text: &str) -> Result<Prefs, ToolError> {
        let bad = |field, why: &str| Err(ToolError::new(None, field, why));
        if text.len() > MAX_BYTES {
            return bad("file", &format!("is over {MAX_BYTES} bytes"));
        }
        let value = serde_json::from_str(text).map_err(|e| ToolError::new(None, "file", e))?;
        let (mut f, d) = (Fields::new(None, "file", value)?, Prefs::default());
        let prefs = Prefs {
            side: f.take("side")?.unwrap_or(d.side),
            width: f.take("width")?.unwrap_or(d.width),
            text_scale: f.take("text_scale")?.unwrap_or(d.text_scale),
            theme: f.take("theme")?,
            number_style: f.take("number_style")?.unwrap_or(d.number_style),
            pause_on_open: f.take("pause_on_open")?.unwrap_or(d.pause_on_open),
        };
        f.end()?;
        if !(240..=640).contains(&prefs.width) {
            return bad("width", "must be 240 to 640");
        }
        if ![100, 125, 150, 200].contains(&prefs.text_scale) {
            return bad("text_scale", "must be 100, 125, 150 or 200");
        }
        if prefs.theme.as_deref().is_some_and(|path| !is_under(path)) {
            return bad(
                "theme",
                "must be a path to a file under the folder that holds tools/",
            );
        }
        Ok(prefs)
    }

    /// The text of a preferences file that says all of these.
    pub fn to_json(&self) -> String {
        let text = serde_json::to_string_pretty(self);
        text.expect("preferences hold only JSON") + "\n"
    }
}

/// Whether `path` stays in the folder it is relative to, on every platform.
fn is_under(path: &str) -> bool {
    let plain = |part| matches!(part, Component::Normal(_));
    !path.is_empty() && !path.contains(['\\', ':']) && Path::new(path).components().all(plain)
}

/// `<dir>/tools/prefs.json`, read again whenever it is polled. The last good preferences stay.
#[derive(Clone, Debug)]
pub struct PrefsWatch {
    dir: PathBuf,
    /// What was read last, or why it was not.
    seen: Option<Result<String, String>>,
    prefs: Prefs,
}

impl PrefsWatch {
    /// Starts with the defaults; the first [`PrefsWatch::poll`] reads the file.
    pub fn new(dir: &Path) -> PrefsWatch {
        PrefsWatch {
            dir: dir.into(),
            seen: None,
            prefs: Prefs::default(),
        }
    }

    pub fn prefs(&self) -> &Prefs {
        &self.prefs
    }

    /// The theme file they name.
    pub fn theme(&self) -> Option<PathBuf> {
        self.prefs.theme.as_ref().map(|path| self.dir.join(path))
    }

    /// `None` while the file is unchanged or missing. Otherwise whether its preferences are now in use, or why not; each
    /// change is reported once.
    pub fn poll(&mut self) -> Option<Result<(), ToolError>> {
        let text = read_prefs(&self.dir).map_err(|e| e.to_string());
        let text = text.transpose()?;
        if self.seen.as_ref() == Some(&text) {
            return None;
        }
        let read = match &text {
            Ok(text) => Prefs::parse(text),
            Err(why) => Err(ToolError::new(None, "file", why)),
        };
        self.seen = Some(text);
        Some(read.map(|prefs| self.prefs = prefs))
    }
}
