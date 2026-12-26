//! Clips from a replay (QW-2): a replay's tick range drawn headlessly, as an animated GIF or a PNG sequence.
//!
//! The session is rebuilt from the replay's config and seed and stepped through its recorded inputs from tick 0,
//! and every step's hash is checked against the replay's, so each frame is exactly the state the replay reaches.
//! Frames go one at a time from the renderer to the file. Nothing is written to any session or replay. Frames are
//! drawn as [`Screenshots::for_game`] draws them, with the game's shaders; pixels may differ by GPU, so compare
//! clips by eye or by tolerance, never as golden bytes.

use crate::screenshot::{Look, Screenshots};
use fixed::StateHash;
use game::Game;
use game::replay::GameReplay;
use game::session::Session;
use render::clip::{GifWriter, frame_delay_cs};
use render::readback::RgbaImage;
use std::path::{Path, PathBuf};

/// The most frames one clip may hold.
pub const MAX_FRAMES: u32 = 600;
/// The longest side of a clip's frames, in pixels.
pub const MAX_SIDE: u32 = 1920;
/// The most bytes [`clip_frames`] keeps in memory.
pub const MAX_HELD_BYTES: u64 = 256 << 20;

/// Which ticks a clip shows and how big: the state after `from`, `from + every`, ... up to `to` ticks, at `size`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ClipSpec {
    pub from: u32,
    pub to: u32,
    pub every: u32,
    pub size: [u32; 2],
}

impl ClipSpec {
    /// The ticks drawn, checked against a replay of `ticks` ticks.
    pub fn ticks(&self, ticks: u32) -> anyhow::Result<impl Iterator<Item = u32> + use<>> {
        let ClipSpec {
            from,
            to,
            every,
            size,
        } = *self;
        anyhow::ensure!(every >= 1, "every is at least 1 tick");
        anyhow::ensure!(from <= to, "from ({from}) is after to ({to})");
        anyhow::ensure!(
            to <= ticks,
            "to ({to}) is past the replay's last tick ({ticks})"
        );
        anyhow::ensure!(
            size.iter().all(|s| (1..=MAX_SIDE).contains(s)),
            "a clip is 1 to {MAX_SIDE} pixels on each side, not {}x{}",
            size[0],
            size[1]
        );
        let frames = (to - from) / every + 1;
        anyhow::ensure!(
            frames <= MAX_FRAMES,
            "{frames} frames is over the limit {MAX_FRAMES}"
        );
        Ok((from..=to).step_by(every as usize))
    }
}

/// Draws each tick of `spec` from `replay` and hands it to `each` with its tick, one frame at a time. Fails when
/// the replay is not `G`'s, is malformed, or no longer reproduces (naming the first tick whose hash differs).
pub fn clip_each<G: Game>(
    replay: &GameReplay,
    spec: &ClipSpec,
    each: impl FnMut(u32, RgbaImage) -> anyhow::Result<()>,
) -> anyhow::Result<()> {
    clip_each_in::<G>(replay, spec, None, each)
}

/// [`clip_each`] with the game's `look`: its widgets' theme and strings, and a folder of its video clips.
pub fn clip_each_in<'a, G: Game>(
    replay: &GameReplay,
    spec: &ClipSpec,
    look: impl Into<Look<'a>>,
    mut each: impl FnMut(u32, RgbaImage) -> anyhow::Result<()>,
) -> anyhow::Result<()> {
    anyhow::ensure!(
        replay.game == G::NAME,
        "the replay is of {:?}, not {:?}",
        replay.game,
        G::NAME
    );
    anyhow::ensure!(
        replay.hashes.len() == replay.inputs.len(),
        "the replay's inputs and hashes have different lengths"
    );
    let ticks = u32::try_from(replay.inputs.len())?;
    let mut wanted = spec.ticks(ticks)?.peekable();
    // Checks the version (1, or 2 with a launch context) and starts with the replay's context (E4).
    let mut session = Session::<G>::from_replay(replay, u32::MAX)?;
    let mut shots = Screenshots::for_game::<G>(None)?;
    shots.dress(look.into());
    for tick in 0..=spec.to {
        if tick > 0 {
            let t = (tick - 1) as usize;
            let hash = session.step(&replay.inputs[t]);
            anyhow::ensure!(
                StateHash::from_hex(&replay.hashes[t]) == Some(hash),
                "the replay no longer reproduces: tick {t}'s hash differs"
            );
        }
        if wanted.next_if_eq(&tick).is_some() {
            each(tick, shots.image(&session, spec.size)?)?;
        }
    }
    Ok(())
}

/// Every frame of `spec` in memory, for tests and small clips. Refuses a clip over [`MAX_HELD_BYTES`].
pub fn clip_frames<G: Game>(
    replay: &GameReplay,
    spec: &ClipSpec,
) -> anyhow::Result<Vec<RgbaImage>> {
    clip_frames_in::<G>(replay, spec, None)
}

/// [`clip_frames`] with the game's `look`: its widgets' theme and strings, and a folder of its video clips.
pub fn clip_frames_in<'a, G: Game>(
    replay: &GameReplay,
    spec: &ClipSpec,
    look: impl Into<Look<'a>>,
) -> anyhow::Result<Vec<RgbaImage>> {
    let frames = u64::from((spec.to.saturating_sub(spec.from)) / spec.every.max(1) + 1);
    let bytes = frames * u64::from(spec.size[0]) * u64::from(spec.size[1]) * 4;
    anyhow::ensure!(
        bytes <= MAX_HELD_BYTES,
        "{bytes} bytes of frames is over the {MAX_HELD_BYTES} held in memory; write the clip to a file instead"
    );
    let mut out = Vec::new();
    clip_each_in::<G>(replay, spec, look, |_, frame| {
        out.push(frame);
        Ok(())
    })?;
    Ok(out)
}

/// Writes `spec` from `replay` to `path` as a looping animated GIF, each frame shown for its ticks at `G`'s tick
/// rate (see [`frame_delay_cs`]). Returns the number of frames.
pub fn save_gif<G: Game>(replay: &GameReplay, spec: &ClipSpec, path: &Path) -> anyhow::Result<u32> {
    save_gif_in::<G>(replay, spec, path, None)
}

/// [`save_gif`] with the game's `look`: its widgets' theme and strings, and a folder of its video clips.
pub fn save_gif_in<'a, G: Game>(
    replay: &GameReplay,
    spec: &ClipSpec,
    path: &Path,
    look: impl Into<Look<'a>>,
) -> anyhow::Result<u32> {
    let file = std::io::BufWriter::new(std::fs::File::create(path)?);
    let mut gif = GifWriter::new(file, spec.size[0], spec.size[1], true)?;
    clip_each_in::<G>(replay, spec, look, |_, frame| {
        let delay = frame_delay_cs(gif.frames(), spec.every, G::TICK_RATE);
        gif.push(&frame, delay)
    })?;
    let frames = gif.frames();
    std::io::Write::flush(&mut gif.finish()?)?;
    Ok(frames)
}

/// Writes `spec` from `replay` into `dir` as `tick-NNNNNN.png`, one per frame. Returns the files written.
pub fn save_png_sequence<G: Game>(
    replay: &GameReplay,
    spec: &ClipSpec,
    dir: &Path,
) -> anyhow::Result<Vec<PathBuf>> {
    save_png_sequence_in::<G>(replay, spec, dir, None)
}

/// [`save_png_sequence`] with the game's `look`: its widgets' theme and strings, and a folder of its video clips.
pub fn save_png_sequence_in<'a, G: Game>(
    replay: &GameReplay,
    spec: &ClipSpec,
    dir: &Path,
    look: impl Into<Look<'a>>,
) -> anyhow::Result<Vec<PathBuf>> {
    std::fs::create_dir_all(dir)?;
    let mut written = Vec::new();
    clip_each_in::<G>(replay, spec, look, |tick, frame| {
        let path = dir.join(format!("tick-{tick:06}.png"));
        frame.write_png_opaque(&path)?;
        written.push(path);
        Ok(())
    })?;
    Ok(written)
}
