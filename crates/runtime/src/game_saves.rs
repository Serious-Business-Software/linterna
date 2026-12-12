//! What the window does with a game's save and load requests: the events `TickCtx::save_to` and
//! `TickCtx::load_from` emit, and the quick-save keys (F5 saves to [`QUICK_SLOT`], F8 loads it). Deciding is kept
//! apart from doing, so it is tested without a window.

use game::save::{
    LOAD, SAVE, SaveError, SaveFile, SaveGame, SaveInfo, SaveStore, Saves, valid_slot,
};
use game::session::Session;
use game::{Event, Game};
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

/// A store shared between the frame thread, which reads and loads, and the writer thread, which writes.
pub struct SharedStore<S>(pub std::sync::Arc<std::sync::Mutex<S>>);

impl<S> Clone for SharedStore<S> {
    fn clone(&self) -> Self {
        SharedStore(self.0.clone())
    }
}

impl<S> SharedStore<S> {
    pub fn new(store: S) -> Self {
        SharedStore(std::sync::Arc::new(std::sync::Mutex::new(store)))
    }

    fn with<T>(&self, f: impl FnOnce(&mut S) -> Result<T, String>) -> Result<T, String> {
        f(&mut *self
            .0
            .lock()
            .map_err(|_| "the save store is poisoned".to_string())?)
    }
}

impl<S: SaveStore> SaveStore for SharedStore<S> {
    fn read(&self, slot: &str) -> Result<Option<String>, String> {
        self.with(|s| s.read(slot))
    }

    fn write(&mut self, slot: &str, text: &str) -> Result<(), String> {
        self.with(|s| s.write(slot, text))
    }

    fn remove(&mut self, slot: &str) -> Result<bool, String> {
        self.with(|s| s.remove(slot))
    }

    fn slots(&self) -> Result<Vec<String>, String> {
        self.with(|s| s.slots())
    }
}

/// Writes a slot's text; runs on the writer thread.
pub type SlotWriter = Box<dyn FnMut(&str, &str) -> Result<(), SaveError> + Send>;

/// A game's saves as the window uses them, for any `Game`: made from [`Saves`] for a `SaveGame` by [`hook`].
pub trait SaveHook<G: Game> {
    /// The game's `SaveGame::SLOTS`.
    fn slots(&self) -> &'static [&'static str];
    /// The game's `SaveGame::QUICK_SAVE_KEYS`.
    fn quick_keys(&self) -> bool;
    /// The save of `session` as text and its details, made on the frame thread.
    fn encode(
        &self,
        slot: &str,
        session: &Session<G>,
        saved_at_ms: u64,
    ) -> Result<(String, SaveInfo), SaveError>;
    /// Something that writes a slot's text, for the writer thread.
    fn writer(&self) -> SlotWriter;
    /// The session saved in `slot`, and the save's details.
    fn load(&self, slot: &str, snapshot_every: u32) -> Result<(Session<G>, SaveInfo), SaveError>;
}

struct Hook<G, S> {
    saves: Saves<G, SharedStore<S>>,
}

/// The window's hook for `G`'s slots in `store`.
pub fn hook<G: SaveGame + 'static, S: SaveStore + Send + 'static>(
    store: S,
) -> Box<dyn SaveHook<G>> {
    Box::new(Hook {
        saves: Saves::new(SharedStore::new(store)),
    })
}

impl<G: SaveGame, S: SaveStore + Send + 'static> SaveHook<G> for Hook<G, S> {
    fn slots(&self) -> &'static [&'static str] {
        G::SLOTS
    }

    fn quick_keys(&self) -> bool {
        G::QUICK_SAVE_KEYS
    }

    fn encode(
        &self,
        slot: &str,
        session: &Session<G>,
        saved_at_ms: u64,
    ) -> Result<(String, SaveInfo), SaveError> {
        if !valid_slot(slot) {
            return Err(SaveError::BadSlotName);
        }
        let file = SaveFile::of(session, saved_at_ms)?;
        Ok((file.to_json(), file.info(slot)))
    }

    fn writer(&self) -> SlotWriter {
        let mut store = self.saves.store().clone();
        Box::new(move |slot, text| store.write(slot, text).map_err(SaveError::Store))
    }

    fn load(&self, slot: &str, snapshot_every: u32) -> Result<(Session<G>, SaveInfo), SaveError> {
        let info = self.saves.info(slot)?;
        Ok((self.saves.load(slot, snapshot_every)?, info))
    }
}

/// Writes saves in order off the frame thread (a full flush can take tens of milliseconds) and hands back each
/// outcome. On the web, which has no threads, it writes at once.
pub struct SaveWriter {
    #[cfg(not(target_arch = "wasm32"))]
    jobs: std::sync::mpsc::Sender<(SaveAction, String, SaveInfo)>,
    #[cfg(not(target_arch = "wasm32"))]
    done: std::sync::mpsc::Receiver<(SaveAction, Result<SaveInfo, SaveError>)>,
    #[cfg(target_arch = "wasm32")]
    write: SlotWriter,
    #[cfg(target_arch = "wasm32")]
    finished: Vec<(SaveAction, Result<SaveInfo, SaveError>)>,
    #[cfg(not(target_arch = "wasm32"))]
    pending: usize,
}

impl SaveWriter {
    pub fn new(mut write: SlotWriter) -> SaveWriter {
        #[cfg(not(target_arch = "wasm32"))]
        {
            let (jobs, queue) = std::sync::mpsc::channel::<(SaveAction, String, SaveInfo)>();
            let (report, done) = std::sync::mpsc::channel();
            std::thread::spawn(move || {
                for (action, text, info) in queue {
                    let slot = info.slot.clone();
                    let outcome = write(&slot, &text).map(|()| info);
                    if report.send((action, outcome)).is_err() {
                        break;
                    }
                }
            });
            SaveWriter {
                jobs,
                done,
                pending: 0,
            }
        }
        #[cfg(target_arch = "wasm32")]
        {
            let _ = &mut write;
            SaveWriter {
                write,
                finished: Vec::new(),
            }
        }
    }

    /// Queues `text` for `info.slot`.
    pub fn send(&mut self, action: SaveAction, text: String, info: SaveInfo) {
        #[cfg(not(target_arch = "wasm32"))]
        {
            let slot = info.slot.clone();
            match self.jobs.send((action, text, info)) {
                Ok(()) => self.pending += 1,
                Err(_) => eprintln!("save to {slot} dropped: the writer stopped"),
            }
        }
        #[cfg(target_arch = "wasm32")]
        {
            let outcome = (self.write)(&info.slot, &text).map(|()| info);
            self.finished.push((action, outcome));
        }
    }

    /// The outcomes of finished writes; with `wait`, after every queued write has finished.
    pub fn finished(&mut self, wait: bool) -> Vec<(SaveAction, Result<SaveInfo, SaveError>)> {
        #[cfg(not(target_arch = "wasm32"))]
        {
            let mut out = Vec::new();
            while self.pending > 0 {
                let next = if wait {
                    self.done.recv().ok()
                } else {
                    self.done.try_recv().ok()
                };
                let Some(done) = next else { break };
                self.pending -= 1;
                out.push(done);
            }
            out
        }
        #[cfg(target_arch = "wasm32")]
        {
            let _ = wait;
            std::mem::take(&mut self.finished)
        }
    }
}
