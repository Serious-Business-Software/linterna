//! Progress saves: a game's state at one tick, kept in a versioned JSON document that loads back into a session
//! which plays on exactly as the original run would have. A game opts in with [`SaveGame`].

use crate::Game;
use crate::launch::LaunchContext;
use crate::prelude::*;
use crate::session::{Session, SessionError};
use content::{ContentLibrary, ContentManifest, ContentSet, Limits, Mismatch};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::Value;

mod draft;
mod slots;
pub use draft::Draft;
#[cfg(feature = "std")]
pub use slots::SharedStore;
pub use slots::{
    CONFLICT_PREFIX, ConflictCopy, Listed, MemoryStore, SaveStore, Saves, conflict_name,
    parse_conflict_name, valid_slot,
};

/// The `format` every save document carries.
pub const SAVE_FORMAT: &str = "linterna-save";
/// The envelope version this engine writes for a save without content. Version 2 added `launch`; version 1 saves
/// still load.
pub const SAVE_FORMAT_VERSION: u32 = 2;
/// The envelope version of a save with content packs, the newest this engine reads (mods and runtime content, rule
/// 16).
pub const SAVE_CONTENT_FORMAT_VERSION: u32 = 3;

/// A game whose state can be saved and loaded. Its state must deserialize back to an equal state. The saved config
/// is part of the save too, so [`SaveGame::STATE_VERSION`] covers changes to the config's shape as well.
pub trait SaveGame: Game<State: DeserializeOwned> {
    /// The version of the saved state's shape. Raise it when a change to the state would stop older saves from
    /// loading as they are, and teach [`SaveGame::migrate`] the step from the previous version.
    const STATE_VERSION: u32 = 1;
    /// The game's release, shown beside a save (such as `env!("CARGO_PKG_VERSION")`). Informational only.
    const GAME_VERSION: &'static str = "";
    /// The slots a game can name from `tick` by their index, with `TickCtx::save_to` and `TickCtx::load_from`.
    const SLOTS: &'static [&'static str] = &[];
    /// Whether the window's quick-save keys work: F5 saves to the slot `quick` and F8 loads it, unless the game
    /// binds those keys itself. Set it to `false` to keep saving to the game's own menus.
    const QUICK_SAVE_KEYS: bool = true;

    /// Upgrades a save's state and config from state version `from` to `from + 1`, in place. Called once per
    /// version until the save reaches [`SaveGame::STATE_VERSION`]. The default knows no older versions.
    fn migrate(from: u32, save: &mut Migrating) -> Result<(), String> {
        let _ = save;
        Err(format!(
            "the game has no migration from state version {from}"
        ))
    }

    /// Called first by [`SaveFile::of`] and [`SaveFile::into_session`], before any state is written or read: makes
    /// ready whatever the state's `Deserialize` needs, such as registering `skel` skeletons by name. The default
    /// does nothing.
    fn prepare() {}

    /// A short description of the state for a list of saves, such as "Chapter 2". Empty by default.
    fn label(state: &Self::State) -> String {
        let _ = state;
        String::new()
    }
}

/// The event kind [`TickCtx::save_to`] emits: `id` is the slot's index in [`SaveGame::SLOTS`].
pub const SAVE: &str = "save";
/// The event kind [`TickCtx::load_from`] emits: `id` is the slot's index in [`SaveGame::SLOTS`].
pub const LOAD: &str = "load";
/// The event kind [`TickCtx::delete_save`] emits: `id` is the slot's index in [`SaveGame::SLOTS`].
pub const DELETE: &str = "save.delete";

impl crate::TickCtx {
    /// Asks the host to save the game, as it is after this tick, to the slot at `slot` in [`SaveGame::SLOTS`]. Like
    /// an achievement this is output, never state: headless runs, replays and the agent tools ignore it.
    pub fn save_to(&mut self, slot: u32) {
        self.emit(SAVE, slot, 0);
    }

    /// Asks the host to replace the game with the save in the slot at `slot` in [`SaveGame::SLOTS`] after this
    /// tick. Ignored where saves are off, like [`TickCtx::save_to`](crate::TickCtx::save_to).
    pub fn load_from(&mut self, slot: u32) {
        self.emit(LOAD, slot, 0);
    }

    /// Asks the host to empty the slot at `slot` in [`SaveGame::SLOTS`] after this tick, such as a suspended run's
    /// slot once the run is continued or over. Nothing is shown unless it fails; an empty slot stays empty. Ignored
    /// where saves are off, like [`TickCtx::save_to`](crate::TickCtx::save_to).
    pub fn delete_save(&mut self, slot: u32) {
        self.emit(DELETE, slot, 0);
    }
}

/// The parts of an older save that [`SaveGame::migrate`] may change.
#[derive(Clone, Debug, PartialEq)]
pub struct Migrating {
    pub state: Value,
    pub config: Value,
}

/// Why a save could not be written, read or loaded.
#[derive(thiserror::Error, Debug, Clone, PartialEq, Eq)]
pub enum SaveError {
    #[error(
        "save slot names are 1 to 40 lowercase letters, digits, `_` or `-`, not starting with `linterna-`"
    )]
    BadSlotName,
    #[error("there is no save in slot {0:?}")]
    NotFound(String),
    #[error("the save is damaged: {0}")]
    Corrupt(String),
    #[error("the file is not a Linterna save")]
    NotASave,
    #[error(
        "the save was made by a newer Linterna (save format {found}, this one reads up to {supported})"
    )]
    NewerFormat { found: u32, supported: u32 },
    #[error("the save is for game {found:?}, not {expected:?}")]
    WrongGame { expected: String, found: String },
    #[error(
        "the save was made by a newer version of the game (state version {found}, this one knows up to {current})"
    )]
    NewerState { found: u32, current: u32 },
    #[error("the save's state version {from} could not be upgraded: {message}")]
    Migration { from: u32, message: String },
    #[error("the game's state cannot be saved: {0}")]
    Unsaveable(String),
    #[error("the save's config is not valid: {0}")]
    Config(String),
    #[error("the save store failed: {0}")]
    Store(String),
    #[error("the save cannot be loaded here: {0}")]
    Refused(String),
    /// The save names content packs that are missing, changed or ordered differently (rules 16 and 17).
    #[error("the save needs content that is not loaded: {0}")]
    Content(Mismatch),
}

/// What a list of saves shows about one, without loading it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SaveInfo {
    pub slot: String,
    pub game_version: String,
    pub state_version: u32,
    pub tick: u32,
    pub saved_at_ms: u64,
    pub label: String,
}

/// One save document. Its state is JSON, or in a [`Draft`] the game's own.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SaveFile<S = Value> {
    pub format: String,
    pub format_version: u32,
    pub game: String,
    #[serde(default)]
    pub game_version: String,
    pub state_version: u32,
    pub saved_at_ms: u64,
    #[serde(default)]
    pub label: String,
    pub tick: u32,
    pub seed: u32,
    pub config: Value,
    pub hash: String,
    pub state: S,
    /// The launch context the saved session started with, without its profile or its list of saves (version 2;
    /// `None` for a session without one).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub launch: Option<LaunchContext>,
    /// The content packs the saved session ran with (version 3 only).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub content: Option<ContentManifest>,
}

/// What ends every save document: `,"checksum":"` and 16 hex digits of the checksum of the text before it (with
/// the closing brace), then `"}`.
const CHECKSUM_KEY: &str = ",\"checksum\":\"";

impl<S> SaveFile<S> {
    /// The document of a session whose state is written as `state`.
    fn around<G: SaveGame>(session: &Session<G>, saved_at_ms: u64, state: S) -> SaveFile<S> {
        let content = (!session.content().is_empty()).then(|| session.content().manifest());
        SaveFile {
            format: SAVE_FORMAT.into(),
            format_version: match content {
                Some(_) => SAVE_CONTENT_FORMAT_VERSION,
                None => SAVE_FORMAT_VERSION,
            },
            game: G::NAME.into(),
            game_version: G::GAME_VERSION.into(),
            state_version: G::STATE_VERSION,
            saved_at_ms,
            label: G::label(session.state()),
            tick: session.tick_index(),
            seed: session.seed(),
            config: session.config_json().clone(),
            hash: session.hash().to_hex(),
            state,
            launch: session.launch().map(|l| LaunchContext {
                profile: None,
                saves: Vec::new(),
                ..l.clone()
            }),
            content,
        }
    }
}

impl SaveFile {
    /// The save of `session` at its current tick. The state is read back and re-hashed first, so a state that
    /// would not load (one that does not survive serde unchanged) is refused here rather than when loading.
    pub fn of<G: SaveGame>(session: &Session<G>, saved_at_ms: u64) -> Result<SaveFile, SaveError> {
        G::prepare();
        let state = serde_json::to_value(session.state())
            .map_err(|e| SaveError::Unsaveable(e.to_string()))?;
        let hash = session.hash();
        let back = serde_json::from_value::<G::State>(state.clone())
            .map_err(|e| SaveError::Unsaveable(format!("it does not read back: {e}")))?;
        let mut h = crate::StateHasher::new();
        G::hash(&back, &mut h);
        if serde_json::to_value(&back).ok().as_ref() != Some(&state) || h.finish() != hash {
            return Err(SaveError::Unsaveable(
                "it reads back different (a skipped or lossy field?)".into(),
            ));
        }
        Ok(SaveFile::around(session, saved_at_ms, state))
    }

    /// Parses a save document, telling apart damaged text, other JSON and a newer envelope.
    pub fn from_json(text: &str) -> Result<SaveFile, SaveError> {
        let value: Value =
            serde_json::from_str(text).map_err(|e| SaveError::Corrupt(e.to_string()))?;
        if value.get("format").and_then(Value::as_str) != Some(SAVE_FORMAT) {
            return Err(SaveError::NotASave);
        }
        if let Some(v) = value.get("format_version").and_then(Value::as_u64)
            && v > u64::from(SAVE_CONTENT_FORMAT_VERSION)
        {
            return Err(SaveError::NewerFormat {
                found: u32::try_from(v).unwrap_or(u32::MAX),
                supported: SAVE_CONTENT_FORMAT_VERSION,
            });
        }
        // The document is read once more below, and a console has no room for it twice.
        drop(value);
        let Some((body, sum)) = split_sealed(text) else {
            return Err(SaveError::Corrupt("the checksum is missing".into()));
        };
        if checksum(&body) != sum {
            return Err(SaveError::Corrupt("the checksum does not match".into()));
        }
        let file: SaveFile =
            serde_json::from_str(&body).map_err(|e| SaveError::Corrupt(e.to_string()))?;
        if file.format_version < 2 && file.launch.is_some() {
            return Err(SaveError::Corrupt(format!(
                "format version {} has no launch context, but this save has one",
                file.format_version
            )));
        }
        let packs = file.content.as_ref().map(|c| c.packs.len());
        let content_format = file.format_version == SAVE_CONTENT_FORMAT_VERSION;
        if packs == Some(0) || content_format != packs.is_some() {
            return Err(SaveError::Corrupt(format!(
                "format version {} does not match its content",
                file.format_version
            )));
        }
        Ok(file)
    }

    /// The document as JSON text, ending with the checksum of the exact text before it.
    pub fn to_json(&self) -> String {
        seal(&serde_json::to_string(self).expect("a save file is plain JSON"))
    }

    /// The listing details of this save, as kept in `slot`.
    pub fn info(&self, slot: &str) -> SaveInfo {
        SaveInfo {
            slot: slot.into(),
            game_version: self.game_version.clone(),
            state_version: self.state_version,
            tick: self.tick,
            saved_at_ms: self.saved_at_ms,
            label: self.label.clone(),
        }
    }

    /// A session at the saved tick that plays on like the original run. Older state versions are upgraded with
    /// [`SaveGame::migrate`] first. The saved hash is not checked against the loaded state: the checksum already
    /// catches damage and saving proved the state reads back, while a field added later with `#[serde(default)]`
    /// changes the hash of a state that loads correctly.
    pub fn into_session<G: SaveGame>(self, snapshot_every: u32) -> Result<Session<G>, SaveError> {
        let first = self.content.as_ref().and_then(|c| c.packs.first());
        if let Some(first) = first.filter(|_| self.game == G::NAME) {
            return Err(SaveError::Content(Mismatch::Missing {
                id: first.id.clone(),
                version: first.version.clone(),
                hash: first.hash.clone(),
            }));
        }
        self.resume(ContentSet::empty(), snapshot_every)
    }

    /// [`SaveFile::into_session`] for a save with content, whose packs are resolved in `library` (rule 13).
    pub fn into_session_in<G: SaveGame>(
        self,
        library: &ContentLibrary,
        snapshot_every: u32,
    ) -> Result<Session<G>, SaveError> {
        let content = match &self.content {
            Some(manifest) => library
                .resolve(G::NAME, manifest, &Limits::DEFAULT)
                .map_err(SaveError::Content)?,
            None => ContentSet::empty(),
        };
        self.resume(content, snapshot_every)
    }

    fn resume<G: SaveGame>(
        self,
        content: ContentSet,
        snapshot_every: u32,
    ) -> Result<Session<G>, SaveError> {
        G::prepare();
        if self.game != G::NAME {
            return Err(SaveError::WrongGame {
                expected: G::NAME.into(),
                found: self.game,
            });
        }
        if self.state_version > G::STATE_VERSION {
            return Err(SaveError::NewerState {
                found: self.state_version,
                current: G::STATE_VERSION,
            });
        }
        let mut save = Migrating {
            state: self.state,
            config: self.config,
        };
        for from in self.state_version..G::STATE_VERSION {
            G::migrate(from, &mut save)
                .map_err(|message| SaveError::Migration { from, message })?;
        }
        let state = read_state::<G>(save.state)?;
        let launch = self.launch;
        Session::<G>::resume_in(
            save.config,
            self.seed,
            self.tick,
            state,
            launch,
            content,
            snapshot_every,
        )
        .map_err(|e| match e {
            SessionError::Config(e) => SaveError::Config(e),
            e => SaveError::Corrupt(e.to_string()),
        })
    }
}

fn read_state<G: SaveGame>(state: Value) -> Result<G::State, SaveError> {
    serde_json::from_value(state)
        .map_err(|e| SaveError::Corrupt(format!("the state does not load: {e}")))
}

/// `body`, a JSON object's text, ended with the checksum of the exact text before it, as every save ends.
pub fn seal(body: &str) -> String {
    let sum = checksum(body);
    let open = body.trim_end().strip_suffix('}').unwrap_or(body);
    format!("{open}{CHECKSUM_KEY}{sum}\"}}")
}

/// The checksum that ends a sealed document (see [`seal`]), if it is there and matches the text before it. It is
/// the document's content hash: equal for equal documents, and checked without parsing.
pub fn sealed_hash(text: &str) -> Option<&str> {
    let (body, sum) = split_sealed(text)?;
    (checksum(&body) == sum).then_some(sum)
}

/// The text before the checksum (with the closing brace put back) and the checksum, if the document ends with one.
fn split_sealed(text: &str) -> Option<(String, &str)> {
    let text = text.trim_end();
    let at = text
        .rfind(CHECKSUM_KEY)
        .filter(|&at| text.len() == at + CHECKSUM_KEY.len() + 18 && text.ends_with("\"}"))?;
    Some((
        format!("{}}}", &text[..at]),
        &text[at + CHECKSUM_KEY.len()..text.len() - 2],
    ))
}

/// The engine's 64-bit checksum of `text`, as 16 hex digits.
fn checksum(text: &str) -> String {
    let mut h = crate::StateHasher::new();
    h.write_u32(text.len() as u32);
    for chunk in text.as_bytes().chunks(4) {
        let mut word = [0; 4];
        word[..chunk.len()].copy_from_slice(chunk);
        h.write_u32(u32::from_le_bytes(word));
    }
    h.finish().to_hex()
}
