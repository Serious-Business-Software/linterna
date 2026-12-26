//! Games registered at run time, for a game that lives in its own repository: its `cdylib` calls [`register`] from
//! its `#[wasm_bindgen(start)]` function, and the page then calls `start(canvas, "<game>", ...)` as for a built-in
//! game. Every entry point that takes a game name (`start`, `restart_overrides`, `checkpoint_tick`,
//! `verify_game_replay`, `verify_game_save` and their browser forms) looks here after its built-in games.

use crate::services::{EntryServices, ServicesFn, SocialFn, StoreFn};
use audio::{AudioBackend, AudioPlayer};
use game::Game;
use std::sync::Mutex;

/// Builds a game's audio player on the browser's backend.
pub type SoundsFn = fn(Box<dyn AudioBackend>) -> anyhow::Result<AudioPlayer<Box<dyn AudioBackend>>>;

#[cfg(target_arch = "wasm32")]
pub(crate) type RunFn = crate::player::RunFn;

/// One browser game: its name, default config, checkpoint tick, optional sounds and bindings, and the functions the
/// player needs for it, made for its type by [`GameEntry::new`] or [`GameEntry::shell`].
#[derive(Clone, Copy)]
pub struct GameEntry {
    pub(crate) name: &'static str,
    pub(crate) config: &'static str,
    pub(crate) checkpoint: u32,
    pub(crate) sounds: Option<SoundsFn>,
    /// Whether the game has clips, whose sound needs a player even when the game has no sounds.
    videos: fn() -> bool,
    pub(crate) ui_theme: Option<fn() -> ui::Theme>,
    pub(crate) ui_strings: Option<fn() -> locale::Catalog>,
    pub(crate) announcements: Option<fn() -> Vec<ui::a11y::AnnouncementSpec>>,
    pub(crate) bindings: Option<&'static str>,
    pub(crate) shell_bindings: bool,
    pub(crate) unattended: bool,
    pub(crate) services: EntryServices,
    #[cfg(target_arch = "wasm32")]
    pub(crate) run: RunFn,
    pub(crate) validate_restart: fn(&str, &[String]) -> Result<(), String>,
    pub(crate) replay_hash: fn(&str) -> Result<String, String>,
    pub(crate) save_hash: fn(&str) -> Result<String, String>,
    pub(crate) open_moment: OpenMomentFn,
    pub(crate) entry_named: fn(&str) -> Result<u32, String>,
}

/// Opens a moment link (with the fetched file's text for a `file` link) for one game type.
pub(crate) type OpenMomentFn =
    fn(&str, Option<&str>) -> Result<crate::moment::MomentReport, String>;

impl GameEntry {
    /// `G` played as is, under `name`, with `config` as its default config: no sounds, the default bindings, and the
    /// checkpoint at [`CHECKPOINT_TICK`](crate::CHECKPOINT_TICK).
    pub fn new<G: Game + 'static>(name: &'static str, config: &'static str) -> GameEntry {
        GameEntry {
            name,
            config,
            checkpoint: crate::CHECKPOINT_TICK,
            sounds: None,
            videos: || !G::videos().is_empty(),
            ui_theme: None,
            ui_strings: None,
            announcements: None,
            bindings: None,
            shell_bindings: false,
            unattended: false,
            services: EntryServices::default(),
            #[cfg(target_arch = "wasm32")]
            run: crate::player::run::<G>,
            validate_restart: crate::validate_restart::<G>,
            replay_hash: crate::replay_hash::<G>,
            save_hash: crate::shell_save_hash::<G>,
            open_moment: crate::moment::moment_report::<G>,
            entry_named: game::launch::entry_named::<G>,
        }
    }

    /// [`GameEntry::new`] for a game with saves: `TickCtx::save_to` and `TickCtx::load_from` and the quick-save
    /// keys (F5 and F8, unless `SaveGame::QUICK_SAVE_KEYS` is off or the game binds them) keep its slots in the
    /// page's `localStorage`, one entry per slot ([`crate::saves::save_key`]), as the desktop window keeps them in
    /// files.
    pub fn with_saves<G: game::save::SaveGame + 'static>(
        name: &'static str,
        config: &'static str,
    ) -> GameEntry {
        GameEntry {
            #[cfg(target_arch = "wasm32")]
            run: crate::player::run_saving::<G>,
            ..GameEntry::new::<G>(name, config)
        }
    }

    /// `G` played inside a [`Shell`](game::Shell) (title, pause and saves) with the shell's bindings, as the
    /// game with a title and saves is: replays verify as `G` and saves load as `Shell<G>`.
    pub fn shell<G: Game + 'static>(name: &'static str, config: &'static str) -> GameEntry {
        GameEntry {
            shell_bindings: true,
            #[cfg(target_arch = "wasm32")]
            run: crate::player::run::<game::Shell<G>>,
            validate_restart: crate::validate_restart::<game::Shell<G>>,
            open_moment: crate::moment::moment_report::<game::Shell<G>>,
            entry_named: game::launch::entry_named::<game::Shell<G>>,
            ..GameEntry::new::<G>(name, config)
        }
    }

    /// Whether the page needs an audio player: for the game's sounds or its clips'.
    pub(crate) fn has_audio(&self) -> bool {
        self.sounds.is_some() || (self.videos)()
    }

    /// The tick whose state hash the page checks against the desktop value.
    pub fn checkpoint(self, tick: u32) -> GameEntry {
        GameEntry {
            checkpoint: tick,
            ..self
        }
    }

    /// The game's sounds: `|b| my_game::sounds::sounds().player(b)`.
    pub fn sounds(self, sounds: SoundsFn) -> GameEntry {
        GameEntry {
            sounds: Some(sounds),
            ..self
        }
    }

    /// Draws the game's widgets with the theme `theme` builds (colours, text sizes, atlas and font), as
    /// `linterna::play(..).ui_theme(..)` does on the desktop.
    pub fn ui_theme(self, theme: fn() -> ui::Theme) -> GameEntry {
        GameEntry {
            ui_theme: Some(theme),
            ..self
        }
    }

    /// The game's localized string catalog builder for UI and announcements.
    pub fn ui_strings(self, catalog: fn() -> locale::Catalog) -> GameEntry {
        GameEntry {
            ui_strings: Some(catalog),
            ..self
        }
    }

    /// Host-side announcement rules overriding or extending `G::announcements()`.
    pub fn announcements(self, rules: fn() -> Vec<ui::a11y::AnnouncementSpec>) -> GameEntry {
        GameEntry {
            announcements: Some(rules),
            ..self
        }
    }

    /// The game's own bindings, as `ActionMap` JSON, set before it starts.
    pub fn bindings(self, json: &'static str) -> GameEntry {
        GameEntry {
            bindings: Some(json),
            ..self
        }
    }

    /// Sells [`Game::products`] through the store `store` makes, such as [`pretend`](crate::services::pretend). What
    /// the player bought is kept in the page's `localStorage`, beside the game's saves.
    pub fn store(mut self, store: StoreFn) -> GameEntry {
        self.services.store = Some(store);
        self
    }

    /// Sends the scores and achievements of a game that sets [`Game::SOCIAL`] to the platform `social` makes. What was
    /// not sent yet is kept in the page's `localStorage`.
    pub fn social(mut self, social: SocialFn) -> GameEntry {
        self.services.social = Some(social);
        self
    }

    /// The game's other integrations, made when the page starts it: each gets the game's `ctx.ask(..)` requests and
    /// answers in `Inputs::signal`.
    pub fn services(mut self, services: ServicesFn) -> GameEntry {
        self.services.services = Some(services);
        self
    }

    /// Runs whether or not the canvas has focus, as a demo to watch does.
    pub fn unattended(self) -> GameEntry {
        GameEntry {
            unattended: true,
            ..self
        }
    }

    pub fn name(&self) -> &'static str {
        self.name
    }

    pub fn config(&self) -> &'static str {
        self.config
    }

    /// The game's own bindings JSON, if it has any.
    pub fn own_bindings(&self) -> Option<&'static str> {
        self.bindings
    }

    /// Whether the game runs in a shell and takes the shell's bindings.
    pub fn uses_shell_bindings(&self) -> bool {
        self.shell_bindings
    }

    /// Whether the game runs without focus.
    pub fn is_unattended(&self) -> bool {
        self.unattended
    }

    /// The game's UI theme builder, if provided.
    pub fn own_ui_theme(&self) -> Option<fn() -> ui::Theme> {
        self.ui_theme
    }

    /// How the game's store and other services are made.
    pub fn own_services(&self) -> EntryServices {
        self.services
    }

    /// The game's UI string catalog builder, if provided.
    pub fn own_ui_strings(&self) -> Option<fn() -> locale::Catalog> {
        self.ui_strings
    }

    /// The game's host-side announcement rule builder, if provided.
    pub fn own_announcements(&self) -> Option<fn() -> Vec<ui::a11y::AnnouncementSpec>> {
        self.announcements
    }
}

static REGISTERED: Mutex<Vec<GameEntry>> = Mutex::new(Vec::new());

/// Adds `entry`, replacing any registered game of the same name. A built-in game of that name still wins.
pub fn register(entry: GameEntry) {
    let mut games = REGISTERED.lock().unwrap_or_else(|e| e.into_inner());
    games.retain(|g| g.name != entry.name);
    games.push(entry);
    crate::playing::say(crate::playing::LOADED);
}

/// The entry of the built-in game called `name`, for one that needs nothing but its entry: the garden, which sells
/// through the pretend store.
pub fn built_in(name: &str) -> Option<GameEntry> {
    #[cfg(feature = "garden")]
    if name == "garden" {
        use samples::garden::Garden;
        let garden = GameEntry::new::<Garden>("garden", "{}");
        return Some(garden.store(crate::services::pretend::<Garden>));
    }
    #[cfg(feature = "video_demo")]
    if name == "video_demo" {
        use samples::video_demo::VideoDemo;
        let default = include_str!("../../samples/video_demo.json");
        let demo = GameEntry::new::<VideoDemo>("video_demo", default);
        // No sounds of its own, but its clips have sound.
        return Some(demo.sounds(|b| Ok(AudioPlayer::new(b, Default::default()))));
    }
    let _ = name;
    None
}

/// The game called `name` that plays from its entry: a built-in one, or else the registered one.
pub(crate) fn registered(name: &str) -> Option<GameEntry> {
    if let Some(entry) = built_in(name) {
        return Some(entry);
    }
    let games = REGISTERED.lock().unwrap_or_else(|e| e.into_inner());
    games.iter().find(|g| g.name == name).copied()
}

/// Every game `start` can play: the built-in ones, then the registered ones in registration order.
pub fn game_names() -> Vec<&'static str> {
    let games = REGISTERED.lock().unwrap_or_else(|e| e.into_inner());
    let mut names = crate::GAMES.to_vec();
    names.extend(games.iter().map(|g| g.name));
    names
}

/// The registered game's audio player on `backend`; `None` when no such game is registered or it has neither sounds
/// nor videos.
pub fn registered_audio_player(
    name: &str,
    backend: Box<dyn AudioBackend>,
) -> Option<anyhow::Result<AudioPlayer<Box<dyn AudioBackend>>>> {
    let entry = registered(name)?;
    match entry.sounds {
        Some(sounds) => Some(sounds(backend)),
        None => entry
            .has_audio()
            .then(|| Ok(AudioPlayer::new(backend, Default::default()))),
    }
}

pub(crate) fn unknown(name: &str) -> String {
    format!(
        "unknown game {name:?}; valid games: {}",
        game_names().join(", ")
    )
}
