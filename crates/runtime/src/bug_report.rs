//! Bug reports: one key press while playing saves everything needed to see the problem again (F-94).
//!
//! A report is a folder `<game>-t<tick>` (with `-2`, `-3`, ... if that name is taken) holding the run's replay,
//! the state at that tick as JSON, a screenshot when one could be taken, a README saying how to replay it, and
//! `bundle.json` (BR-4), which `cargo xtask repro` turns into a failing regression test.
//! Because a run is a pure function of its config, seed and inputs, the replay reproduces the bug exactly.
//! A session that went on from a save or a live config edit has no replay from tick 0, so its report has the state
//! and the screenshot, and a README saying why there is no replay.

use anyhow::Context;
use game::Game;
use game::session::{Session, SessionError};
use render::readback::RgbaImage;
use std::path::{Path, PathBuf};

/// Where reports go unless told otherwise: `bug-reports/` in the folder the game was started from.
pub const DEFAULT_DIR: &str = "bug-reports";

/// The key that saves a report while playing.
pub const REPORT_KEY: winit::keyboard::KeyCode = winit::keyboard::KeyCode::F9;

/// Writes a report for `session` under `dir` and returns its folder. Refuses a resumed session, for a caller that
/// needs the replay; [`write_any`] reports one without.
pub fn write<G: Game>(
    session: &Session<G>,
    dir: &Path,
    screenshot: Option<&RgbaImage>,
) -> anyhow::Result<PathBuf> {
    if session.is_resumed() {
        session
            .try_record()
            .context("a game continued from a save has no replay from its start to report")?;
    }
    write_any(session, dir, screenshot)
}

/// [`write`] for any session, as F9 reports it: one resumed from a save or a live config edit gets its state and
/// screenshot without a replay, and its README says why.
pub fn write_any<G: Game>(
    session: &Session<G>,
    dir: &Path,
    screenshot: Option<&RgbaImage>,
) -> anyhow::Result<PathBuf> {
    let replay = match session.try_record() {
        Ok(replay) => Some(replay),
        Err(SessionError::Resumed { .. }) => None,
        Err(e) => return Err(e.into()),
    };
    let tick = session.tick_index();
    let base = format!("{}-t{tick}", G::NAME);
    let mut folder = dir.join(&base);
    let mut n = 2;
    while folder.exists() {
        folder = dir.join(format!("{base}-{n}"));
        n += 1;
    }
    std::fs::create_dir_all(&folder).with_context(|| format!("creating {}", folder.display()))?;
    if let Some(replay) = &replay {
        std::fs::write(folder.join("replay.json"), serde_json::to_string(replay)?)?;
    }
    let state = serde_json::to_string_pretty(&session.state_json()?)?;
    std::fs::write(folder.join("state.json"), state + "\n")?;
    // An edited session has no replay that reaches the reported state, so its report goes without a bundle.
    let no_bundle = match game::repro::BugBundle::of(session, None) {
        Ok(bundle) => {
            std::fs::write(
                folder.join(game::repro::BUNDLE_FILE),
                bundle.to_compact_json(),
            )?;
            String::new()
        }
        Err(e) => {
            let why = match e {
                SessionError::Parse(why) => why,
                e => e.to_string(),
            };
            std::fs::write(folder.join(game::repro::NO_BUNDLE_FILE), format!("{why}\n"))?;
            format!("\nNo bundle.json: {why}.\n")
        }
    };
    if let Some(image) = screenshot {
        image.write_png(&folder.join("screenshot.png"))?;
    }
    let game = G::NAME;
    let use_it = match replay {
        Some(_) => format!(
            "Watch it:   linterna play {game} --replay replay.json\n\
             Check it:   linterna game-verify replay.json\n\
             Test it:    cargo xtask repro <this folder> --package <the game's package> [--expect \"<query>\"]"
        ),
        None => format!(
            "No replay.json: a replay starts at tick 0, and this session went on from tick {}, where a save was \
             loaded or the config was edited live, so the inputs before that are not in it.",
            session.start_tick()
        ),
    };
    let readme = format!(
        "A bug report from {game} at tick {tick} (seed {seed}).\n\n{use_it}\n\n\
         state.json is the game state at the moment of the report{shot}.\n{no_bundle}",
        seed = session.seed(),
        shot = if screenshot.is_some() {
            " and screenshot.png what was on screen"
        } else {
            ""
        },
    );
    std::fs::write(folder.join("README.txt"), readme)?;
    Ok(folder)
}

/// Size of the screenshot in a report.
pub const SCREENSHOT_SIZE: [u32; 2] = crate::screenshot::SIZE;

/// What the window does on [`REPORT_KEY`]: draws the current state offscreen for the screenshot (left out,
/// with the reason on stderr, when there is no GPU) and writes the report. Prints where it went.
pub fn save<G: Game>(session: &Session<G>, dir: &Path) -> anyhow::Result<PathBuf> {
    save_with(session, dir, None)
}

/// `save` with the screenshot drawn at the window's quality tier (`Full` when `None`).
pub fn save_with<G: Game>(
    session: &Session<G>,
    dir: &Path,
    quality: Option<game::render::Quality>,
) -> anyhow::Result<PathBuf> {
    save_with_videos(session, dir, quality, None)
}

/// `save_with` with the game's video clips read from `videos` before the default folders.
pub fn save_with_videos<G: Game>(
    session: &Session<G>,
    dir: &Path,
    quality: Option<game::render::Quality>,
    videos: Option<&Path>,
) -> anyhow::Result<PathBuf> {
    let shot = crate::screenshot::Screenshots::for_game::<G>(quality).and_then(|mut shots| {
        if let Some(videos) = videos {
            shots.video_dir(videos);
        }
        shots.image(session, crate::screenshot::size_for(G::SCREEN))
    });
    let shot = match shot {
        Ok(image) => Some(image),
        Err(e) => {
            eprintln!("bug report without a screenshot: {e:#}");
            None
        }
    };
    let folder = write_any(session, dir, shot.as_ref())?;
    println!("bug report saved to {}", folder.display());
    Ok(folder)
}
