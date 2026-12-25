//! How a player's touch layout is kept on the device (TC-4): one small JSON document a game, beside the key bindings
//! and apart from them, so saving a layout can never cost another game its keys.

use std::path::{Path, PathBuf};
use std::{fs, io};

use game::touch_controls::{TouchChange, TouchControl, TouchLayout};
use serde_json::{Map, Value, json};

/// The version this engine writes and reads.
const VERSION: u64 = 1;

/// Where a host keeps one game's touch layout document. An error is a plain sentence for the log; a failed save
/// leaves the earlier document in place.
pub trait TouchStore {
    /// The saved text, or `None` when nothing was saved yet.
    fn load(&self) -> Result<Option<String>, String>;
    fn save(&mut self, text: &str) -> Result<(), String>;
}

/// A touch layout in a file, replaced through a temporary file beside it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TouchFile {
    path: PathBuf,
}

impl TouchFile {
    /// `touch.json` in a game's data folder ([`data_dir`](crate::platform::data_dir)).
    pub fn in_dir(dir: &Path) -> TouchFile {
        TouchFile {
            path: dir.join("touch.json"),
        }
    }
}

impl TouchStore for TouchFile {
    fn load(&self) -> Result<Option<String>, String> {
        match fs::read_to_string(&self.path) {
            Ok(text) => Ok(Some(text)),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(format!("{} cannot be read: {e}", self.path.display())),
        }
    }

    fn save(&mut self, text: &str) -> Result<(), String> {
        let temp = self.path.with_extension("json.tmp");
        let folder = self.path.parent().map_or(Ok(()), fs::create_dir_all);
        folder
            .and_then(|()| fs::write(&temp, text))
            .and_then(|()| fs::rename(&temp, &self.path))
            .map_err(|e| format!("{} cannot be written: {e}", self.path.display()))
    }
}

/// `layout` as the text a [`TouchStore`] keeps. Controls that were not changed are left out.
pub fn encode_touch_layout(layout: &TouchLayout) -> String {
    let mut controls = Map::new();
    for control in TouchControl::ALL {
        let change = layout.change(control);
        if change != TouchChange::default() {
            let value = json!({ "shift": change.shift, "size": change.size });
            controls.insert(control.key().to_owned(), value);
        }
    }
    let document = json!({
        "version": VERSION,
        "swapped": layout.swapped,
        "opacity": layout.opacity(),
        "controls": controls,
    });
    format!("{document:#}\n")
}

/// The layout in `text`, with a sentence for each part that could not be read. Such a part keeps its default; sizes and
/// opacities out of range are brought back into it.
pub fn decode_touch_layout(text: &str) -> (TouchLayout, Vec<String>) {
    let mut layout = TouchLayout::default();
    let document: Value = match serde_json::from_str(text) {
        Ok(document) => document,
        Err(e) => return (layout, vec![format!("the touch layout is not JSON: {e}")]),
    };
    if document["version"].as_u64() != Some(VERSION) {
        let problem = format!("the touch layout is not version {VERSION}");
        return (layout, vec![problem]);
    }
    let mut problems = Vec::new();
    let mut bad = |part: &str| problems.push(format!("the touch layout's {part} cannot be read"));
    match &document["swapped"] {
        Value::Null => {}
        Value::Bool(swapped) => layout.swapped = *swapped,
        _ => bad("swapped"),
    }
    match (&document["opacity"], document["opacity"].as_u64()) {
        (Value::Null, _) => {}
        (_, Some(percent)) => layout.set_opacity(u8::try_from(percent).unwrap_or(u8::MAX)),
        _ => bad("opacity"),
    }
    for control in TouchControl::ALL {
        let saved = &document["controls"][control.key()];
        if saved.is_null() {
            continue;
        }
        match read_change(saved) {
            Some(change) => layout.set_change(control, change),
            None => bad(control.key()),
        }
    }
    (layout, problems)
}

fn read_change(saved: &Value) -> Option<TouchChange> {
    let shift: [i16; 2] = serde_json::from_value(saved["shift"].clone()).ok()?;
    let size = u16::try_from(saved["size"].as_u64()?).unwrap_or(u16::MAX);
    Some(TouchChange { shift, size })
}
