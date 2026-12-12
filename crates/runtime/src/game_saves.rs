//! What the window does with a game's save and load requests: the events `TickCtx::save_to` and
//! `TickCtx::load_from` emit, and the quick-save keys (F5 saves to [`QUICK_SLOT`], F8 loads it). Deciding is kept
//! apart from doing, so it is tested without a window.

use game::Event;
use game::save::{LOAD, SAVE, SaveError, SaveInfo};
use winit::keyboard::KeyCode;

/// The slot the quick-save keys use.
pub const QUICK_SLOT: &str = "quick";
/// The key that quick-saves.
pub const QUICK_SAVE_KEY: KeyCode = KeyCode::F5;
/// The key that quick-loads.
pub const QUICK_LOAD_KEY: KeyCode = KeyCode::F8;

/// One thing to do after a tick.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SaveAction {
    /// Save the game as it is now to this slot.
    Save(&'static str),
    /// Replace the game with the save in this slot.
    Load(&'static str),
    /// The game named a slot index past its `SaveGame::SLOTS`.
    UnknownSlot(u32),
}

/// A quick-save key press.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum QuickKey {
    Save,
    Load,
}

impl QuickKey {
    /// The quick-save key `code` is, if the keys are on: the game allows them (`SaveGame::QUICK_SAVE_KEYS`), it has
    /// not bound the key itself, no text field is being edited and no replay is playing.
    pub fn from_key(code: KeyCode, allowed: bool) -> Option<QuickKey> {
        match code {
            _ if !allowed => None,
            QUICK_SAVE_KEY => Some(QuickKey::Save),
            QUICK_LOAD_KEY => Some(QuickKey::Load),
            _ => None,
        }
    }
}

/// The save and load requests among a tick's `events`, in order, against the game's `slots`, then `quick` if a
/// quick-save key was pressed. A request naming an index past `slots` is [`SaveAction::UnknownSlot`].
pub fn save_actions(
    events: &[Event],
    slots: &'static [&'static str],
    quick: Option<QuickKey>,
) -> Vec<SaveAction> {
    let slot = |id: u32| {
        slots
            .get(id as usize)
            .copied()
            .ok_or(SaveAction::UnknownSlot(id))
    };
    let mut actions: Vec<SaveAction> = events
        .iter()
        .filter_map(|e| match e.kind {
            SAVE => Some(slot(e.id).map_or_else(|a| a, SaveAction::Save)),
            LOAD => Some(slot(e.id).map_or_else(|a| a, SaveAction::Load)),
            _ => None,
        })
        .collect();
    actions.extend(quick.map(|key| match key {
        QuickKey::Save => SaveAction::Save(QUICK_SLOT),
        QuickKey::Load => SaveAction::Load(QUICK_SLOT),
    }));
    actions
}

/// The toast for an action's outcome: a title and one short line a player understands.
pub fn toast_lines(action: SaveAction, outcome: Result<&SaveInfo, &SaveError>) -> [String; 2] {
    let (title, slot) = match action {
        SaveAction::Save(slot) => ("Saved", slot),
        SaveAction::Load(slot) => ("Loaded", slot),
        SaveAction::UnknownSlot(id) => {
            return [
                "Not saved".into(),
                format!("The game has no save slot {id}"),
            ];
        }
    };
    let failed = if matches!(action, SaveAction::Save(_)) {
        "Not saved"
    } else {
        "Not loaded"
    };
    match outcome {
        Ok(info) if info.label.is_empty() => [title.into(), slot.into()],
        Ok(info) => [title.into(), format!("{slot}: {}", info.label)],
        Err(err) => [failed.into(), short_reason(slot, err)],
    }
}

fn short_reason(slot: &str, err: &SaveError) -> String {
    match err {
        SaveError::NotFound(_) => format!("No save in {slot}"),
        SaveError::NewerState { .. } => "Made by a newer version of the game".into(),
        SaveError::NewerFormat { .. } => "Made by a newer version of Linterna".into(),
        SaveError::WrongGame { .. } | SaveError::NotASave => {
            format!("{slot} is not this game's save")
        }
        SaveError::Corrupt(_) => format!("The save in {slot} is damaged"),
        SaveError::Migration { .. } | SaveError::Config(_) => {
            format!("The save in {slot} is too old for this version")
        }
        SaveError::Unsaveable(_) => "This game cannot be saved".into(),
        SaveError::Store(_) => "The device refused the save".into(),
        SaveError::BadSlotName => format!("{slot} is not a slot name"),
    }
}
