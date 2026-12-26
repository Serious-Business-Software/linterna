//! Bug report bundles (BR-1): everything a report needs to be re-run, checked and turned into a regression test.
//!
//! A tick here is a state index, as [`Session::tick_index`] counts: tick N is the state after N ticks.

use crate::Game;
use crate::prelude::*;
use crate::query::{Condition, QueryError};
use crate::replay::GameReplay;
use crate::session::{Session, SessionError};
use content::ContentLibrary;
use fixed::StateHash;
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// The bundle format's version; any other is refused.
pub const BUNDLE_VERSION: u32 = 1;
/// The bundle's file name in a report folder.
pub const BUNDLE_FILE: &str = "bundle.json";

/// The file a report folder holds instead of [`BUNDLE_FILE`] when no bundle could be written, saying why.
pub const NO_BUNDLE_FILE: &str = "no-bundle.txt";
/// The engine version written into new bundles.
pub const ENGINE_VERSION: &str = env!("CARGO_PKG_VERSION");

/// A bug report: the run's replay from tick 0, the tick the report was taken at and the state hash there.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BugBundle {
    pub version: u32,
    /// `Game::NAME`; equal to `replay.game`.
    pub game: String,
    /// `Game::VERSION` of the build that wrote the report.
    pub game_version: String,
    /// [`ENGINE_VERSION`] of the build that wrote the report.
    pub engine_version: String,
    /// The tick the report was taken at, at most the replay's input count.
    pub tick: u32,
    /// The state hash at `tick`, 16 hex digits.
    pub hash: String,
    /// What the person filing the report said, if anything.
    #[serde(default)]
    pub note: Option<String>,
    pub replay: GameReplay,
}

impl BugBundle {
    /// The bundle for `session` at its current tick. A session resumed from a save has no replay from tick 0 and
    /// is refused with `SessionError::Resumed`.
    pub fn of<G: Game>(
        session: &Session<G>,
        note: Option<String>,
    ) -> Result<BugBundle, SessionError> {
        if let Some(at) = session.edited_at().filter(|&at| at <= session.tick_index()) {
            return Err(SessionError::Parse(format!(
                "the state was edited at tick {at}, so its replay cannot reach the reported state"
            )));
        }
        let mut replay = session.try_record()?;
        let tick = session.tick_index();
        let kept = tick as usize;
        replay.inputs.truncate(kept);
        replay.hashes.truncate(kept);
        replay.events.truncate(kept);
        replay.event_positions.retain(|t, _| *t < tick);
        replay.event_positions_3d.retain(|t, _| *t < tick);
        Ok(BugBundle {
            version: BUNDLE_VERSION,
            game: G::NAME.to_string(),
            game_version: G::VERSION.to_string(),
            engine_version: ENGINE_VERSION.to_string(),
            tick,
            hash: session.hash().to_hex(),
            note,
            replay,
        })
    }

    /// A bundle for a plain replay, reported at its last tick with its last recorded hash; the versions are
    /// unknown (empty). This lets a replay saved before bundles existed, or by an agent, become a test too.
    pub fn from_replay(
        replay: GameReplay,
        note: Option<String>,
    ) -> Result<BugBundle, SessionError> {
        let Some(hash) = replay.hashes.last().cloned() else {
            return Err(SessionError::Parse(
                "a replay with no ticks has no hash to check".to_string(),
            ));
        };
        let bundle = BugBundle {
            version: BUNDLE_VERSION,
            game: replay.game.clone(),
            game_version: String::new(),
            engine_version: String::new(),
            tick: u32::try_from(replay.inputs.len()).unwrap_or(u32::MAX),
            hash,
            note,
            replay,
        };
        bundle.check()?;
        Ok(bundle)
    }

    /// Reads a bundle, or a plain replay as [`BugBundle::from_replay`] makes one (a JSON object with no `replay`
    /// field is read as a replay).
    pub fn read(text: &str) -> Result<BugBundle, SessionError> {
        let value: Value =
            serde_json::from_str(text).map_err(|e| SessionError::Parse(e.to_string()))?;
        if value.get("replay").is_some() {
            return BugBundle::from_json(text);
        }
        let replay = crate::replay::load_game_replay(text)?;
        BugBundle::from_replay(replay, None)
    }

    /// The report file in a report folder: `bundle.json`, or `replay.json` for a report written before bundles. A
    /// folder whose report was written without a bundle ([`NO_BUNDLE_FILE`] says why) is refused with that reason,
    /// since its replay does not reach the state it reports.
    #[cfg(feature = "std")]
    pub fn file_in(folder: &std::path::Path) -> Result<std::path::PathBuf, SessionError> {
        let bundle = folder.join(BUNDLE_FILE);
        if bundle.exists() {
            return Ok(bundle);
        }
        let marker = folder.join(NO_BUNDLE_FILE);
        let Ok(meta) = std::fs::symlink_metadata(&marker) else {
            return Ok(folder.join("replay.json"));
        };
        let why = match meta
            .is_file()
            .then(|| marker_reason(&marker, &meta))
            .flatten()
        {
            Some(reason) => format!(": {reason}"),
            None => format!(" (see its {NO_BUNDLE_FILE})"),
        };
        Err(SessionError::Parse(format!(
            "{} has no bundle, so it cannot be reproduced{why}",
            folder.display()
        )))
    }

    /// Reads a bundle and checks it with [`BugBundle::check`].
    pub fn from_json(text: &str) -> Result<BugBundle, SessionError> {
        let bundle: BugBundle =
            serde_json::from_str(text).map_err(|e| SessionError::Parse(e.to_string()))?;
        bundle.check()?;
        Ok(bundle)
    }

    /// The bundle as pretty JSON with a final newline, the form written to disk.
    pub fn to_json(&self) -> String {
        let mut text = serde_json::to_string_pretty(self).unwrap_or_default();
        text.push('\n');
        text
    }

    /// The bundle as JSON on one line, the smaller form a report folder holds.
    pub fn to_compact_json(&self) -> String {
        let mut text = serde_json::to_string(self).unwrap_or_default();
        text.push('\n');
        text
    }

    /// Refuses another version, a game that differs from the replay's, a tick past the replay's end, a hash that
    /// is not 16 hex digits and a replay whose inputs and hashes differ in length.
    pub fn check(&self) -> Result<(), SessionError> {
        let parse = |m: String| Err(SessionError::Parse(m));
        if self.version != BUNDLE_VERSION {
            return Err(SessionError::Version(self.version));
        }
        if self.game != self.replay.game {
            return parse(format!(
                "the bundle is for game {:?} but its replay is for {:?}",
                self.game, self.replay.game
            ));
        }
        if self.tick as usize > self.replay.inputs.len() {
            return parse(format!(
                "report tick {} is past the replay's last tick {}",
                self.tick,
                self.replay.inputs.len()
            ));
        }
        if StateHash::from_hex(&self.hash).is_none() {
            return parse(format!(
                "the report hash {:?} is not 16 hex digits",
                self.hash
            ));
        }
        if self.replay.hashes.len() != self.replay.inputs.len() {
            return parse("the replay's inputs and hashes have different lengths".to_string());
        }
        Ok(())
    }
}

/// The first state whose hash differs from the report's.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Divergence {
    /// The state index: the state after this many ticks.
    pub tick: u32,
    /// The hash the report recorded there.
    pub expected: String,
    /// The hash this build gives.
    pub found: String,
}

/// What re-running a bundle found. Made once per reproduction and matched at once, so the session is not boxed.
#[allow(clippy::large_enum_variant)]
pub enum Reproduction<G: Game> {
    /// Every hash matched; the session is at the report tick.
    Reproduced(Session<G>),
    /// A hash differed.
    Diverged(Divergence),
}

/// Re-runs `bundle` to its report tick, comparing every state's hash with the replay's and the last with the
/// report's, and stops at the first that differs.
pub fn reproduce<G: Game>(bundle: &BugBundle) -> Result<Reproduction<G>, SessionError> {
    bundle.check()?;
    reproduce_from(bundle, Session::<G>::from_replay(&bundle.replay, u32::MAX)?)
}

/// [`reproduce`] for a report whose replay has content, whose packs are resolved in `library`.
pub fn reproduce_in<G: Game>(
    bundle: &BugBundle,
    library: &ContentLibrary,
) -> Result<Reproduction<G>, SessionError> {
    bundle.check()?;
    reproduce_from(
        bundle,
        Session::<G>::from_replay_in(&bundle.replay, library, u32::MAX)?,
    )
}

fn reproduce_from<G: Game>(
    bundle: &BugBundle,
    mut session: Session<G>,
) -> Result<Reproduction<G>, SessionError> {
    let diverged = |tick: u32, expected: &str, found: StateHash| {
        Reproduction::Diverged(Divergence {
            tick,
            expected: expected.to_string(),
            found: found.to_hex(),
        })
    };
    for t in 0..bundle.tick {
        let hash = session.step(&bundle.replay.inputs[t as usize]);
        let expected = &bundle.replay.hashes[t as usize];
        if StateHash::from_hex(expected) != Some(hash) {
            return Ok(diverged(t + 1, expected, hash));
        }
    }
    if StateHash::from_hex(&bundle.hash) != Some(session.hash()) {
        return Ok(diverged(bundle.tick, &bundle.hash, session.hash()));
    }
    Ok(Reproduction::Reproduced(session))
}

/// The session at the report tick, reached by stepping the recorded inputs without comparing hashes, so it still
/// loads once the game has changed (for example after the bug is fixed).
pub fn session_at<G: Game>(bundle: &BugBundle) -> Result<Session<G>, SessionError> {
    bundle.check()?;
    session_from(bundle, Session::<G>::from_replay(&bundle.replay, u32::MAX)?)
}

/// [`session_at`] for a report whose replay has content, whose packs are resolved in `library`.
pub fn session_at_in<G: Game>(
    bundle: &BugBundle,
    library: &ContentLibrary,
) -> Result<Session<G>, SessionError> {
    bundle.check()?;
    session_from(
        bundle,
        Session::<G>::from_replay_in(&bundle.replay, library, u32::MAX)?,
    )
}

fn session_from<G: Game>(
    bundle: &BugBundle,
    mut session: Session<G>,
) -> Result<Session<G>, SessionError> {
    for inputs in &bundle.replay.inputs[..bundle.tick as usize] {
        session.step(inputs);
    }
    Ok(session)
}

/// Why a check on a bug report failed.
#[derive(thiserror::Error, Debug)]
pub enum ReproError {
    #[error("bug report: {0}")]
    Bundle(#[from] SessionError),
    #[error(transparent)]
    Query(#[from] QueryError),
    #[error("{game} bug report at tick {tick}: expected {condition}, but {found}")]
    Unmet {
        game: String,
        tick: u32,
        condition: String,
        found: String,
    },
    #[error(
        "`{condition}` can never hold at tick {tick}: {why}, so a test asserting it would fail even once the bug is fixed"
    )]
    Never {
        condition: String,
        tick: u32,
        why: String,
    },
}

/// The state hash at the report tick of the bundle `json`, reached without comparing recorded hashes.
pub fn hash_at<G: Game>(json: &str) -> Result<String, ReproError> {
    let bundle = BugBundle::from_json(json)?;
    Ok(session_at::<G>(&bundle)?.hash().to_hex())
}

/// The state as JSON at the report tick of the bundle `json`, reached without comparing recorded hashes.
pub fn state_at<G: Game>(json: &str) -> Result<Value, ReproError> {
    let bundle = BugBundle::from_json(json)?;
    Ok(session_at::<G>(&bundle)?.state_json()?)
}

/// Checks that `condition` (a replay query such as `/alive == true`) holds at the report tick of the bundle
/// `json`. A generated regression test calls this: it fails while the bug is there and passes once it is fixed.
pub fn expect<G: Game>(json: &str, condition: &str) -> Result<(), ReproError> {
    let bundle = BugBundle::from_json(json)?;
    expect_in::<G>(&bundle, &Condition::parse(condition)?)
}

/// [`expect`] on a bundle already read and a condition already parsed.
pub fn expect_in<G: Game>(bundle: &BugBundle, condition: &Condition) -> Result<(), ReproError> {
    let state = session_at::<G>(bundle)?.state_json()?;
    if condition.holds(&state)? {
        return Ok(());
    }
    let found = match state.pointer(&condition.pointer) {
        Some(actual) => format!("{} is {actual}", condition.pointer),
        None => format!("{} is missing", condition.pointer),
    };
    Err(ReproError::Unmet {
        game: bundle.game.clone(),
        tick: bundle.tick,
        condition: format!("{} {} {}", condition.pointer, condition.op, condition.value),
        found,
    })
}

/// What [`check`] found: where the report diverges, if it does, whether an expectation fails at the report tick
/// now (and why) or already holds (and the warning), and version differences between the report and this build.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Check {
    pub diverged: Option<Divergence>,
    pub fails_now: Option<Result<String, String>>,
    pub warnings: Vec<String>,
}

/// Checks `bundle` on this build of `G` before a regression test is written from it.
pub fn check<G: Game>(bundle: &BugBundle, expect: Option<&Condition>) -> Result<Check, ReproError> {
    let diverged = match reproduce::<G>(bundle)? {
        Reproduction::Diverged(d) => Some(d),
        Reproduction::Reproduced(_) => None,
    };
    let mut warnings = Vec::new();
    for (what, theirs, ours) in [
        ("game", &bundle.game_version, G::VERSION),
        ("engine", &bundle.engine_version, ENGINE_VERSION),
    ] {
        if !theirs.is_empty() && theirs != ours {
            warnings.push(format!(
                "the report was written by {what} version {theirs:?}; this build is {ours:?}"
            ));
        }
    }
    let fails_now = match (expect, &diverged) {
        (Some(cond), None) => Some(match expect_in::<G>(bundle, cond) {
            Err(e @ ReproError::Unmet { .. }) => match never::<G>(bundle, cond)? {
                Some(why) => {
                    return Err(ReproError::Never {
                        condition: crate::regression::query_text(cond),
                        tick: bundle.tick,
                        why,
                    });
                }
                None => Ok(e.to_string()),
            },
            Err(e) => return Err(e),
            Ok(()) => Err(format!(
                "`{}` already holds at tick {}, so the test passes now; is that the behavior the report is about?",
                crate::regression::query_text(cond),
                bundle.tick
            )),
        }),
        _ => None,
    };
    Ok(Check {
        diverged,
        fails_now,
        warnings,
    })
}

/// Why `condition` can never hold at the report tick, if it cannot: its pointer is missing from the state, or it
/// compares with `==` against a value of another JSON type.
fn never<G: Game>(bundle: &BugBundle, condition: &Condition) -> Result<Option<String>, ReproError> {
    let state = session_at::<G>(bundle)?.state_json()?;
    let pointer = &condition.pointer;
    Ok(match state.pointer(pointer) {
        None => Some(format!("{pointer} is missing from the state")),
        Some(actual)
            if condition.op == crate::query::Op::Eq && kind(actual) != kind(&condition.value) =>
        {
            Some(format!(
                "{pointer} is {} and the query compares it with {}",
                kind(actual),
                kind(&condition.value)
            ))
        }
        Some(_) => None,
    })
}

/// The JSON type of `value`, with its article.
fn kind(value: &Value) -> &'static str {
    match value {
        Value::Null => "null",
        Value::Bool(_) => "a boolean",
        Value::Number(_) => "a number",
        Value::String(_) => "a string",
        Value::Array(_) => "an array",
        Value::Object(_) => "an object",
    }
}

/// The first line, from at most 300 bytes, of the no-bundle marker at `path`, which `meta` (not following links)
/// found to be a plain file. A folder inside an agent's root must not make it echo a file from elsewhere, so the
/// marker is quoted only when the file opened is the one checked (no swap to a link in between) and has no other
/// hard link. Elsewhere than Unix, where that cannot be checked, it is never quoted.
#[cfg(all(feature = "std", unix))]
fn marker_reason(path: &std::path::Path, meta: &std::fs::Metadata) -> Option<String> {
    use std::io::Read;
    use std::os::unix::fs::MetadataExt;
    let file = std::fs::File::open(path).ok()?;
    let opened = file.metadata().ok()?;
    let same = (opened.dev(), opened.ino()) == (meta.dev(), meta.ino());
    if !same || !opened.is_file() || opened.nlink() != 1 {
        return None;
    }
    let mut head = Vec::new();
    file.take(300).read_to_end(&mut head).ok()?;
    let head = String::from_utf8_lossy(&head);
    Some(head.lines().next().unwrap_or_default().trim().to_string())
}

#[cfg(all(feature = "std", not(unix)))]
fn marker_reason(_path: &std::path::Path, _meta: &std::fs::Metadata) -> Option<String> {
    None
}
