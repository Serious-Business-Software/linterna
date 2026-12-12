//! The only place game names appear: maps a name to the generic implementation for that game. A [`Catalog`] is the
//! same table as a value, so a game in its own repository can run the engine's CLI and MCP server
//! ([`crate::tool::main`]) with its own games; [`Catalog::builtin`] is the engine's.

use crate::game_cmd::{self, DefaultAudioBuilder, GameCommand};
use anyhow::bail;
use game::Game;
use game::replay::{GameDivergence, GameReplay, load_game_replay, verify};
use std::path::Path;

/// One registered game: its name, embedded default config and agent description, plus the generic functions the app
/// calls for it. Build one with [`game`].
#[derive(Clone, Copy)]
struct Registered {
    name: &'static str,
    config: &'static str,
    about: &'static str,
    /// Previews are listed by [`agent_registry_with_previews`] only.
    preview: bool,
    audio: Option<DefaultAudioBuilder>,
    run: fn(
        &str,
        GameCommand,
        Option<DefaultAudioBuilder>,
    ) -> anyhow::Result<Option<serde_json::Value>>,
    verify: fn(&GameReplay) -> anyhow::Result<Option<GameDivergence>>,
    agent: fn(&'static str, &'static str) -> agent::GameEntry,
}

/// Registers `G` with its embedded config and agent description, in the default agent catalog.
const fn game<G: Game + 'static>(config: &'static str, about: &'static str) -> Registered
where
    G::State: Send + 'static,
{
    Registered {
        name: G::NAME,
        config,
        about,
        preview: false,
        audio: None,
        run: game_cmd::execute_with_audio::<G>,
        verify: verify_as::<G>,
        agent: agent::entry::<G>,
    }
}

impl Registered {
    /// Lists the game only in the catalog with previews.
    const fn preview(self) -> Self {
        Registered {
            preview: true,
            ..self
        }
    }

    /// Gives `play` a default audio player.
    const fn audio(self, audio: DefaultAudioBuilder) -> Self {
        Registered {
            audio: Some(audio),
            ..self
        }
    }
}

fn verify_as<G: Game>(r: &GameReplay) -> anyhow::Result<Option<GameDivergence>> {
    Ok(verify::<G>(r)?)
}

/// Every game the app knows, in catalog order. Registering a game is one line here (and its Cargo dependency).
const GAMES: &[Registered] = &[
    #[cfg(feature = "fixtures")]
    game::<pong::Pong>(
        include_str!("../../pong/pong.json"),
        "Pong for two players; each paddle is a human or a bot",
    )
    .audio(pong_audio_player),
    #[cfg(feature = "fixtures")]
    game::<lantern::Lantern>(
        include_str!("../../lantern/lantern.json"),
        "Lantern: find the exit of a dark maze by lantern light; running is fast but noisy, and wanderers \
         follow noise (set /bot=true for a simple bot)",
    ),
    #[cfg(feature = "showcase")]
    game::<survival::SurvivalRun>(
        include_str!("../../survival/survival.json"),
        "Survival slice (WASD move, Shift run, E interact/barricade, Click attack, Z sleep/wake). Set /layout_overlay=true before capture.",
    )
    .preview()
    .audio(survival_audio_player),
    game::<crate::particles_preview::Particles>(
        include_str!("../particles.json"),
        "Particle fountains preview. Set /count to 1..6 before capture.",
    )
    .preview(),
    game::<physics::fixture::PhysicsFixture>(
        include_str!("../../physics/physics-fixture.json"),
        "Physics fixture preview: stack, joints, bullets or character scene. Set /scene, and pin the matching scripted backend fields.",
    )
    .preview(),
    #[cfg(feature = "fixtures")]
    game::<samples::dodge::Dodge>(
        include_str!("../../samples/dodge.json"),
        "Dodge sample: move with the axis and survive the chasers; Action restarts after being caught.",
    )
    .preview(),
    #[cfg(feature = "fixtures")]
    game::<samples::platformer::Platformer>(
        include_str!("../../samples/platformer.json"),
        "Platformer sample: run with the x axis, jump with Action, collect three coins.",
    )
    .preview(),
    #[cfg(feature = "fixtures")]
    game::<samples::popfall::Popfall>(
        include_str!("../../samples/popfall.json"),
        "Popfall sample: aim with the x axis, fire with Action, join three of a colour to pop them; Action restarts after the ceiling comes down.",
    )
    .preview(),
    #[cfg(feature = "showcase")]
    game::<warren::Warren>(
        include_str!("../../warren/warren.json"),
        "Warren: sneak through a cave with the axis, gather every gem, then reach the exit before a guard catches you; Action restarts after being caught.",
    )
    .preview(),
    #[cfg(feature = "showcase")]
    game::<wickwood::Wickwood>(
        include_str!("../../wickwood/wickwood.json"),
        "Wickwood: carry a lantern through six levels of dark wood and caves to relight their shrines. Run with the x axis, jump with Action (hold to jump higher), Start pauses. Set /skip_title=true and /start_level (0..5) to begin in a level.",
    )
    .preview()
    .audio(wickwood_audio_player),
    #[cfg(feature = "showcase")]
    game::<garland::Garland>(
        include_str!("../../garland/garland.json"),
        "Garland: an endless Christmas match-3 in a portrait frame. Tap a piece then a neighbour, or drag it, to swap; the arrows move a cursor and Action picks. Set /skip_title=true and /start_level to begin in a level, and /autoplay=true to let the bot play.",
    )
    .preview()
    .audio(garland_audio_player),
];

/// A table of games for the CLI and the MCP server: each with its embedded default config, its agent description,
/// whether it is a preview, and its default sounds for `play`.
#[derive(Clone)]
pub struct Catalog {
    games: Vec<Registered>,
    /// The games an app bundle's executable may be named after, and the names unknown-game errors list; every
    /// game when `None`.
    bundled: Option<&'static [&'static str]>,
}

impl Default for Catalog {
    fn default() -> Self {
        Catalog::new()
    }
}

impl Catalog {
    /// An empty catalog.
    pub fn new() -> Catalog {
        Catalog {
            games: Vec::new(),
            bundled: None,
        }
    }

    /// The engine's own games, [`registered_games`] in that order.
    pub fn builtin() -> Catalog {
        Catalog {
            games: GAMES.to_vec(),
            bundled: Some(games()),
        }
    }

    /// Adds `G` with its embedded default config and agent description, in the default agent catalog. A game
    /// already in the catalog under the same name is replaced.
    pub fn game<G: Game + 'static>(mut self, config: &'static str, about: &'static str) -> Catalog
    where
        G::State: Send + 'static,
    {
        self.games.retain(|g| g.name != G::NAME);
        self.games.push(game::<G>(config, about));
        self
    }

    /// Lists the game added last only in the catalog with previews.
    pub fn preview(mut self) -> Catalog {
        if let Some(last) = self.games.pop() {
            self.games.push(last.preview());
        }
        self
    }

    /// Gives the game added last a default audio player for `play`.
    pub fn audio(mut self, audio: DefaultAudioBuilder) -> Catalog {
        if let Some(last) = self.games.pop() {
            self.games.push(last.audio(audio));
        }
        self
    }

    fn find(&self, name: &str) -> Option<&Registered> {
        self.games.iter().find(|g| g.name == name)
    }

    fn unknown(&self, name: &str) -> anyhow::Error {
        let names = self.bundle_names().join(", ");
        anyhow::anyhow!("unknown game {name:?}; valid games: {names}")
    }

    /// The agent catalog: the default games, and the previews too when `previews`.
    pub fn agent_registry(&self, previews: bool) -> agent::Registry {
        agent::Registry {
            entries: self
                .games
                .iter()
                .filter(|g| previews || !g.preview)
                .map(|g| (g.agent)(g.config, g.about))
                .collect(),
        }
    }

    /// Every game's name, in catalog order.
    pub fn names(&self) -> Vec<&'static str> {
        self.games.iter().map(|g| g.name).collect()
    }

    /// The games an app bundle's executable may be named after.
    pub fn bundle_names(&self) -> Vec<&'static str> {
        self.bundled.map_or_else(|| self.names(), <[_]>::to_vec)
    }

    /// The embedded default config of a game.
    pub fn default_config(&self, name: &str) -> Option<&'static str> {
        self.find(name).map(|g| g.config)
    }

    /// Runs a command for the named game and returns what it printed as JSON (`None` for windowed play).
    pub fn run_command(
        &self,
        name: &str,
        cmd: GameCommand,
    ) -> anyhow::Result<Option<serde_json::Value>> {
        let g = self.find(name).ok_or_else(|| self.unknown(name))?;
        (g.run)(g.config, cmd, g.audio)
    }

    /// Runs a command for the named game and prints its JSON.
    pub fn dispatch(&self, name: &str, cmd: GameCommand) -> anyhow::Result<()> {
        if let Some(json) = self.run_command(name, cmd)? {
            println!("{json}");
        }
        Ok(())
    }

    /// Re-runs a replay for the game it names: `{"ok": true}` or `{"ok": false, "tick", "what"}`.
    pub fn verify_replay(&self, r: &GameReplay) -> anyhow::Result<serde_json::Value> {
        let g = self.find(&r.game).ok_or_else(|| self.unknown(&r.game))?;
        let found = (g.verify)(r)?;
        Ok(match found {
            None => serde_json::json!({"ok": true}),
            Some(d) => serde_json::json!({"ok": false, "tick": d.tick, "what": d.what}),
        })
    }

    /// The `game-verify` command: prints the result and fails (non-zero exit) on a divergence.
    pub fn verify_command(&self, path: &Path) -> anyhow::Result<()> {
        let text = std::fs::read_to_string(path)?;
        let result = self.verify_replay(&load_game_replay(&text)?)?;
        println!("{result}");
        if result["ok"] != true {
            bail!("replay diverged");
        }
        Ok(())
    }
}

/// The default catalog for agent sessions.
pub fn agent_registry() -> agent::Registry {
    Catalog::builtin().agent_registry(false)
}

/// The agent catalog with the in-development previews enabled.
pub fn agent_registry_with_previews() -> agent::Registry {
    Catalog::builtin().agent_registry(true)
}

/// Every registered game's name, in catalog order.
pub fn registered_games() -> Vec<&'static str> {
    Catalog::builtin().names()
}

/// The embedded default config of a registered game.
pub fn default_config(name: &str) -> Option<&'static str> {
    Catalog::builtin().default_config(name)
}

pub fn games() -> &'static [&'static str] {
    &["pong", "lantern", "survival", "particles"]
}

#[cfg(feature = "fixtures")]
/// Builds Pong's audio player from its embedded config and WAV assets (Pong owns them; see `pong::sounds`).
pub fn pong_audio_player<B: audio::AudioBackend>(
    backend: B,
) -> anyhow::Result<audio::AudioPlayer<B>> {
    pong::sounds::audio_player(backend)
}

#[cfg(feature = "showcase")]
/// Builds the survival slice's audio player from its embedded sounds (see `survival::sounds`).
pub fn survival_audio_player<B: audio::AudioBackend>(
    backend: B,
) -> anyhow::Result<audio::AudioPlayer<B>> {
    survival::sounds::sounds().player(backend)
}

#[cfg(feature = "showcase")]
/// Builds Wickwood's audio player from its embedded effects and music phrases (see `wickwood::sounds`).
pub fn wickwood_audio_player<B: audio::AudioBackend>(
    backend: B,
) -> anyhow::Result<audio::AudioPlayer<B>> {
    wickwood::sounds::sounds().player(backend)
}

#[cfg(feature = "showcase")]
/// Builds Garland's audio player from its embedded music and effects (see `garland::sounds`).
pub fn garland_audio_player<B: audio::AudioBackend>(
    backend: B,
) -> anyhow::Result<audio::AudioPlayer<B>> {
    garland::sounds::sounds().player(backend)
}

/// Runs a command for the named game and returns what it printed as JSON (`None` for windowed play).
pub fn run_command(name: &str, cmd: GameCommand) -> anyhow::Result<Option<serde_json::Value>> {
    Catalog::builtin().run_command(name, cmd)
}

pub fn dispatch(name: &str, cmd: GameCommand) -> anyhow::Result<()> {
    Catalog::builtin().dispatch(name, cmd)
}

/// Re-runs a replay for the game it names: `{"ok": true}` or `{"ok": false, "tick", "what"}`. Unknown games, wrong
/// versions and bad configs are errors, never panics.
pub fn verify_replay(r: &GameReplay) -> anyhow::Result<serde_json::Value> {
    Catalog::builtin().verify_replay(r)
}

/// The `game-verify` command: prints the result and fails (non-zero exit) on a divergence.
pub fn verify_command(path: &Path) -> anyhow::Result<()> {
    Catalog::builtin().verify_command(path)
}
