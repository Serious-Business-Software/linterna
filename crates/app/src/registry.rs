//! The only place game names appear: maps a name to the generic implementation for that game.

use crate::game_cmd::{self, GameCommand};
use anyhow::bail;
use game::replay::{GameReplay, load_game_replay, verify};
use std::path::Path;

/// Every game, as the agent engine sees it.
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

pub fn games() -> &'static [&'static str] {
    &["pong", "lantern"]
}

fn unknown(name: &str) -> anyhow::Error {
    anyhow::anyhow!("unknown game {name:?}; valid games: {}", games().join(", "))
}

/// Builds Pong's audio player from its embedded config and WAV assets.
pub fn pong_audio_player<B: audio::AudioBackend>(
    backend: B,
) -> anyhow::Result<audio::AudioPlayer<B>> {
    let cfg = audio::AudioConfig::from_json(include_str!("../../pong/audio.json"))?;
    let mut player = audio::AudioPlayer::new(backend, cfg);
    player.load_sound_bytes(
        "paddle_hit",
        include_bytes!("../../pong/assets/paddle_hit.wav"),
    )?;
    player.load_sound_bytes("score", include_bytes!("../../pong/assets/score.wav"))?;
    player.load_sound_bytes("win", include_bytes!("../../pong/assets/win.wav"))?;
    player.start_configured_music();
    Ok(player)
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
