//! The only place game names appear: maps a name to the generic implementation for that game.

use crate::game_cmd::{self, GameCommand};
use anyhow::bail;
use game::replay::{GameReplay, load_game_replay, verify};
use std::path::Path;

const SURVIVAL_CONFIG: &str = include_str!("../../survival/survival.json");
const PARTICLES_CONFIG: &str = include_str!("../particles.json");
const PHYSICS_FIXTURE_CONFIG: &str = include_str!("../../physics/physics-fixture.json");
const DODGE_CONFIG: &str = include_str!("../../samples/dodge.json");
const PLATFORMER_CONFIG: &str = include_str!("../../samples/platformer.json");
const POPFALL_CONFIG: &str = include_str!("../../samples/popfall.json");
const WARREN_CONFIG: &str = include_str!("../../warren/warren.json");
const WICKWOOD_CONFIG: &str = include_str!("../../wickwood/wickwood.json");

/// The default catalog for agent sessions.
pub fn agent_registry() -> agent::Registry {
    agent::Registry {
        entries: vec![
            agent::entry::<pong::Pong>(
                include_str!("../../pong/pong.json"),
                "Pong for two players; each paddle is a human or a bot",
            ),
            agent::entry::<lantern::Lantern>(
                include_str!("../../lantern/lantern.json"),
                "Lantern: find the exit of a dark maze by lantern light; running is fast but noisy, and wanderers \
                 follow noise (set /bot=true for a simple bot)",
            ),
        ],
    }
}

/// The agent catalog with the in-development map preview enabled.
pub fn agent_registry_with_previews() -> agent::Registry {
    let mut registry = agent_registry();
    registry.entries.push(agent::entry::<survival::SurvivalRun>(
        SURVIVAL_CONFIG,
        "Survival slice (WASD move, Shift run, E interact/barricade, Click attack, Z sleep/wake). Set /layout_overlay=true before capture.",
    ));
    registry
        .entries
        .push(agent::entry::<crate::particles_preview::Particles>(
            PARTICLES_CONFIG,
            "Particle fountains preview. Set /count to 1..6 before capture.",
        ));
    registry.entries.push(agent::entry::<physics::fixture::PhysicsFixture>(
        PHYSICS_FIXTURE_CONFIG,
        "Physics fixture preview: stack, joints, bullets or character scene. Set /scene, and pin the matching scripted backend fields.",
    ));
    registry.entries.push(agent::entry::<samples::dodge::Dodge>(
        DODGE_CONFIG,
        "Dodge sample: move with the axis and survive the chasers; Action restarts after being caught.",
    ));
    registry
        .entries
        .push(agent::entry::<samples::platformer::Platformer>(
            PLATFORMER_CONFIG,
            "Platformer sample: run with the x axis, jump with Action, collect three coins.",
        ));
    registry.entries.push(agent::entry::<samples::popfall::Popfall>(
        POPFALL_CONFIG,
        "Popfall sample: aim with the x axis, fire with Action, join three of a colour to pop them; Action restarts after the ceiling comes down.",
    ));
    registry.entries.push(agent::entry::<warren::Warren>(
        WARREN_CONFIG,
        "Warren: sneak through a cave with the axis, gather every gem, then reach the exit before a guard catches you; Action restarts after being caught.",
    ));
    registry.entries.push(agent::entry::<wickwood::Wickwood>(
        WICKWOOD_CONFIG,
        "Wickwood: carry a lantern through six levels of dark wood and caves to relight their shrines. Run with the x axis, jump with Action (hold to jump higher), Start pauses. Set /skip_title=true and /start_level (0..5) to begin in a level.",
    ));
    registry
}

pub fn games() -> &'static [&'static str] {
    &["pong", "lantern", "survival", "particles"]
}

fn unknown(name: &str) -> anyhow::Error {
    anyhow::anyhow!("unknown game {name:?}; valid games: {}", games().join(", "))
}

/// Builds Pong's audio player from its embedded config and WAV assets (Pong owns them; see `pong::sounds`).
pub fn pong_audio_player<B: audio::AudioBackend>(
    backend: B,
) -> anyhow::Result<audio::AudioPlayer<B>> {
    pong::sounds::audio_player(backend)
}

/// Builds the survival slice's audio player from its embedded sounds (see `survival::sounds`).
pub fn survival_audio_player<B: audio::AudioBackend>(
    backend: B,
) -> anyhow::Result<audio::AudioPlayer<B>> {
    survival::sounds::sounds().player(backend)
}

/// Builds Wickwood's audio player from its embedded effects and music phrases (see `wickwood::sounds`).
pub fn wickwood_audio_player<B: audio::AudioBackend>(
    backend: B,
) -> anyhow::Result<audio::AudioPlayer<B>> {
    wickwood::sounds::sounds().player(backend)
}

/// Runs a command for the named game and returns what it printed as JSON (`None` for windowed play).
pub fn run_command(name: &str, cmd: GameCommand) -> anyhow::Result<Option<serde_json::Value>> {
    match name {
        "pong" => game_cmd::execute_with_audio::<pong::Pong>(
            include_str!("../../pong/pong.json"),
            cmd,
            Some(pong_audio_player),
        ),
        "lantern" => {
            game_cmd::execute::<lantern::Lantern>(include_str!("../../lantern/lantern.json"), cmd)
        }
        "survival" => game_cmd::execute_with_audio::<survival::SurvivalRun>(
            SURVIVAL_CONFIG,
            cmd,
            Some(survival_audio_player),
        ),
        "particles" => {
            game_cmd::execute::<crate::particles_preview::Particles>(PARTICLES_CONFIG, cmd)
        }
        "physics-fixture" => {
            game_cmd::execute::<physics::fixture::PhysicsFixture>(PHYSICS_FIXTURE_CONFIG, cmd)
        }
        "dodge" => game_cmd::execute::<samples::dodge::Dodge>(DODGE_CONFIG, cmd),
        "platformer" => {
            game_cmd::execute::<samples::platformer::Platformer>(PLATFORMER_CONFIG, cmd)
        }
        "popfall" => game_cmd::execute::<samples::popfall::Popfall>(POPFALL_CONFIG, cmd),
        "warren" => game_cmd::execute::<warren::Warren>(WARREN_CONFIG, cmd),
        "wickwood" => game_cmd::execute_with_audio::<wickwood::Wickwood>(
            WICKWOOD_CONFIG,
            cmd,
            Some(wickwood_audio_player),
        ),
        other => Err(unknown(other)),
    }
}

pub fn dispatch(name: &str, cmd: GameCommand) -> anyhow::Result<()> {
    if let Some(json) = run_command(name, cmd)? {
        println!("{json}");
    }
    Ok(())
}

/// Re-runs a replay for the game it names: `{"ok": true}` or `{"ok": false, "tick", "what"}`. Unknown games, wrong
/// versions and bad configs are errors, never panics.
pub fn verify_replay(r: &GameReplay) -> anyhow::Result<serde_json::Value> {
    let found = match r.game.as_str() {
        "pong" => verify::<pong::Pong>(r)?,
        "lantern" => verify::<lantern::Lantern>(r)?,
        "survival" => verify::<survival::SurvivalRun>(r)?,
        "particles" => verify::<crate::particles_preview::Particles>(r)?,
        "physics-fixture" => verify::<physics::fixture::PhysicsFixture>(r)?,
        "dodge" => verify::<samples::dodge::Dodge>(r)?,
        "platformer" => verify::<samples::platformer::Platformer>(r)?,
        "popfall" => verify::<samples::popfall::Popfall>(r)?,
        "warren" => verify::<warren::Warren>(r)?,
        "wickwood" => verify::<wickwood::Wickwood>(r)?,
        other => return Err(unknown(other)),
    };
    Ok(match found {
        None => serde_json::json!({"ok": true}),
        Some(d) => serde_json::json!({"ok": false, "tick": d.tick, "what": d.what}),
    })
}

/// The `game-verify` command: prints the result and fails (non-zero exit) on a divergence.
pub fn verify_command(path: &Path) -> anyhow::Result<()> {
    let text = std::fs::read_to_string(path)?;
    let result = verify_replay(&load_game_replay(&text)?)?;
    println!("{result}");
    if result["ok"] != true {
        bail!("replay diverged");
    }
    Ok(())
}
