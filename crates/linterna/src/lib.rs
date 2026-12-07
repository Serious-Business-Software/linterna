//! Linterna in one dependency.
//!
//! A game implements [`Game`](prelude::Game): a config, a state, and `init`, `tick`, `hash`, `draw` and
//! `view`. All state arithmetic uses fixed-point numbers ([`Fx`](prelude::Fx)) and all randomness comes
//! from [`TickCtx::rand`](prelude::TickCtx::rand), so the same config, seed and inputs always replay
//! the same way. [`run`] opens a window and plays it.
//!
//! The engine crates are re-exported whole for anything the prelude leaves out: [`fixed`], [`game`],
//! [`world`] (tile maps, paths, line of sight), [`physics`], [`scene`] (node trees and prefabs),
//! [`locale`] (string tables and plurals), [`nav`] (navigation meshes from tile maps, paths and steering),
//! [`ai`] (state machines, behaviour trees and utility scoring), and with the `window` feature [`runtime`].

#![forbid(unsafe_code)]

pub use ai;
pub use fixed;
pub use game;
pub use locale;
pub use nav;
pub use physics;
pub use scene;
pub use schemars;
pub use serde;
pub use world;

#[cfg(feature = "audio")]
pub use audio;
#[cfg(feature = "window")]
pub use runtime;

/// The names nearly every game uses.
pub mod prelude {
    pub use fixed::{Angle, Fx, StateHash, Vec2Fx, WorldPos};
    pub use game::session::Session;
    pub use game::{
        Camera, Color, ConfigError, DrawItem, DrawList, Event, Game, Inputs, PlayerInput, Space,
        StateHasher, TickCtx, View, buttons,
    };

    #[cfg(feature = "audio")]
    pub use crate::Sounds;
    #[cfg(feature = "window")]
    pub use crate::{play, run};
}

/// Starts `G` from `config` and `seed` and plays it in a window until Escape or the window closes.
/// The same as `linterna::play::<G>(config).seed(seed).run()`.
#[cfg(feature = "window")]
pub fn run<G: game::Game>(config: G::Config, seed: u32) -> anyhow::Result<()> {
    play::<G>(config).seed(seed).run()
}

/// Starts building a windowed game: `linterna::play::<G>(config).seed(7).sounds(sounds).run()`.
#[cfg(feature = "window")]
pub fn play<G: game::Game>(config: G::Config) -> Play<G> {
    Play {
        config,
        seed: 1,
        config_file: None,
        bug_reports: Some(runtime::bug_report::DEFAULT_DIR.into()),
        #[cfg(feature = "audio")]
        sounds: None,
    }
}

/// A game ready to play in a window. Made by [`play`].
#[cfg(feature = "window")]
pub struct Play<G: game::Game> {
    config: G::Config,
    seed: u32,
    config_file: Option<std::path::PathBuf>,
    bug_reports: Option<std::path::PathBuf>,
    #[cfg(feature = "audio")]
    sounds: Option<Sounds>,
}

#[cfg(feature = "window")]
impl<G: game::Game> Play<G> {
    /// The seed every `TickCtx::rand` draw derives from (1 by default).
    pub fn seed(mut self, seed: u32) -> Self {
        self.seed = seed;
        self
    }

    /// Keeps the config in this JSON file so it can be tuned while the game runs (F-89). The file is written
    /// from the config given to [`play`] if it does not exist yet; otherwise the file wins. Saving the file while
    /// the window is open restarts the game on the new values; a file that does not load is reported and play
    /// goes on.
    pub fn config_file(mut self, path: impl Into<std::path::PathBuf>) -> Self {
        self.config_file = Some(path.into());
        self
    }

    /// Where F9 saves a bug report (the run's replay, its state and a screenshot), or `None` to turn the key
    /// off. By default `bug-reports/` in the folder the game was started from (F-95).
    pub fn bug_reports(mut self, dir: Option<std::path::PathBuf>) -> Self {
        self.bug_reports = dir;
        self
    }

    /// The session `run` starts: from the config file when there is one (writing it first if missing), else
    /// from the config given to [`play`].
    pub fn session(&self) -> anyhow::Result<game::session::Session<G>> {
        use anyhow::Context as _;
        let snapshot_every = G::TICK_RATE.max(1);
        let Some(path) = &self.config_file else {
            let config = serde_json::to_value(&self.config)?;
            return Ok(game::session::Session::<G>::from_json(
                config,
                self.seed,
                snapshot_every,
            )?);
        };
        if !path.exists() {
            let text = serde_json::to_string_pretty(&self.config)? + "\n";
            std::fs::write(path, text).with_context(|| format!("writing {}", path.display()))?;
        }
        let config = runtime::config::load_config::<G>("{}", &self.common())?;
        Ok(game::session::Session::<G>::from_json(
            config,
            self.seed,
            snapshot_every,
        )?)
    }

    fn common(&self) -> runtime::config::Common {
        runtime::config::Common {
            config: self.config_file.clone(),
            sets: Vec::new(),
            seed: self.seed,
        }
    }

    /// Plays the events the game emits with `TickCtx::emit` as these sounds.
    #[cfg(feature = "audio")]
    pub fn sounds(mut self, sounds: Sounds) -> Self {
        self.sounds = Some(sounds);
        self
    }

    /// Opens the window and plays until Escape or the window closes. Sound uses the default output device,
    /// or plays silently when there is none.
    pub fn run(self) -> anyhow::Result<()> {
        let session = self.session()?;
        let watch_config = self
            .config_file
            .is_some()
            .then(|| runtime::config::ConfigWatch::new("{}", self.common()));
        let options = runtime::game_runner::PlayOptions {
            exit_after_frames: None,
            bindings: Default::default(),
            replay: None,
            watch_config,
            bug_reports: self.bug_reports.clone(),
            #[cfg(feature = "audio")]
            audio: match self.sounds {
                Some(sounds) => Some(sounds.player(audio::open_default_backend())?),
                None => None,
            },
        };
        runtime::game_runner::play_with(session, options)
    }
}

/// An audio config and the sound files it names, usually embedded with `include_str!` and `include_bytes!`.
/// The config's `events` map an event kind from `TickCtx::emit` to a sound, a bus and a volume.
#[cfg(feature = "audio")]
pub struct Sounds {
    config: String,
    files: Vec<(String, Vec<u8>)>,
}

#[cfg(feature = "audio")]
impl Sounds {
    /// Sounds from an audio config's JSON text.
    pub fn new(config_json: &str) -> Sounds {
        Sounds {
            config: config_json.to_string(),
            files: Vec::new(),
        }
    }

    /// Adds the WAV or Ogg Vorbis bytes for the sound the config calls `name`.
    pub fn file(mut self, name: &str, bytes: &[u8]) -> Sounds {
        self.files.push((name.to_string(), bytes.to_vec()));
        self
    }

    /// Checks the config, decodes every file and starts any configured music on `backend`.
    pub fn player<B: audio::AudioBackend>(
        &self,
        backend: B,
    ) -> anyhow::Result<audio::AudioPlayer<B>> {
        let config = audio::AudioConfig::from_json(&self.config)?;
        let mut player = audio::AudioPlayer::new(backend, config);
        for (name, bytes) in &self.files {
            player.load_sound_bytes(name, bytes)?;
        }
        player.start_configured_music();
        Ok(player)
    }
}
