//! Loading a game's config with `--set` overrides and opening a session on it, shared by the `linterna` tool and the
//! web player.

use anyhow::Context;
use game::overrides::apply_overrides;
use game::session::Session;
use game::{Game, Inputs};
use std::path::PathBuf;

/// Default snapshot interval for runtime sessions.
pub const SNAPSHOT_EVERY: u32 = 600;

#[derive(Clone, Debug)]
pub struct Common {
    pub config: Option<PathBuf>,
    pub sets: Vec<String>,
    pub seed: u32,
}

/// No config file, no overrides, seed 1 (the same defaults as the command line).
impl Default for Common {
    fn default() -> Common {
        Common {
            config: None,
            sets: Vec::new(),
            seed: 1,
        }
    }
}

/// The config JSON: the file or the built-in default, with each `--set` applied and checked against the game's
/// config type as it goes, so a wrong type is reported against the pointer that caused it.
///
/// The base config is validated first, before any override. A type error in the base config is reported as serde
/// words it (`invalid type: ..., expected u32`) without the field name, because serde_json does not say which field;
/// errors raised by the game's own validation (`Game::init`) do name the field.
pub fn load_config<G: Game>(
    default_json: &str,
    common: &Common,
) -> anyhow::Result<serde_json::Value> {
    let text = match &common.config {
        Some(p) => {
            std::fs::read_to_string(p).with_context(|| format!("reading {}", p.display()))?
        }
        None => default_json.to_string(),
    };
    let mut config: serde_json::Value =
        serde_json::from_str(&text).context("the config is not valid JSON")?;
    serde_json::from_value::<G::Config>(config.clone())
        .context("the config does not match the game's schema")?;
    for set in &common.sets {
        apply_overrides(&mut config, std::slice::from_ref(set))?;
        serde_json::from_value::<G::Config>(config.clone())
            .map_err(|e| anyhow::anyhow!("--set {set}: {e}"))?;
    }
    Ok(config)
}

/// A session advanced `ticks` ticks with neutral inputs (bots play themselves; humans stand still).
pub fn session_at<G: Game>(
    default_json: &str,
    common: &Common,
    ticks: u32,
) -> anyhow::Result<Session<G>> {
    let config = load_config::<G>(default_json, common)?;
    let mut session = Session::<G>::from_json(config, common.seed, SNAPSHOT_EVERY)?;
    for _ in 0..ticks {
        session.step(&Inputs::default());
    }
    Ok(session)
}
