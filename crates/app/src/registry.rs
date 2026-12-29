//! The only place game names appear: maps a name to the generic implementation for that game. A [`Catalog`] is the
//! same table as a value, so a game in its own repository can run the engine's CLI and MCP server
//! ([`crate::tool::main`]) with its own games; [`Catalog::builtin`] is the engine's.

use crate::cli::PlayArgs;
use crate::game_cmd::{self, DefaultAudioBuilder, GameCommand};
use anyhow::bail;
use game::Game;
use game::replay::{GameDivergence, GameReplay, load_game_replay, verify};
use game::save::SaveGame;
use goals::runner::GoalRunner;
use render::readback::RgbaImage;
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
    run: RunFn,
    verify: fn(&GameReplay) -> anyhow::Result<Option<GameDivergence>>,
    agent: fn(&'static str, &'static str) -> agent::GameEntry,
    /// The game's goal bots (design by goals).
    bots: &'static [GoalRunner],
    /// The game at tick 0 of a config and seed, captured, and its view (for heat maps over captures).
    still: StillFn,
}

/// Runs a catalog command with its optional audio setup and recording path.
type RunFn = fn(
    &str,
    GameCommand,
    Option<DefaultAudioBuilder>,
    Option<&Path>,
) -> anyhow::Result<Option<serde_json::Value>>;

/// Captures a game at tick 0 of a config and seed, at a size, and gives its view there.
type StillFn = fn(serde_json::Value, u32, [u32; 2]) -> anyhow::Result<(RgbaImage, game::View)>;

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
        run: game_cmd::execute_with_audio_and_recording::<G>,
        verify: verify_as::<G>,
        agent: agent::entry::<G>,
        bots: &[],
        still: crate::goals_overlay::still::<G>,
    }
}

/// Registers `G` with progress saves for ordinary live play.
const fn game_with_saves<G: SaveGame + 'static>(
    config: &'static str,
    about: &'static str,
) -> Registered
where
    G::State: Send + 'static,
{
    Registered {
        run: game_cmd::execute_with_progress_saves::<G>,
        ..game::<G>(config, about)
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

    /// Registers the game's goal bots, each made with `goals::runner::<G, B>`.
    #[cfg_attr(not(feature = "fixtures"), allow(dead_code))]
    const fn with_bots(self, bots: &'static [GoalRunner]) -> Self {
        Registered { bots, ..self }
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
    .audio(pong_audio_player)
    .with_bots(&[goals::runner::<pong::Pong, pong::goal_bot::PongTracker>(
        "pong-tracker",
        "follows the ball with its paddle (slot 0 is the left paddle, 1 the right; set that player to human)",
    )]),
    #[cfg(feature = "fixtures")]
    game::<lantern::Lantern>(
        include_str!("../../lantern/lantern.json"),
        "Lantern: find the exit of a dark maze by lantern light; running is fast but noisy, and wanderers \
         follow noise (set /bot=true for a simple bot)",
    )
    .with_bots(&[goals::runner::<lantern::Lantern, lantern::goal_bot::LanternPathfinder>(
        "lantern-pathfinder",
        "walks the shortest path to the exit and steps back from a visible wanderer (set /bot to false)",
    )]),
    game::<crate::particles_preview::Particles>(
        include_str!("../particles.json"),
        "Particle fountains preview. Set /count to 1..6 before capture.",
    )
    .preview(),
    game::<crate::particles_3d_preview::Particles3d>(
        include_str!("../particles_3d.json"),
        "3D particle presets preview: fire, smoke, sparks, magic, dust, an explosion, rain and snow. The x axis turns \
         the camera and Action sets off the explosion. Set /effect to one of them to see it from close by.",
    )
    .preview(),
    game::<physics::fixture::PhysicsFixture>(
        include_str!("../../physics/physics-fixture.json"),
        "Physics fixture preview: stack, joints, bullets or character scene. Set /scene, and pin the matching scripted backend fields.",
    )
    .preview(),
    #[cfg(feature = "fixtures")]
    game_with_saves::<samples::dig::Dig>(
        r#"{"chunks":512}"#,
        "Dig sample: explore the terrain and drill for ore. F5 and F8 save and load progress during live play.",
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
    game::<samples::skel_demo::SkelDemo>(
        include_str!("../../samples/skel_demo.json"),
        "Skeletal animation preview: a skeleton walks, reaches with IK and fires step events; the x axis turns it, \
         Action plays hurt, Secondary toggles the aim layer. State /hero/bones holds every bone.",
    )
    .preview(),
    #[cfg(feature = "fixtures")]
    game::<samples::tactics::Tactics>(
        include_str!("../../samples/tactics.json"),
        "Tactics sample: a turn-based skirmish showcasing the UI toolkit (unit bar, world-anchored action menu, \
         unit panel, confirm dialogs and bag inventory).",
    )
    .preview(),
    #[cfg(feature = "fixtures")]
    game::<samples::tactics_25d::Tactics25d>(
        include_str!("../../samples/tactics_25d.json"),
        "2.5D tactics sample: terraced citadel board, directional shadows, and billboard units.",
    )
    .preview(),
    #[cfg(feature = "fixtures")]
    game::<samples::arena_3d::Arena3d>(
        include_str!("../../samples/arena_3d.json"),
        "3D arena sample: two-room courtyard with scene3d doorway blocker, FPS look, and glowing bolts.",
    )
    .preview()
    .with_bots(&[goals::runner::<
        samples::arena_3d::Arena3d,
        samples::arena_3d::Arena3dPathBot,
    >(
        "arena3d-pathfinder",
        "navigates the multi-level 3D courtyard and reaches the exit",
    )]),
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
    pub fn game<G: Game + 'static>(self, config: &'static str, about: &'static str) -> Catalog
    where
        G::State: Send + 'static,
    {
        self.with_game(game::<G>(config, about))
    }

    /// Registers a game with progress saves in its device data folder during ordinary live CLI play.
    /// Like [`Catalog::game`], this replaces any existing registration under the same name.
    pub fn game_with_saves<G: SaveGame + 'static>(
        self,
        config: &'static str,
        about: &'static str,
    ) -> Catalog
    where
        G::State: Send + 'static,
    {
        self.with_game(game_with_saves::<G>(config, about))
    }

    fn with_game(mut self, registered: Registered) -> Catalog {
        self.games.retain(|game| game.name != registered.name);
        self.games.push(registered);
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

    /// Adds a goal bot to the game added last (rule 25). The runner must be for that game. Catalogs are built once per
    /// process, so the game's runners are kept in a leaked slice, as the built-in table keeps them in a static one.
    pub fn bot(mut self, runner: GoalRunner) -> anyhow::Result<Catalog> {
        let Some(last) = self.games.last_mut() else {
            bail!("no game to add bot {:?} to: add its game first", runner.bot);
        };
        if runner.game != last.name {
            bail!(
                "bot {:?} plays {:?}, not {:?}, the game added last",
                runner.bot,
                runner.game,
                last.name
            );
        }
        let mut bots = last.bots.to_vec();
        bots.push(runner);
        last.bots = Box::leak(bots.into_boxed_slice());
        Ok(self)
    }

    /// The goal bots of game `game`.
    pub fn goal_runners(&self, game: &str) -> &[GoalRunner] {
        self.find(game).map_or(&[], |g| g.bots)
    }

    /// Game `game` at tick 0 of `config` and `seed`, captured at `size`, and its view there.
    pub fn still(
        &self,
        game: &str,
        config: serde_json::Value,
        seed: u32,
        size: [u32; 2],
    ) -> anyhow::Result<(RgbaImage, game::View)> {
        let g = self.find(game).ok_or_else(|| self.unknown(game))?;
        (g.still)(config, seed, size)
    }

    /// The goal bot `bot` of game `game`.
    pub fn goal_runner(&self, game: &str, bot: &str) -> Option<GoalRunner> {
        let g = self.find(game)?;
        g.bots.iter().find(|b| b.bot == bot).copied()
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
                .map(|g| agent::GameEntry {
                    bots: g.bots.to_vec(),
                    ..(g.agent)(g.config, g.about)
                })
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
        self.run_command_with_recording(name, cmd, None)
    }

    /// Plays a catalog game with all the parsed options, including a replay output path.
    pub fn play(&self, mut args: PlayArgs) -> anyhow::Result<()> {
        let game = args.game.clone();
        let record = args.record.take();
        self.run_command_with_recording(&game, args.into(), record.as_deref())?;
        Ok(())
    }

    fn run_command_with_recording(
        &self,
        name: &str,
        cmd: GameCommand,
        record: Option<&Path>,
    ) -> anyhow::Result<Option<serde_json::Value>> {
        let g = self.find(name).ok_or_else(|| self.unknown(name))?;
        (g.run)(g.config, cmd, g.audio, record)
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
    &["pong", "lantern", "particles"]
}

#[cfg(feature = "fixtures")]
/// Builds Pong's audio player from its embedded config and WAV assets (Pong owns them; see `pong::sounds`).
pub fn pong_audio_player<B: audio::AudioBackend>(
    backend: B,
) -> anyhow::Result<audio::AudioPlayer<B>> {
    pong::sounds::audio_player(backend)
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
