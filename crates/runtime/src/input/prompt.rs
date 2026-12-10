//! Prompt labels from the live bindings: what the UI's prompts show for each recorded button and kind of input.

use super::{ActionMap, Binding, DigitalSource, PadButton, RecordedControl};
use game::platform::InputKind;

/// What drives recorded button `bit` (0 to 15) for player one on `kind` of input, by its first bound source of
/// that kind: a key ("Space", "J") or mouse button ("Right click") for the keyboard and mouse, a pad button by
/// its usual face name ("A", "LB") for a controller, "Tap" for touch. `None` when nothing of that kind is bound.
pub fn prompt_label(map: &ActionMap, bit: u8, kind: InputKind) -> Option<String> {
    map.bindings(0)
        .find_map(|(target, binding)| match (target, binding) {
            (RecordedControl::Button(b), Binding::Button(sources)) if b == bit => {
                sources.iter().find_map(|s| source_prompt(s, kind))
            }
            _ => None,
        })
}

fn source_prompt(source: &DigitalSource, kind: InputKind) -> Option<String> {
    match (kind, source) {
        (InputKind::KeyboardMouse, DigitalSource::Key(key)) => {
            let name = format!("{key:?}");
            let short = name
                .strip_prefix("Key")
                .or_else(|| name.strip_prefix("Digit"));
            Some(short.unwrap_or(&name).to_string())
        }
        (InputKind::KeyboardMouse, DigitalSource::Mouse(button)) => {
            Some(format!("{button:?} click"))
        }
        (InputKind::Controller, DigitalSource::Pad(button)) => Some(pad_name(*button)),
        (InputKind::Touch, DigitalSource::Tap) => Some("Tap".to_string()),
        _ => None,
    }
}

fn pad_name(button: PadButton) -> String {
    let name = match button {
        PadButton::South => "A",
        PadButton::East => "B",
        PadButton::West => "X",
        PadButton::North => "Y",
        PadButton::LeftBumper => "LB",
        PadButton::RightBumper => "RB",
        PadButton::LeftTrigger => "LT",
        PadButton::RightTrigger => "RT",
        other => return format!("{other:?}"),
    };
    name.to_string()
}
