//! The host-owned controls panel: pick a slot, capture the next fresh input, reset, close.

use fixed::Fx;
use game::{Inputs, SCREEN_SIZE, Ui, UiRect};

use super::{ActionManifest, Binding, DigitalSource, RecordedControl};

/// The panel covers a fixed screen rectangle, one row per action plus a strip of three buttons.
const PANEL_WIDTH: i32 = 560;
const ROW_HEIGHT: i32 = 28;
const INSET: i32 = 12;
const STRIP: i32 = 36;
/// Rows shown at once. The window follows the selection, so a longer manifest still reaches
/// every action.
const MAX_ROWS: usize = 8;

/// Widget IDs. Rows take [`ROW_ID`] plus the action's index in target-name order.
pub const ROW_ID: u32 = 0x10_000;
pub const PLAYER_ID: u32 = 0x10_100;
pub const RESET_ID: u32 = 0x10_101;
pub const BACK_ID: u32 = 0x10_102;

/// One step the panel asks of its host. The host applies it to the saved settings and to the
/// live map at the next tick boundary; the panel itself owns no bindings.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PanelEdit {
    /// The captured input replaces the action's sources. An empty source list is an unbind.
    Bind {
        player: usize,
        action: String,
        binding: Binding,
    },
    /// Restore the player's manifest defaults.
    Reset { player: usize },
    /// Leave the panel.
    Close,
}

/// The host-owned Controls panel. It owns the selected player and action and the pending
/// capture only: saved settings, the live map and replay history stay outside it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ControlsPanel {
    player: usize,
    selected: usize,
    capture: Option<usize>,
}

impl ControlsPanel {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn player(&self) -> usize {
        self.player
    }

    pub fn set_player(&mut self, player: usize) {
        self.player = player % 4;
    }

    /// The selected action's index in target-name order.
    pub fn selected(&self) -> usize {
        self.selected
    }

    pub fn capturing(&self) -> bool {
        self.capture.is_some()
    }

    /// Runs one panel tick. `pressed` lists the digital sources whose fresh presses arrived this
    /// tick, observed before game filtering; the panel consumes the first one while capturing.
    /// Confirming a row starts a capture, which never binds a press that arrived in the same tick.
    /// Aim rows wait, because digital sources cannot feed an analog aim.
    pub fn tick(
        &mut self,
        ui: &mut Ui,
        inputs: &Inputs,
        previous: &Inputs,
        manifest: &ActionManifest,
        pressed: &[DigitalSource],
    ) -> Option<PanelEdit> {
        let names: Vec<&String> = manifest.targets.keys().collect();
        self.selected = self.selected.min(names.len().saturating_sub(1));
        let visible = self.visible(names.len());
        let mut order: Vec<u32> = visible.iter().map(|&index| ROW_ID + index as u32).collect();
        order.extend([PLAYER_ID, RESET_ID, BACK_ID]);
        let mut frame = ui.tick(inputs, previous, &order);
        let mut edit = None;
        if let Some(index) = self.capture {
            if let Some(&source) = pressed.first() {
                let name = names[index];
                if let Some(binding) = capture_binding(manifest.targets[name], source) {
                    self.capture = None;
                    edit = Some(PanelEdit::Bind {
                        player: self.player,
                        action: name.clone(),
                        binding,
                    });
                }
            }
        } else {
            for (slot, &index) in visible.iter().enumerate() {
                if frame.button(ROW_ID + index as u32, row_rect(slot), "") {
                    self.selected = index;
                    self.capture = Some(index);
                }
            }
            if frame.button(PLAYER_ID, strip_rect(0), "") {
                self.player = (self.player + 1) % 4;
            }
            if frame.button(RESET_ID, strip_rect(1), "") {
                edit = Some(PanelEdit::Reset {
                    player: self.player,
                });
            }
        }
        if frame.button(BACK_ID, strip_rect(2), "") {
            self.capture = None;
            edit = Some(PanelEdit::Close);
        }
        edit
    }

    fn visible(&self, len: usize) -> Vec<usize> {
        let start = self
            .selected
            .saturating_sub(MAX_ROWS - 1)
            .min(len.saturating_sub(MAX_ROWS));
        (start..(start + MAX_ROWS).min(len)).collect()
    }
}

fn capture_binding(target: RecordedControl, source: DigitalSource) -> Option<Binding> {
    match target {
        RecordedControl::Button(_) => Some(Binding::Button(vec![source])),
        RecordedControl::Axis(_) => Some(Binding::Axis {
            negative: vec![],
            positive: vec![source],
            analog: vec![],
        }),
        RecordedControl::Aim => None,
    }
}

fn px(value: i32) -> Fx {
    Fx::from_int(value)
}

fn origin() -> (i32, i32) {
    let height = INSET * 2 + ROW_HEIGHT * MAX_ROWS as i32 + STRIP;
    (
        (SCREEN_SIZE[0] - PANEL_WIDTH) / 2,
        (SCREEN_SIZE[1] - height) / 2,
    )
}

pub(crate) fn row_rect(slot: usize) -> UiRect {
    let (x, y) = origin();
    UiRect::new(
        px(x + INSET),
        px(y + INSET + slot as i32 * ROW_HEIGHT),
        px(PANEL_WIDTH - INSET * 2),
        px(ROW_HEIGHT),
    )
}

pub(crate) fn strip_rect(index: usize) -> UiRect {
    let (x, y) = origin();
    let width = (PANEL_WIDTH - INSET * 2) / 3;
    UiRect::new(
        px(x + INSET + index as i32 * width),
        px(y + INSET + ROW_HEIGHT * MAX_ROWS as i32),
        px(width),
        px(STRIP),
    )
}
