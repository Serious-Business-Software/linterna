//! Prompt labels: what a prompt span shows for each control and kind of input, as plain data. The host fills it
//! from the player's live bindings (Clarifications, host types); with nothing set a prompt shows the default
//! label of its control for that kind of input.

use crate::UiControls;
use crate::layout::headless_prompt;
use game::platform::InputKind;
use game::widget::PromptControl;
use std::collections::BTreeMap;

/// Each control's label per kind of input.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PromptTable {
    labels: BTreeMap<(u8, u32), String>,
}

fn kind_key(kind: InputKind) -> u8 {
    match kind {
        InputKind::KeyboardMouse => 0,
        InputKind::Touch => 1,
        InputKind::Controller => 2,
    }
}

fn control_key(control: PromptControl) -> u32 {
    match control {
        PromptControl::Button(bits) => u32::from(bits),
        PromptControl::Confirm => 1 << 16,
        PromptControl::Back => 2 << 16,
        PromptControl::NextTab => 3 << 16,
        PromptControl::PrevTab => 4 << 16,
    }
}

/// The label of `control` for `kind` with no bindings read: the keyboard's default keys, a controller's face and
/// shoulder buttons, or a touch screen's gestures; a game button shows its name.
pub fn default_prompt(control: PromptControl, kind: InputKind) -> String {
    let named = match (kind, control) {
        (InputKind::Controller, PromptControl::Confirm) => "A",
        (InputKind::Controller, PromptControl::Back) => "B",
        (InputKind::Controller, PromptControl::NextTab) => "RB",
        (InputKind::Controller, PromptControl::PrevTab) => "LB",
        (InputKind::Touch, PromptControl::Confirm) => "Tap",
        (InputKind::Touch, PromptControl::Back) => "Back",
        (InputKind::Touch, PromptControl::NextTab) => "Next tab",
        (InputKind::Touch, PromptControl::PrevTab) => "Previous tab",
        _ => return headless_prompt(control),
    };
    named.to_string()
}

impl PromptTable {
    /// A table with every label at its default.
    pub fn new() -> PromptTable {
        PromptTable::default()
    }

    /// Shows `label` for `control` when the player last used `kind`.
    pub fn set(&mut self, control: PromptControl, kind: InputKind, label: impl Into<String>) {
        self.labels
            .insert((kind_key(kind), control_key(control)), label.into());
    }

    /// The label of `control` for `kind`: the one set, else [`default_prompt`].
    pub fn label(&self, control: PromptControl, kind: InputKind) -> String {
        match self.labels.get(&(kind_key(kind), control_key(control))) {
            Some(label) => label.clone(),
            None => default_prompt(control, kind),
        }
    }

    /// A table read from bindings: `bound(bit, kind)` names what drives recorded button `bit` (0 to 15) on that
    /// kind of input, if anything. Confirm, back and the tab controls show the first bit of their `controls` mask
    /// that has a label; each game button shows its own.
    pub fn from_bindings(
        controls: &UiControls,
        bound: impl Fn(u8, InputKind) -> Option<String>,
    ) -> PromptTable {
        let mut table = PromptTable::new();
        let kinds = [
            InputKind::KeyboardMouse,
            InputKind::Touch,
            InputKind::Controller,
        ];
        let masks = [
            (PromptControl::Confirm, controls.confirm),
            (PromptControl::Back, controls.back),
            (PromptControl::NextTab, controls.next_tab),
            (PromptControl::PrevTab, controls.prev_tab),
        ];
        for kind in kinds {
            for bit in 0..16u8 {
                if let Some(label) = bound(bit, kind) {
                    table.set(PromptControl::Button(1 << bit), kind, label);
                }
            }
            for (control, mask) in masks {
                let first = (0..16u8)
                    .filter(|b| mask & (1 << b) != 0)
                    .find_map(|b| bound(b, kind));
                if let Some(label) = first {
                    table.set(control, kind, label);
                }
            }
        }
        table
    }
}
