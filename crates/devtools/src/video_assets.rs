//! The `videos` entries of `assets.json`: their rules, the facts probed from each clip and its caption sidecar.
//! Paths are relative to the game's videos folder, `crates/<game>/videos`.

use anyhow::{Context, Result, bail, ensure};
use serde::Deserialize;
use serde_json::value::RawValue;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Component, Path, PathBuf};
use video::{ClipProbe, FileBytes, MAX_CAPTION_BYTES, MAX_CAPTION_CUES};

/// The audio bus of a clip's sound.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VideoBusSpec {
    #[default]
    Music,
    Sfx,
}

fn full() -> u8 {
    255
}

/// One entry of `videos`.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct VideoSpec {
    /// The `.ogv` file.
    pub path: String,
    #[serde(default)]
    pub bus: VideoBusSpec,
    #[serde(default = "full")]
    pub volume: u8,
    /// The caption sidecar, a `.json` file.
    #[serde(default)]
    pub captions: Option<String>,
    pub license: String,
    #[serde(default)]
    pub attribution: String,
}

/// A caption shown from display frame `from` up to `to`.
#[derive(Debug, PartialEq, Eq)]
pub struct Cue {
    pub from: u32,
    pub to: u32,
    pub text: String,
}

/// An entry with what was read from its files.
#[derive(Debug)]
pub struct Video {
    pub name: String,
    pub spec: VideoSpec,
    pub probe: ClipProbe,
    pub cues: Vec<Cue>,
}

fn relative(path: &str, ending: &str) -> Result<()> {
    ensure!(
        !path.is_empty()
            && Path::new(path)
                .components()
                .all(|c| matches!(c, Component::Normal(_))),
        "{path:?} must be a relative path inside the videos folder"
    );
    ensure!(path.ends_with(ending), "{path:?} must end in {ending}");
    Ok(())
}

/// The rules that need no files.
pub fn check_videos(videos: &BTreeMap<String, VideoSpec>) -> Result<()> {
    let mut paths = BTreeSet::new();
    for (name, spec) in videos {
        ensure!(
            crate::assets::valid_name(name) && name != "videos",
            "video name {name:?} must be a lowercase identifier other than \"videos\""
        );
        let context = || format!("video {name}");
        relative(&spec.path, ".ogv").with_context(context)?;
        if let Some(captions) = &spec.captions {
            relative(captions, ".json").with_context(context)?;
        }
        ensure!(!spec.license.is_empty(), "video {name} needs a license");
        ensure!(
            paths.insert(&spec.path),
            "two videos name the same file {:?}",
            spec.path
        );
    }
    Ok(())
}

/// Probes every clip of the game crate at `dir`, in name order, and reads its captions.
pub fn probe_videos(dir: &Path, videos: &BTreeMap<String, VideoSpec>) -> Result<Vec<Video>> {
    let root = dir.join("videos");
    videos
        .iter()
        .map(|(name, spec)| {
            let path = root.join(&spec.path);
            let read = || -> Result<_> {
                let probe = video::probe(&mut FileBytes::open(&path)?)?;
                let cues = match &spec.captions {
                    Some(captions) => read_cues(&root.join(captions), &probe)?,
                    None => Vec::new(),
                };
                Ok((probe, cues))
            };
            let (probe, cues) =
                read().with_context(|| format!("video {name}: {}", path.display()))?;
            Ok(Video {
                name: name.clone(),
                spec: spec.clone(),
                probe,
                cues,
            })
        })
        .collect()
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Sidecar {
    cues: Vec<RawCue>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawCue {
    from_frame: Option<u32>,
    to_frame: Option<u32>,
    from: Option<Box<RawValue>>,
    to: Option<Box<RawValue>>,
    text: String,
}

/// The frame of `seconds`, a plain decimal number or a string of one, with integer arithmetic only.
fn frame_of(seconds: &RawValue, probe: &ClipProbe) -> Result<u32> {
    let text = seconds.get().trim_matches('"');
    let (whole, part) = text.split_once('.').unwrap_or((text, ""));
    let digits = |s: &str| s.bytes().all(|b| b.is_ascii_digit());
    ensure!(
        !whole.is_empty() && digits(whole) && digits(part) && whole.len() + part.len() <= 18,
        "{text:?} is not a number of seconds"
    );
    let value: u128 = format!("{whole}{part}").parse()?;
    let scale = 10u128.pow(u32::try_from(part.len())?);
    let frame = value * u128::from(probe.fps_num) / (scale * u128::from(probe.fps_den.max(1)));
    Ok(u32::try_from(frame)?)
}

fn read_cues(path: &Path, probe: &ClipProbe) -> Result<Vec<Cue>> {
    let text = std::fs::read_to_string(path).with_context(|| format!("read {}", path.display()))?;
    let sidecar: Sidecar =
        serde_json::from_str(&text).with_context(|| path.display().to_string())?;
    ensure!(
        sidecar.cues.len() <= MAX_CAPTION_CUES,
        "more than {MAX_CAPTION_CUES} cues"
    );
    let mut cues = Vec::new();
    for raw in sidecar.cues {
        let point =
            |frame: Option<u32>, seconds: &Option<Box<RawValue>>, key: &str| match (frame, seconds)
            {
                (Some(frame), None) => Ok(frame),
                (None, Some(seconds)) => frame_of(seconds, probe),
                _ => bail!("a cue needs one of {key}_frame and {key}"),
            };
        let from = point(raw.from_frame, &raw.from, "from")?;
        let to = point(raw.to_frame, &raw.to, "to")?;
        ensure!(
            from < to && to <= probe.frames,
            "cue {from}..{to} must start before it ends, within the clip's {} frames",
            probe.frames
        );
        ensure!(
            raw.text.len() <= MAX_CAPTION_BYTES,
            "cue text is over {MAX_CAPTION_BYTES} bytes"
        );
        cues.push(Cue {
            from,
            to,
            text: raw.text,
        });
    }
    cues.sort_by_key(|cue| cue.from);
    ensure!(
        cues.windows(2).all(|pair| pair[0].to <= pair[1].from),
        "cues overlap"
    );
    Ok(cues)
}

/// The clip files of `crates/<game>` under `root`, in name order; none without an `assets.json`.
pub fn video_files(root: &Path, game: &str) -> Result<Vec<PathBuf>> {
    let dir = root.join("crates").join(game);
    let path = dir.join("assets.json");
    if !path.exists() {
        return Ok(Vec::new());
    }
    let text =
        std::fs::read_to_string(&path).with_context(|| format!("read {}", path.display()))?;
    let manifest = crate::assets::read_manifest(&text)?;
    let videos = dir.join("videos");
    Ok(manifest
        .videos
        .values()
        .map(|spec| videos.join(&spec.path))
        .collect())
}
