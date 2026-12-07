//! Bug reports: one key press while playing saves everything needed to see the problem again (F-94).
//!
//! A report is a folder `<game>-t<tick>` (with `-2`, `-3`, ... if that name is taken) holding the run's replay,
//! the state at that tick as JSON, a screenshot when one could be taken, and a README saying how to replay it.
//! Because a run is a pure function of its config, seed and inputs, the replay reproduces the bug exactly.

use anyhow::Context;
use game::Game;
use game::session::Session;
use render::readback::RgbaImage;
use std::path::{Path, PathBuf};

/// The key that saves a report while playing.
pub const REPORT_KEY: winit::keyboard::KeyCode = winit::keyboard::KeyCode::F9;

/// Writes a report for `session` under `dir` and returns its folder.
pub fn write<G: Game>(
    session: &Session<G>,
    dir: &Path,
    screenshot: Option<&RgbaImage>,
) -> anyhow::Result<PathBuf> {
    let tick = session.tick_index();
    let base = format!("{}-t{tick}", G::NAME);
    let mut folder = dir.join(&base);
    let mut n = 2;
    while folder.exists() {
        folder = dir.join(format!("{base}-{n}"));
        n += 1;
    }
    std::fs::create_dir_all(&folder).with_context(|| format!("creating {}", folder.display()))?;
    let replay = session.record();
    std::fs::write(folder.join("replay.json"), serde_json::to_string(&replay)?)?;
    let state = serde_json::to_string_pretty(&session.state_json()?)?;
    std::fs::write(folder.join("state.json"), state + "\n")?;
    if let Some(image) = screenshot {
        image.write_png(&folder.join("screenshot.png"))?;
    }
    let readme = format!(
        "A bug report from {game} at tick {tick} (seed {seed}).\n\n\
         Watch it:   linterna play {game} --replay replay.json\n\
         Check it:   linterna game-verify replay.json\n\n\
         state.json is the game state at the moment of the report{shot}.\n",
        game = G::NAME,
        seed = replay.seed,
        shot = if screenshot.is_some() {
            " and screenshot.png what was on screen"
        } else {
            ""
        },
    );
    std::fs::write(folder.join("README.txt"), readme)?;
    Ok(folder)
}
