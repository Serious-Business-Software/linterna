//! Browser-local save slots: one `localStorage` entry per slot, named by [`save_key`], so a save replaces only its
//! own entry. Storage is small (about 5 MiB a site) and some browsers clear it after a week without a visit.

use crate::settings::Storage;
use game::save::{SaveError, SaveInfo, SaveStore, valid_slot};
use game::session::SessionError;
use game::{Event, Game};
use runtime::bindings::ActionMap;
use runtime::game_saves::{
    QuickKey, SaveAction, SaveHook, SlotWriter, quick_keys_free, save_actions,
};
use runtime::launch::{HostClock, LiveSession, ProfileStore};
use winit::keyboard::KeyCode;

/// The browser storage entry that holds `game`'s save in `slot`.
pub fn save_key(game: &str, slot: &str) -> String {
    format!("linterna.save.{game}.{slot}")
}

/// One game's save slots over browser storage. It reads and writes only entries named by [`save_key`] for its
/// game, and lists only valid slot names, so another game whose name starts with this one's is never listed.
#[derive(Clone, Debug, Default)]
pub struct WebSaves<S> {
    storage: S,
    prefix: String,
}

impl<S> WebSaves<S> {
    /// The slots of `game` (its `Game::NAME`) over `storage`.
    pub fn new(storage: S, game: &str) -> Self {
        Self {
            storage,
            prefix: save_key(game, ""),
        }
    }

    /// The storage it reads and writes.
    pub fn storage(&self) -> &S {
        &self.storage
    }

    pub fn storage_mut(&mut self) -> &mut S {
        &mut self.storage
    }
}

impl<S: Storage> SaveStore for WebSaves<S> {
    fn read(&self, slot: &str) -> Result<Option<String>, String> {
        self.storage.get(&format!("{}{slot}", self.prefix))
    }

    fn write(&mut self, slot: &str, text: &str) -> Result<(), String> {
        self.storage.set(&format!("{}{slot}", self.prefix), text)
    }

    fn remove(&mut self, slot: &str) -> Result<bool, String> {
        self.storage.remove(&format!("{}{slot}", self.prefix))
    }

    fn slots(&self) -> Result<Vec<String>, String> {
        let keys = self.storage.keys()?;
        Ok(keys
            .iter()
            .filter_map(|key| key.strip_prefix(self.prefix.as_str()))
            .filter(|slot| valid_slot(slot))
            .map(str::to_owned)
            .collect())
    }
}

/// The save slots the browser player uses for `game`, over the page's `localStorage`.
#[cfg(target_arch = "wasm32")]
pub fn on_page(game: &str) -> WebSaves<crate::settings::LocalStorage> {
    WebSaves::new(crate::settings::LocalStorage, game)
}

/// A game's save slots as the browser player uses them: the requests `TickCtx::save_to`, `TickCtx::load_from` and
/// `TickCtx::delete_save` make, and the quick-save keys (F5 saves to `quick`, F8 loads it), with the desktop window's
/// rules. A save is written at once (the browser has no writer thread); a load replaces the session through the
/// live session, so a launch game's load goes through `Game::adopt_profile` and a refused load keeps the session.
pub struct PageSaves<G: Game> {
    hook: Box<dyn SaveHook<G>>,
    write: SlotWriter,
    quick: Option<QuickKey>,
    quick_allowed: bool,
}

/// One request and what came of it.
pub type SaveOutcome = (SaveAction, Result<SaveInfo, SaveError>);

impl<G: Game> PageSaves<G> {
    /// The player's saves through `hook`, with the quick-save keys on unless the game turned them off or `bindings`
    /// use either key.
    pub fn new(hook: Box<dyn SaveHook<G>>, bindings: &ActionMap) -> Self {
        let write = hook.writer();
        let mut saves = PageSaves {
            hook,
            write,
            quick: None,
            quick_allowed: false,
        };
        saves.rebind(bindings);
        saves
    }

    /// The bindings changed: the quick-save keys follow them.
    pub fn rebind(&mut self, bindings: &ActionMap) {
        self.quick_allowed = self.hook.quick_keys() && quick_keys_free(bindings);
    }

    /// Whether the quick-save keys are on.
    pub fn quick_keys(&self) -> bool {
        self.quick_allowed
    }

    /// A key pressed (not a repeat, no text field being edited, no recording playing): `true` when it is a
    /// quick-save key, which is then acted on after the frame's ticks and never reaches the game.
    pub fn key(&mut self, code: KeyCode) -> bool {
        match QuickKey::from_key(code, self.quick_allowed) {
            Some(quick) => {
                self.quick = Some(quick);
                true
            }
            None => false,
        }
    }

    /// The quick-save key waiting since the last call.
    pub fn take_quick(&mut self) -> Option<QuickKey> {
        self.quick.take()
    }

    /// Acts on the save, load and delete requests among a tick's `events`, then on `quick`, in order. A save holds
    /// the session as it is now, stamped `now_ms`; a load replaces `live`'s session; a delete empties the slot. Every
    /// save and load has an outcome, for a toast ([`runtime::game_saves::toast_lines`]), and a delete has one only
    /// when it fails; nothing is guessed at.
    pub fn act<S: ProfileStore, C: HostClock>(
        &mut self,
        live: &mut LiveSession<G, S, C>,
        events: &[Event],
        quick: Option<QuickKey>,
        now_ms: u64,
    ) -> Vec<SaveOutcome> {
        let mut out = Vec::new();
        for action in save_actions(events, self.hook.slots(), quick) {
            let outcome = match action {
                SaveAction::Save(slot) => self
                    .hook
                    .encode(slot, live.session(), now_ms)
                    .and_then(|(text, info)| (self.write)(&info.slot, &text).map(|()| info)),
                SaveAction::Load(slot) => {
                    self.hook
                        .load(slot, G::TICK_RATE.max(1))
                        .and_then(|(session, info)| {
                            live.load(session)
                                .map(|()| info)
                                .map_err(|e| SaveError::Refused(refusal(e)))
                        })
                }
                SaveAction::Delete(slot) => match self.hook.delete(slot) {
                    Ok(_) => continue,
                    Err(e) => Err(e),
                },
                SaveAction::UnknownSlot(_) => Err(SaveError::BadSlotName),
            };
            out.push((action, outcome));
        }
        out
    }
}

/// Why the live session refused a loaded save, in the player's words, as the desktop window says it.
fn refusal(e: SessionError) -> String {
    match e {
        SessionError::Config(why) => why,
        e => e.to_string(),
    }
}
