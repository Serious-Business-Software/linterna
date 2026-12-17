//! Moment links in the browser player: where a `file` link's run is fetched from, opening a link for a game with
//! verification, and the link of the moment the player shows. The browser player starts from the very session
//! [`moment_session`] opens, so a host test of [`open_moment`] covers the player's whole decision path.

use fixed::StateHash;
use game::Game;
use game::moment::{MomentLink, MomentRun, MomentSource, ReplayStore, SameOrigin, Verdict};
use game::session::Session;

/// Where `file` links' runs are fetched from, next to the page.
pub const REPLAY_PREFIX: &str = "replays/";

fn store() -> SameOrigin {
    SameOrigin {
        prefix: REPLAY_PREFIX.into(),
    }
}

/// What opening a moment found: the tick it opened at, the state hash there, and whether the run reached its
/// claimed final hash (`"valid"` or `"invalid"`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MomentReport {
    pub tick: u32,
    pub hash: String,
    pub verdict: &'static str,
}

/// The path to fetch for a `file` link, `None` for a link that carries its run.
pub fn moment_file(fragment: &str) -> Result<Option<String>, String> {
    match MomentLink::parse(fragment)
        .map_err(|e| e.to_string())?
        .source
    {
        MomentSource::Run(_) => Ok(None),
        MomentSource::File(reference) => store()
            .locate(&reference)
            .map(Some)
            .map_err(|e| e.to_string()),
    }
}

/// The session of a moment of `G`, paused at its tick with the run's future recorded, and its verdict. A `file` link
/// needs the fetched file's text.
pub fn moment_session<G: Game>(
    fragment: &str,
    file_text: Option<&str>,
) -> Result<(Session<G>, Verdict), String> {
    let link = MomentLink::parse(fragment).map_err(|e| e.to_string())?;
    let run = match link.source {
        MomentSource::Run(run) => run,
        MomentSource::File(reference) => {
            let text =
                file_text.ok_or_else(|| format!("fetch {REPLAY_PREFIX}{reference} first"))?;
            MomentRun::from_json(text).map_err(|e| e.to_string())?
        }
    };
    let opened =
        game::moment::open::<G>(&run, link.tick, link.end, true).map_err(|e| e.to_string())?;
    Ok((opened.session, opened.verdict))
}

pub(crate) fn moment_report<G: Game>(
    fragment: &str,
    file_text: Option<&str>,
) -> Result<MomentReport, String> {
    let (session, verdict) = moment_session::<G>(fragment, file_text)?;
    Ok(MomentReport {
        tick: session.tick_index(),
        hash: session.hash().to_hex(),
        verdict: verdict_name(verdict),
    })
}

/// `"valid"`, `"invalid"` or `"unchecked"`.
pub fn verdict_name(verdict: Verdict) -> &'static str {
    match verdict {
        Verdict::Valid => "valid",
        Verdict::Invalid { .. } => "invalid",
        Verdict::Unchecked => "unchecked",
    }
}

/// The link fragment of `session` at its current tick, its whole recorded run included. A run too large for a link
/// is an error here: the browser has no store to keep it in.
pub fn link_of<G: Game>(session: &Session<G>) -> Result<String, String> {
    let (run, end) = game::moment::run_of(session).map_err(|e| e.to_string())?;
    game::moment::link(&run, session.tick_index(), end, &mut store()).map_err(|e| e.to_string())
}

/// Opens a moment of the named game, verifying its run: the browser player's path without a canvas.
pub fn open_moment(
    game_name: &str,
    fragment: &str,
    file_text: Option<&str>,
) -> Result<MomentReport, String> {
    match game_name {
        #[cfg(feature = "pong")]
        "pong" => moment_report::<pong::Pong>(fragment, file_text),
        #[cfg(feature = "lantern")]
        "lantern" => moment_report::<lantern::Lantern>(fragment, file_text),
        #[cfg(feature = "playground")]
        "playground" => moment_report::<playground::Playground>(fragment, file_text),
        #[cfg(feature = "teatime")]
        "teatime" => moment_report::<teatime::Teatime>(fragment, file_text),
        other => match crate::registry::registered(other) {
            Some(g) => (g.open_moment)(fragment, file_text),
            None => Err(crate::registry::unknown(other)),
        },
    }
}

/// Where the browser player's inputs come from: live devices, or a moment's recording played back (which never
/// writes progress, saves or profiles).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MomentPlay {
    recording: Option<Vec<game::Inputs>>,
    verdict: Option<Verdict>,
    /// What links copied during playback share: the whole run played back (or the file it came from) and its final
    /// hash.
    shared: Option<(MomentSource, StateHash)>,
}

impl MomentPlay {
    /// Live play.
    pub fn live() -> MomentPlay {
        MomentPlay::default()
    }

    /// Playback of `session`'s whole recorded run, from wherever the session stands.
    pub fn playback<G: Game>(session: &Session<G>, verdict: Verdict) -> MomentPlay {
        let shared = game::moment::run_of(session).ok();
        MomentPlay {
            recording: Some(match &shared {
                Some((run, _)) => run.inputs.clone(),
                None => session.recorded_inputs().to_vec(),
            }),
            verdict: Some(verdict),
            shared: shared.map(|(run, end)| (MomentSource::Run(run), end)),
        }
    }

    /// Playback of the moment `fragment` opened as `session`: as [`MomentPlay::playback`], except that links copied
    /// from a `file` moment name the same file (the browser has no store to keep a new one in).
    pub fn from_link<G: Game>(
        fragment: &str,
        session: &Session<G>,
        verdict: Verdict,
    ) -> MomentPlay {
        let mut play = MomentPlay::playback(session, verdict);
        if let Ok(MomentLink {
            end,
            source: MomentSource::File(reference),
            ..
        }) = MomentLink::parse(fragment)
        {
            play.shared = Some((MomentSource::File(reference), end));
        }
        play
    }

    /// The link fragment of the moment `session` shows: in playback, the whole run played back (or its file) at
    /// `session`'s tick, since stepping on cuts the session's own record short; in live play, [`link_of`].
    pub fn link<G: Game>(&self, session: &Session<G>) -> Result<String, String> {
        let tick = session.tick_index();
        match &self.shared {
            Some((MomentSource::Run(run), end)) => {
                game::moment::link(run, tick, *end, &mut store()).map_err(|e| e.to_string())
            }
            Some((MomentSource::File(reference), end)) => MomentLink {
                tick,
                end: *end,
                source: MomentSource::File(reference.clone()),
            }
            .to_fragment()
            .map_err(|e| e.to_string()),
            None => link_of(session),
        }
    }

    pub fn is_playback(&self) -> bool {
        self.recording.is_some()
    }

    /// The input to step from `tick`: `live` in live play, the recorded one in playback, or `None` once the
    /// recording has ended (play then holds there).
    pub fn input(&self, tick: u32, live: game::Inputs) -> Option<game::Inputs> {
        match &self.recording {
            None => Some(live),
            Some(inputs) => inputs.get(tick as usize).copied(),
        }
    }

    /// `"valid"` or `"invalid"` for a moment opened with verification, else `None`.
    pub fn verdict(&self) -> Option<&'static str> {
        self.verdict.map(verdict_name)
    }
}

/// `status_json` with the player's `paused` flag and its moment's `verdict` (`null` in live play) added.
pub fn status_with_moment(status_json: &str, paused: bool, verdict: Option<&str>) -> String {
    let prefix = status_json.strip_suffix('}').unwrap_or(status_json);
    let verdict = verdict.map_or("null".to_string(), |v| format!("\"{v}\""));
    format!("{prefix},\"paused\":{paused},\"verdict\":{verdict}}}")
}
