//! The only place game names appear: maps a name to the generic implementation for that game.

use crate::game_cmd::{self, GameCommand};

pub fn games() -> &'static [&'static str] {
    &["pong"]
}

fn unknown(name: &str) -> anyhow::Error {
    anyhow::anyhow!("unknown game {name:?}; valid games: {}", games().join(", "))
}

/// Runs a command for the named game and returns what it printed as JSON (`None` for windowed play).
pub fn run_command(name: &str, cmd: GameCommand) -> anyhow::Result<Option<serde_json::Value>> {
    match name {
        "pong" => game_cmd::execute::<pong::Pong>(include_str!("../../pong/pong.json"), cmd),
        other => Err(unknown(other)),
    }
}

pub fn dispatch(name: &str, cmd: GameCommand) -> anyhow::Result<()> {
    if let Some(json) = run_command(name, cmd)? {
        println!("{json}");
    }
    Ok(())
}
