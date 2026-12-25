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

/// `config` with every default of `G` filled in, as `G::Config` writes it. `None` when it is not a config of `G`.
pub fn complete_config<G: Game>(config: &serde_json::Value) -> Option<serde_json::Value> {
    let config = serde_json::from_value::<G::Config>(config.clone()).ok()?;
    serde_json::to_value(config).ok()
}

/// Whether `a` and `b` are the same config once completed with `G`'s defaults, so that spelling and left out fields
/// do not count. `false` when either is not a config of `G`.
pub fn same_config<G: Game>(a: &serde_json::Value, b: &serde_json::Value) -> bool {
    complete_config::<G>(a).is_some_and(|a| Some(a) == complete_config::<G>(b))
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

/// Watches a game's config file while it plays, so a designer can tune it live (F-88). Each poll that finds a
/// newer file reloads it (with the same `--set` overrides) into a fresh session on the same seed; a file that no
/// longer loads is reported and the running session is kept.
#[derive(Clone, Debug)]
pub struct ConfigWatch {
    default_json: String,
    common: Common,
    stamp: Option<std::time::SystemTime>,
}

impl ConfigWatch {
    /// Watches `common.config` (no file means nothing ever changes), starting from its current version.
    pub fn new(default_json: &str, common: Common) -> ConfigWatch {
        let stamp = modified(&common);
        ConfigWatch {
            default_json: default_json.to_string(),
            common,
            stamp,
        }
    }

    /// The file watched, if there is one.
    pub fn path(&self) -> Option<&std::path::Path> {
        self.common.config.as_deref()
    }

    /// `None` while the file is unchanged; otherwise the reloaded session, or why the new file does not load.
    pub fn poll<G: Game>(&mut self) -> Option<anyhow::Result<Session<G>>> {
        self.changed()?;
        Some(session_at::<G>(&self.default_json, &self.common, 0))
    }

    /// `None` while the file is unchanged; otherwise the reloaded config, checked against `G`'s schema, for
    /// `LiveSession::replace_config` (E4 rule 17).
    pub fn poll_config<G: Game>(&mut self) -> Option<anyhow::Result<serde_json::Value>> {
        self.changed()?;
        Some(load_config::<G>(&self.default_json, &self.common))
    }

    /// [`ConfigWatch::poll_config`], which also takes a file as unchanged when its config, once completed, equals the
    /// `live` one ([`same_config`]): there is nothing to restart for.
    pub fn poll_new_config<G: Game>(
        &mut self,
        live: &serde_json::Value,
    ) -> Option<anyhow::Result<serde_json::Value>> {
        self.poll_config::<G>()
            .filter(|new| !new.as_ref().is_ok_and(|new| same_config::<G>(new, live)))
    }

    /// `None` while the file is unchanged; otherwise its text, or why it does not read, for a tool that is open.
    pub fn changed_text(&mut self) -> Option<Result<String, String>> {
        self.changed()?;
        let path = self.common.config.as_ref()?;
        Some(std::fs::read_to_string(path).map_err(|e| e.to_string()))
    }

    /// The game's own window wrote the file, which has this time since: that is no change to report.
    pub fn wrote(&mut self, stamp: std::time::SystemTime) {
        self.stamp = Some(stamp);
    }

    fn changed(&mut self) -> Option<()> {
        let stamp = modified(&self.common);
        if stamp.is_none() || stamp == self.stamp {
            return None;
        }
        self.stamp = stamp;
        Some(())
    }
}

fn modified(common: &Common) -> Option<std::time::SystemTime> {
    std::fs::metadata(common.config.as_ref()?)
        .ok()?
        .modified()
        .ok()
}
