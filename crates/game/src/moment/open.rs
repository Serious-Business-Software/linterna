//! Replay stores, the link of a session's moment, and opening a moment as a paused, optionally verified session.

use super::{
    MAX_FILE_BYTES, MomentError, MomentLink, MomentRun, MomentSource, check_reference, check_tick,
};
use crate::Game;
use crate::prelude::*;
use crate::session::Session;
use fixed::StateHash;

/// Where referenced runs live. The browser's is [`SameOrigin`]; a hosted adapter (an R2 bucket behind a Worker, say)
/// implements the same two calls.
pub trait ReplayStore {
    /// The URL or path a player fetches `reference` from.
    fn locate(&self, reference: &str) -> Result<String, MomentError>;
    /// Keeps `run_json` under `reference`; `Unsupported` for a store that cannot.
    fn keep(&mut self, reference: &str, run_json: &str) -> Result<(), MomentError>;
}

/// Files next to the page: `prefix` then the reference, such as `replays/pong-<hash>-600.json`. Read only.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SameOrigin {
    pub prefix: String,
}

impl ReplayStore for SameOrigin {
    fn locate(&self, reference: &str) -> Result<String, MomentError> {
        check_reference(reference)?;
        Ok(format!("{}{reference}", self.prefix))
    }

    fn keep(&mut self, _reference: &str, _run_json: &str) -> Result<(), MomentError> {
        Err(MomentError::Unsupported(
            "this run is too large for a link, and this player has nowhere to keep it".into(),
        ))
    }
}

/// The content-addressed name of a run: `<game>-<end hash>-<ticks>-<digest>.json`, where the digest (64-bit FNV-1a
/// of the run's JSON) tells apart runs of one length that end in the same state. It names no player, device or date.
pub fn reference_for(run: &MomentRun, end: StateHash) -> String {
    let game: String = run
        .game
        .chars()
        .take(64)
        .map(|c| match c.to_ascii_lowercase() {
            c @ ('a'..='z' | '0'..='9' | '_' | '-') => c,
            _ => '_',
        })
        .collect();
    let digest = run
        .to_json()
        .bytes()
        .fold(0xcbf2_9ce4_8422_2325u64, |h, b| {
            (h ^ u64::from(b)).wrapping_mul(0x0000_0100_0000_01b3)
        });
    format!(
        "{game}-{}-{}-{digest:016x}.json",
        end.to_hex(),
        run.inputs.len()
    )
}

/// The link fragment of a moment: inline when it fits, else the run is kept in `store` and the link names it. A run
/// whose launch context holds a profile is refused with `PersonalData` either way: a kept run is as shareable as
/// the link that names it.
pub fn link(
    run: &MomentRun,
    tick: u32,
    end: StateHash,
    store: &mut dyn ReplayStore,
) -> Result<String, MomentError> {
    let inline = MomentLink {
        tick,
        end,
        source: MomentSource::Run(run.clone()),
    };
    match inline.to_fragment() {
        Err(MomentError::TooLarge { what: "link", .. }) => {
            check_tick(tick, run)?;
            let json = run.checked_json(MAX_FILE_BYTES, "replay file", MAX_FILE_BYTES)?;
            let reference = reference_for(run, end);
            store.keep(&reference, &json)?;
            MomentLink {
                tick,
                end,
                source: MomentSource::File(reference),
            }
            .to_fragment()
        }
        other => other,
    }
}

/// The run of `session` and the hash after its last recorded tick, for a link to any of its ticks. Refused for a
/// session resumed from a save (its run does not start at tick 0) or edited by hand (its run would not verify).
pub fn run_of<G: Game>(session: &Session<G>) -> Result<(MomentRun, StateHash), MomentError> {
    if let Some(tick) = session.edited_at() {
        return Err(MomentError::Session(format!(
            "the state was edited at tick {tick}, so the run cannot be replayed"
        )));
    }
    if !session.content().is_empty() {
        return Err(MomentError::Content);
    }
    let replay = session
        .try_record()
        .map_err(|e| MomentError::Session(e.to_string()))?;
    let end = match replay.hashes.last() {
        Some(hex) => StateHash::from_hex(hex).ok_or_else(|| MomentError::Session(hex.clone()))?,
        None => session.hash(),
    };
    Ok((MomentRun::from_replay(&replay), end))
}

/// Whether a run reaches the hash its link claims.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verdict {
    /// Every input was re-run and the final state hash is the claimed one.
    Valid,
    /// The re-run ends in `actual`, not the claimed hash.
    Invalid { actual: StateHash },
    /// Opened without re-running the whole run.
    Unchecked,
}

/// A moment opened: the session at the moment's tick, its recorded future intact, and the verdict.
pub struct Opened<G: Game> {
    pub session: Session<G>,
    pub verdict: Verdict,
}

/// Builds the run's session and steps it to `tick`. With `verify`, steps every input first, compares the final hash
/// with `end` and seeks back to `tick` (snapshots start a second apart and spread as the run's 64 fill, so the seek
/// re-runs at most a second of a short run and at most 1/32 of a long one).
pub fn open<G: Game>(
    run: &MomentRun,
    tick: u32,
    end: StateHash,
    verify: bool,
) -> Result<Opened<G>, MomentError> {
    if run.game != G::NAME {
        return Err(MomentError::Session(format!(
            "this moment is from {:?}, not {:?}",
            run.game,
            G::NAME
        )));
    }
    check_tick(tick, run)?;
    let session_error = |e: crate::session::SessionError| MomentError::Session(e.to_string());
    let config = run.config.clone();
    let launch = run.launch.clone();
    let every = G::TICK_RATE.max(1);
    let mut session =
        Session::<G>::from_json_launched(config, run.seed, launch, every).map_err(session_error)?;
    let until = if verify {
        run.inputs.len()
    } else {
        tick as usize
    };
    for input in &run.inputs[..until] {
        session.step(input);
    }
    let verdict = match verify {
        false => Verdict::Unchecked,
        true => {
            let actual = session.hash();
            session.seek(tick).map_err(session_error)?;
            match actual == end {
                true => Verdict::Valid,
                false => Verdict::Invalid { actual },
            }
        }
    };
    Ok(Opened { session, verdict })
}
