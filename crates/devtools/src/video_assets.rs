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
#[derive(Debug, PartialEq, Eq)]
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

/// The folder of the crate `game` under `root`: `crates/<game>`, or `root` itself when its own package is the game.
pub fn game_dir(root: &Path, game: &str) -> PathBuf {
    let nested = root.join("crates").join(game);
    if !nested.is_dir() && root_package(root).as_deref() == Some(game) {
        return root.to_path_buf();
    }
    nested
}

/// The `name` in the `[package]` table of `root`'s manifest.
fn root_package(root: &Path) -> Option<String> {
    let text = std::fs::read_to_string(root.join("Cargo.toml")).ok()?;
    let mut lines = text.lines().map(str::trim);
    lines.find(|line| *line == "[package]")?;
    lines
        .take_while(|line| !line.starts_with('['))
        .find_map(|line| {
            let (key, value) = line.split_once('=')?;
            (key.trim() == "name").then(|| value.trim().trim_matches(['"', '\'']).to_string())
        })
}

/// The clip files of the crate `game` under `root` (see [`game_dir`]), in name order; none without an
/// `assets.json`.
pub fn video_files(root: &Path, game: &str) -> Result<Vec<PathBuf>> {
    video_files_in(&game_dir(root, game))
}

/// [`video_files`] for the crate in `dir`.
pub fn video_files_in(dir: &Path) -> Result<Vec<PathBuf>> {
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

/// The generated `src/videos.rs`: an id per clip and the game's `VideoSet`. `engine` is the table's
/// `Packed::engine`. The clips themselves are never embedded.
pub fn video_table(videos: &[Video], engine: &str) -> String {
    let mut s = String::from(
        "//! Generated by `cargo xtask assets` from `assets.json`. Do not edit: change the videos or the \
         manifest and\n//! run the command again.\n\n",
    );
    if engine == "game" {
        let cue = if videos.iter().any(|v| !v.cues.is_empty()) {
            "CaptionCue, "
        } else {
            ""
        };
        s += &format!("use game::video::{{{cue}ClipMeta, VideoBus, VideoId, VideoSet}};\n\n");
    } else {
        s += "use linterna::prelude::*;\n\n";
    }
    for (i, video) in videos.iter().enumerate() {
        let name = video.name.to_uppercase();
        s += &format!("pub const {name}: VideoId = VideoId({i});\n");
    }
    s += "\n/// Every video clip of this game.\n#[rustfmt::skip]\n";
    s += "pub static VIDEOS: VideoSet = VideoSet::new(&[\n";
    for video in videos {
        s += &clip_entry(video);
    }
    s + "]);\n"
}

fn clip_entry(video: &Video) -> String {
    let (spec, probe) = (&video.spec, &video.probe);
    let cues: Vec<String> = video
        .cues
        .iter()
        .map(|c| {
            let (from, to) = (c.from, c.to);
            format!(
                "CaptionCue {{ from: {from}, to: {to}, text: {:?} }}",
                c.text
            )
        })
        .collect();
    let bus = match spec.bus {
        VideoBusSpec::Music => "Music",
        VideoBusSpec::Sfx => "Sfx",
    };
    let fields = [
        ("id", video.name.to_uppercase()),
        ("name", format!("{:?}", video.name)),
        ("file", format!("{:?}", spec.path)),
        ("width", probe.width.to_string()),
        ("height", probe.height.to_string()),
        ("fps_num", probe.fps_num.to_string()),
        ("fps_den", probe.fps_den.to_string()),
        ("frames", probe.frames.to_string()),
        ("audio_rate", probe.audio_rate.to_string()),
        ("audio_channels", probe.audio_channels.to_string()),
        ("audio_frames", probe.audio_frames.to_string()),
        ("bus", format!("VideoBus::{bus}")),
        ("volume", spec.volume.to_string()),
        ("captions", format!("&[{}]", cues.join(", "))),
        ("license", format!("{:?}", spec.license)),
        ("attribution", format!("{:?}", spec.attribution)),
        ("sha256", format!("{:?}", probe.sha256)),
        ("bytes", probe.bytes.to_string()),
    ];
    let mut s = String::from("    ClipMeta {\n");
    for (key, value) in fields {
        s += &format!("        {key}: {value},\n");
    }
    s + "    },\n"
}

/// Copies every clip of the crate `game` into `dest`, keeping its path under the videos folder, for a release
/// build. Returns the files written, in name order.
pub fn copy_videos(root: &Path, game: &str, dest: &Path) -> Result<Vec<PathBuf>> {
    copy_videos_in(&game_dir(root, game), dest)
}

/// [`copy_videos`] for the crate in `dir`.
pub fn copy_videos_in(dir: &Path, dest: &Path) -> Result<Vec<PathBuf>> {
    let videos = dir.join("videos");
    video_files_in(dir)?
        .iter()
        .map(|from| {
            let to = dest.join(from.strip_prefix(&videos)?);
            if let Some(parent) = to.parent() {
                std::fs::create_dir_all(parent)?;
            }
            std::fs::copy(from, &to)
                .with_context(|| format!("copy {} to {}", from.display(), to.display()))?;
            Ok(to)
        })
        .collect()
}

/// Shell lines that copy `clips`, in `dir` relative to `$root`, into `videos/` under the folder Xcode names
/// `$TARGET_BUILD_DIR/$<folder>`; nothing for a game without videos.
pub fn video_copy_script(dir: &str, clips: &[String], folder: &str) -> String {
    let quote = |text: String| format!("'{}'", text.replace('\'', r"'\''"));
    let mut lines = String::new();
    for clip in clips {
        if lines.is_empty() {
            lines.push_str(
                "\n# Videos from assets.json; generate the project again when they change.\n",
            );
        }
        let from = quote(format!("{dir}/{clip}"));
        let to = format!(
            "\"$TARGET_BUILD_DIR/${folder}\"/{}",
            quote(format!("videos/{clip}"))
        );
        lines.push_str(&format!(
            "mkdir -p \"$(dirname {to})\"\ncp \"$root\"/{from} {to}\n"
        ));
    }
    lines
}
