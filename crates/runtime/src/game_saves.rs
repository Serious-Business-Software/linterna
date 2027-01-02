//! What the window does with a game's save and load requests: the events `TickCtx::save_to` and
//! `TickCtx::load_from` emit, and the quick-save keys (F5 saves to [`QUICK_SLOT`], F8 loads it). Deciding is kept
//! apart from doing, so it is tested without a window.

pub use game::save::SharedStore;
use game::save::{
    DELETE, LOAD, SAVE, SaveError, SaveFile, SaveGame, SaveInfo, SaveStore, Saves, valid_slot,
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
    /// Empty this slot.
    Delete(&'static str),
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

/// True when no player's binding in `map` uses either quick-save key, so the keys can save and load: a game that
/// binds F5 or F8 itself keeps them.
pub fn quick_keys_free(map: &crate::bindings::ActionMap) -> bool {
    use crate::bindings::{Action, InputSource};
    const ACTIONS: [Action; 13] = [
        Action::MoveLeft,
        Action::MoveRight,
        Action::MoveDown,
        Action::MoveUp,
        Action::Action,
        Action::Start,
        Action::Back,
        Action::Secondary,
        Action::Run,
        Action::Interact,
        Action::Sleep,
        Action::ShoulderLeft,
        Action::ShoulderRight,
    ];
    let binds = |key: KeyCode| {
        (0..4).any(|p| {
            ACTIONS
                .iter()
                .any(|&a| map.sources(p, a).contains(&InputSource::Key(key)))
        })
    };
    !binds(QUICK_SAVE_KEY) && !binds(QUICK_LOAD_KEY)
}

/// The save, load and delete requests among a tick's `events`, in order, against the game's `slots`, then `quick` if a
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
            DELETE => Some(slot(e.id).map_or_else(|a| a, SaveAction::Delete)),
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
        SaveAction::Delete(slot) => ("Deleted", slot),
        SaveAction::UnknownSlot(id) => {
            return [
                "Not saved".into(),
                format!("The game has no save slot {id}"),
            ];
        }
    };
    let failed = match action {
        SaveAction::Save(_) => "Not saved",
        SaveAction::Delete(_) => "Not deleted",
        _ => "Not loaded",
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
        SaveError::Refused(why) => why.clone(),
        SaveError::Content(_) => "Needs content that is not installed".into(),
    }
}

/// Writes a slot's text; runs on the writer thread.
pub type SlotWriter = Box<dyn FnMut(&str, &str) -> Result<(), SaveError> + Send>;

/// Work run on its own thread beside the writer, such as a cloud sync, so a load never waits for it: called when
/// the thread starts, after writes (with `true`) and every few seconds while idle (with `false`); it decides itself
/// whether to act, and returns toast lines for the player.
pub type SyncTask = Box<dyn FnMut(bool) -> Vec<[String; 2]> + Send>;

/// How often an idle [`SyncTask`] is called.
#[cfg(not(target_arch = "wasm32"))]
const SYNC_POLL: std::time::Duration = std::time::Duration::from_secs(5);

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
    /// Work for the writer thread beside the writes (taken once), such as a cloud sync.
    fn sync_task(&mut self) -> Option<SyncTask> {
        None
    }
    /// Empties `slot`; `false` if it held no save. Waits for nothing: a host finishes pending writes first.
    fn delete(&self, slot: &str) -> Result<bool, SaveError>;
    /// Something that lists the game's filled slots (`Saves::filled`), for the launch driver's
    /// `LaunchContext::saves` ([`list_saves_at_launch`]).
    fn lister(&self) -> crate::launch::SlotLister;
}

/// Gives a launch game's driver the slots of `hook`, so each new session's `LaunchContext::saves` lists the filled
/// ones. Both hosts call it before the first session starts; without a driver or a hook nothing changes.
pub fn list_saves_at_launch<
    G: Game,
    S: crate::launch::ProfileStore,
    C: crate::launch::HostClock,
>(
    driver: Option<&mut crate::launch::LaunchDriver<S, C>>,
    hook: Option<&dyn SaveHook<G>>,
) {
    if let (Some(driver), Some(hook)) = (driver, hook) {
        driver.set_saves(hook.lister());
    }
}

struct Hook<G, S> {
    saves: Saves<G, SharedStore<S>>,
    sync: Option<SyncTask>,
}

/// The window's hook for `G`'s slots in `store`.
pub fn hook<G: SaveGame + 'static, S: SaveStore + Send + 'static>(
    store: S,
) -> Box<dyn SaveHook<G>> {
    hook_shared(SharedStore::new(store), None)
}

/// The window's hook for `G`'s slots in a store shared with other work, such as `sync` on the writer thread.
pub fn hook_shared<G: SaveGame + 'static, S: SaveStore + Send + 'static>(
    store: SharedStore<S>,
    sync: Option<SyncTask>,
) -> Box<dyn SaveHook<G>> {
    Box::new(Hook {
        saves: Saves::new(store),
        sync,
    })
}

impl<G: SaveGame + 'static, S: SaveStore + Send + 'static> SaveHook<G> for Hook<G, S> {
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

    fn sync_task(&mut self) -> Option<SyncTask> {
        self.sync.take()
    }

    fn delete(&self, slot: &str) -> Result<bool, SaveError> {
        Saves::<G, _>::new(self.saves.store().clone()).delete(slot)
    }

    fn lister(&self) -> crate::launch::SlotLister {
        let saves = Saves::<G, _>::new(self.saves.store().clone());
        Box::new(move || saves.filled().map_err(|e| e.to_string()))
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
    #[cfg(not(target_arch = "wasm32"))]
    notes: std::sync::mpsc::Receiver<[String; 2]>,
}

impl SaveWriter {
    pub fn new(write: SlotWriter) -> SaveWriter {
        SaveWriter::with_sync(write, None)
    }

    /// A writer that also runs `sync` on a thread of its own (see [`SyncTask`]). On the web there are no threads,
    /// and `sync` is not run.
    pub fn with_sync(mut write: SlotWriter, sync: Option<SyncTask>) -> SaveWriter {
        #[cfg(not(target_arch = "wasm32"))]
        {
            use std::sync::mpsc::{RecvTimeoutError, channel};
            let (jobs, queue) = channel::<(SaveAction, String, SaveInfo)>();
            let (report, done) = channel();
            let (note, notes) = channel();
            let (poke, pokes) = channel::<()>();
            if let Some(mut sync) = sync {
                std::thread::spawn(move || {
                    let mut wrote = false;
                    loop {
                        for line in sync(wrote) {
                            let _ = note.send(line);
                        }
                        wrote = match pokes.recv_timeout(SYNC_POLL) {
                            Ok(()) => {
                                pokes.try_iter().for_each(drop);
                                true
                            }
                            Err(RecvTimeoutError::Timeout) => false,
                            Err(RecvTimeoutError::Disconnected) => break,
                        };
                    }
                });
            }
            std::thread::spawn(move || {
                for (action, text, info) in queue {
                    let slot = info.slot.clone();
                    let outcome = write(&slot, &text).map(|()| info);
                    if outcome.is_ok() {
                        let _ = poke.send(());
                    }
                    if report.send((action, outcome)).is_err() {
                        break;
                    }
                }
            });
            SaveWriter {
                jobs,
                done,
                pending: 0,
                notes,
            }
        }
        #[cfg(target_arch = "wasm32")]
        {
            let _ = (&mut write, sync);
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

    /// Toast lines from the writer thread's sync task since the last call.
    pub fn notes(&mut self) -> Vec<[String; 2]> {
        #[cfg(not(target_arch = "wasm32"))]
        {
            self.notes.try_iter().collect()
        }
        #[cfg(target_arch = "wasm32")]
        {
            Vec::new()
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
