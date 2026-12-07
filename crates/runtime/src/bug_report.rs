//! Bug reports: one key press while playing saves everything needed to see the problem again (F-94).
//!
//! A report is a folder `<game>-t<tick>` (with `-2`, `-3`, ... if that name is taken) holding the run's replay,
//! the state at that tick as JSON, a screenshot when one could be taken, and a README saying how to replay it.
//! Because a run is a pure function of its config, seed and inputs, the replay reproduces the bug exactly.

use anyhow::Context;
use game::Game;
use game::session::Session;
use render::compose::GameFrame;
use render::readback::RgbaImage;
use std::path::{Path, PathBuf};

/// Where reports go unless told otherwise: `bug-reports/` in the folder the game was started from.
pub const DEFAULT_DIR: &str = "bug-reports";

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

/// Size of the screenshot in a report.
pub const SCREENSHOT_SIZE: [u32; 2] = [1280, 720];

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
    let state = session.state();
    let mut list = game::DrawList::default();
    G::draw(state, &mut list);
    let mut plan = game::RenderPlan::default();
    G::render(state, &mut plan);
    let (view, background, ambient) = (G::view(state), G::background(state), G::ambient(state));
    let tick = session.tick_index();
    let frame = GameFrame::still(&list, &plan, view, background, ambient, tick, G::TICK_RATE);
    let shot = render::capture::Capturer::with_shaders(G::shaders(), quality)
        .and_then(|mut c| Ok(c.capture_frame(&frame, SCREENSHOT_SIZE)?.0));
    let shot = match shot {
        Ok(image) => Some(image),
        Err(e) => {
            eprintln!("bug report without a screenshot: {e:#}");
            None
        }
    };
    let folder = write(session, dir, shot.as_ref())?;
    println!("bug report saved to {}", folder.display());
    Ok(folder)
}
