//! The video playback timeline: clip metadata, the integer tick formulas that pick a frame and an audio
//! sample, and the playhead. Presentation only: sessions, hashing, saves and replays never read it, and no
//! float appears anywhere in it.

use serde::{Deserialize, Serialize};

use crate::Event;

/// A clip in a game's generated `VideoSet`: the index of its entry in that table.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct VideoId(pub u16);

/// The audio bus a clip's sound track plays on; the master volume and bus effects apply on top.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum VideoBus {
    /// Music bus (the default).
    #[default]
    Music,
    /// Sound effects bus.
    Sfx,
}

/// One caption line shown while a clip's frame index is in `[from, to)` (clip display frames, 0 based).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CaptionCue {
    /// First display frame the line shows on.
    pub from: u32,
    /// First display frame the line no longer shows on.
    pub to: u32,
    /// The line's text.
    pub text: &'static str,
}

/// The largest valid seek frame and display frame count the game side accepts.
pub const MAX_VIDEO_FRAMES: u32 = 216_000;

/// A recorded video command. Each variant encodes to one reserved event: kind `video.*`, id is the `VideoId`
/// index as `u32`, value is the variant's argument (`looping` as 0 or 1, the frame number, or the volume 0 to
/// 255).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum VideoCmd {
    /// Start the clip from frame 0, optionally looping.
    Play { video: VideoId, looping: bool },
    /// Freeze the clip's frame and audio sample.
    Pause { video: VideoId },
    /// Continue a paused clip.
    Resume { video: VideoId },
    /// Clear the clip's playhead.
    Stop { video: VideoId },
    /// Jump the clip to `frame`.
    Seek { video: VideoId, frame: u32 },
    /// Set the clip's gain.
    Volume { video: VideoId, volume: u8 },
}

/// The six reserved event kinds, in `VideoCmd` variant order: `VIDEO_EVENT_KINDS[i]` is variant `i`.
pub const VIDEO_EVENT_KINDS: [&str; 6] = [
    "video.play",
    "video.pause",
    "video.resume",
    "video.stop",
    "video.seek",
    "video.volume",
];

impl VideoCmd {
    /// The reserved event kind of this command.
    pub fn kind(self) -> &'static str {
        match self {
            VideoCmd::Play { .. } => VIDEO_EVENT_KINDS[0],
            VideoCmd::Pause { .. } => VIDEO_EVENT_KINDS[1],
            VideoCmd::Resume { .. } => VIDEO_EVENT_KINDS[2],
            VideoCmd::Stop { .. } => VIDEO_EVENT_KINDS[3],
            VideoCmd::Seek { .. } => VIDEO_EVENT_KINDS[4],
            VideoCmd::Volume { .. } => VIDEO_EVENT_KINDS[5],
        }
    }

    /// The clip the command names, as the event id.
    pub fn id(self) -> u32 {
        let video = match self {
            VideoCmd::Play { video, .. }
            | VideoCmd::Pause { video }
            | VideoCmd::Resume { video }
            | VideoCmd::Stop { video }
            | VideoCmd::Seek { video, .. }
            | VideoCmd::Volume { video, .. } => video,
        };
        u32::from(video.0)
    }

    /// The command's argument as the event value: 0 or 1 for `looping`, the frame for `Seek`, the volume for
    /// `Volume`, and 0 for the valueless kinds.
    pub fn value(self) -> i32 {
        match self {
            VideoCmd::Play { looping, .. } => i32::from(looping),
            VideoCmd::Seek { frame, .. } => frame as i32,
            VideoCmd::Volume { volume, .. } => i32::from(volume),
            VideoCmd::Pause { .. } | VideoCmd::Resume { .. } | VideoCmd::Stop { .. } => 0,
        }
    }

    /// The reserved event this command records.
    pub fn event(self) -> Event {
        Event {
            kind: self.kind(),
            id: self.id(),
            value: self.value(),
        }
    }

    /// Parses a reserved `video.*` event; `None` for any other event or a bad value: an id above `u16::MAX`, a
    /// seek frame outside `0..=MAX_VIDEO_FRAMES - 1`, `looping` not 0 or 1, a volume above 255, or a non-zero
    /// value on a valueless kind (`pause`, `resume`, `stop`). Every valid `VideoCmd` encodes and decodes as the
    /// same value.
    pub fn from_event(event: Event) -> Option<VideoCmd> {
        let id = event.id;
        let video = VideoId(u16::try_from(id).ok()?);
        let value = event.value;
        let flag = || match value {
            0 => Some(false),
            1 => Some(true),
            _ => None,
        };
        match event.kind {
            "video.play" => Some(VideoCmd::Play {
                video,
                looping: flag()?,
            }),
            "video.pause" if value == 0 => Some(VideoCmd::Pause { video }),
            "video.resume" if value == 0 => Some(VideoCmd::Resume { video }),
            "video.stop" if value == 0 => Some(VideoCmd::Stop { video }),
            "video.seek" => {
                let frame = u32::try_from(value)
                    .ok()
                    .filter(|f| *f < MAX_VIDEO_FRAMES)?;
                Some(VideoCmd::Seek { video, frame })
            }
            "video.volume" => {
                let volume = u8::try_from(value).ok()?;
                Some(VideoCmd::Volume { video, volume })
            }
            _ => None,
        }
    }
}

/// One clip's static metadata, generated by `cargo xtask assets` into the game's `src/videos.rs`. The file
/// itself is never embedded; `file` is relative to the videos folder.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ClipMeta {
    /// The clip's index in its set.
    pub id: VideoId,
    /// The clip's generated name.
    pub name: &'static str,
    /// Relative path under the videos root folder, with `/` separators and no `..`, for example `intro.ogv`.
    pub file: &'static str,
    /// Display width in pixels.
    pub width: u16,
    /// Display height in pixels.
    pub height: u16,
    /// Frame rate numerator.
    pub fps_num: u32,
    /// Frame rate denominator.
    pub fps_den: u32,
    /// Display frames, including Theora duplicate-frame packets.
    pub frames: u32,
    /// Audio sample rate in Hz, 0 for a silent clip.
    pub audio_rate: u32,
    /// 0 (silent), 1 (mono) or 2 (stereo).
    pub audio_channels: u8,
    /// Stereo frames in the sound track from the Vorbis last granule, 0 for a silent clip.
    pub audio_frames: u64,
    /// The bus the sound track plays on.
    pub bus: VideoBus,
    /// Clip gain, 0 to 255; 255 plays at the file's own level.
    pub volume: u8,
    /// Caption cues in display-frame order.
    pub captions: &'static [CaptionCue],
    /// The clip's license.
    pub license: &'static str,
    /// Who made the clip.
    pub attribution: &'static str,
    /// Lowercase hex SHA-256 of the `.ogv` file.
    pub sha256: &'static str,
    /// File length in bytes.
    pub bytes: u32,
}

/// A clip's play position at one tick: the frame to show, loops completed and whether it ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Playhead {
    /// The display frame to show, 0 to `frames - 1`.
    pub frame: u32,
    /// Whole loops completed before the tick (0 for a non-looping clip).
    pub loops: u32,
    /// True from the clip's end tick onward for a non-looping clip; always false for a looping clip.
    pub ended: bool,
}

/// The game's clips in `VideoId` order, generated as a `static` in `src/videos.rs`.
#[derive(Clone, Copy, Debug)]
pub struct VideoSet {
    clips: &'static [ClipMeta],
}

impl VideoSet {
    /// No clips at all: the default for a game without video.
    pub const EMPTY: VideoSet = VideoSet { clips: &[] };

    /// A set over `clips`, which are in name order so each entry's id is its index.
    pub const fn new(clips: &'static [ClipMeta]) -> VideoSet {
        VideoSet { clips }
    }

    /// Number of clips.
    pub const fn len(&self) -> usize {
        self.clips.len()
    }

    /// Whether the set holds no clips.
    pub const fn is_empty(&self) -> bool {
        self.clips.is_empty()
    }

    /// `clips[id.0]` when it exists and its `id` equals `id`; `None` otherwise, so a hand-built table with a
    /// mismatched id never aliases a clip.
    pub fn get(&self, id: VideoId) -> Option<&'static ClipMeta> {
        let clip = self.clips.get(usize::from(id.0))?;
        (clip.id == id).then_some(clip)
    }

    /// The clip called `name`; the generated table is sorted by name.
    pub fn by_name(&self, name: &str) -> Option<&'static ClipMeta> {
        self.clips.iter().find(|clip| clip.name == name)
    }

    /// Every clip, in table order.
    pub fn iter(&self) -> impl Iterator<Item = &'static ClipMeta> {
        self.clips.iter()
    }
}

impl ClipMeta {
    /// The unfolded frame offset at `elapsed_ticks` since the clip's segment started:
    /// `floor(elapsed_ticks * fps_num / (r * fps_den))` with `r = tick_rate.max(1)`, computed in `u128` and
    /// saturated to `u32`. It stays raw (not clamped to `frames - 1`); callers clamp through [`ClipMeta::playhead`].
    pub fn frame_at(&self, elapsed_ticks: u32, tick_rate: u32) -> u32 {
        if self.fps_den == 0 {
            return 0;
        }
        let r = u128::from(tick_rate.max(1));
        let elapsed = u128::from(elapsed_ticks);
        let frames = elapsed * u128::from(self.fps_num) / (r * u128::from(self.fps_den));
        frames.min(u128::from(u32::MAX)) as u32
    }

    /// The first tick offset that shows `frame`: `ceil(frame * r * fps_den / fps_num)` with
    /// `r = tick_rate.max(1)`, computed in `u128` and saturated to `u32`.
    pub fn ticks_at_frame(&self, frame: u32, tick_rate: u32) -> u32 {
        if self.fps_num == 0 {
            return 0;
        }
        let r = u128::from(tick_rate.max(1));
        let scaled = u128::from(frame) * r * u128::from(self.fps_den);
        let ticks = scaled.div_ceil(u128::from(self.fps_num));
        ticks.min(u128::from(u32::MAX)) as u32
    }

    /// The clip's duration in ticks: `ticks_at_frame(frames, tick_rate)`. It is the end tick offset of a
    /// non-looping clip started at tick `s`, so the clip's last frame shows up to tick `s + ticks - 1`.
    pub fn ticks(&self, tick_rate: u32) -> u32 {
        self.ticks_at_frame(self.frames, tick_rate)
    }

    /// The playhead at `tick` of a clip whose current segment started at `start_tick` on `start_frame` with
    /// `loops` whole loops already complete; `looping` wraps instead of ending. `start_frame` is clamped to
    /// `frames - 1` first for both looping and non-looping clips, and a looping clip then wraps the sum
    /// modulo `frames` as it advances.
    pub fn playhead(
        &self,
        start_tick: u32,
        start_frame: u32,
        loops: u32,
        tick: u32,
        tick_rate: u32,
        looping: bool,
    ) -> Playhead {
        if self.frames == 0 {
            return Playhead {
                frame: 0,
                loops: if looping { loops } else { 0 },
                ended: !looping,
            };
        }
        let last = self.frames - 1;
        let start = start_frame.min(last);
        let elapsed = tick.saturating_sub(start_tick);
        let advance = u64::from(self.frame_at(elapsed, tick_rate));
        let total = u64::from(start) + advance;
        let frames = u64::from(self.frames);
        if looping {
            let whole = (total / frames).min(u64::from(u32::MAX)) as u32;
            Playhead {
                frame: (total % frames) as u32,
                loops: loops.saturating_add(whole),
                ended: false,
            }
        } else {
            Playhead {
                frame: total.min(u64::from(last)) as u32,
                loops: 0,
                ended: total >= frames,
            }
        }
    }

    /// The clip's audio sample position (in `audio_rate` stereo frames) at `elapsed_ticks` since the segment
    /// started: `floor(elapsed_ticks * audio_rate / tick_rate.max(1))` in `u64`, 0 for a silent clip. Frame
    /// rate does not appear: audio runs on the tick clock at the clip's sample rate.
    pub fn audio_frame_at(&self, elapsed_ticks: u32, tick_rate: u32) -> u64 {
        let r = u64::from(tick_rate.max(1));
        u64::from(elapsed_ticks) * u64::from(self.audio_rate) / r
    }

    /// The audio sample of a display frame: `audio_frame_at(ticks_at_frame(frame, tick_rate), tick_rate)`,
    /// with `frame` clamped to `frames - 1`.
    pub fn sample_at_frame(&self, frame: u32, tick_rate: u32) -> u64 {
        let clamped = frame.min(self.frames.saturating_sub(1));
        self.audio_frame_at(self.ticks_at_frame(clamped, tick_rate), tick_rate)
    }

    /// The caption cues active at `frame`: those with `from <= frame < to`, in table order; a frame at or past
    /// `frames` has none. The generated tables are sorted by `from` without overlap, so at most one cue is
    /// active; should a hand-built table overlap, the contiguous run of active cues from the first active one
    /// is returned.
    pub fn captions_at(&self, frame: u32) -> &'static [CaptionCue] {
        if frame >= self.frames {
            return &[];
        }
        let cues = self.captions;
        let Some(first) = cues
            .iter()
            .position(|cue| cue.from <= frame && frame < cue.to)
        else {
            return &[];
        };
        let mut end = first + 1;
        while end < cues.len() && cues[end].from <= frame && frame < cues[end].to {
            end += 1;
        }
        &cues[first..end]
    }

    /// The clip's duration in whole milliseconds for menus and logs: `frames * 1000 * fps_den / fps_num`.
    pub fn duration_ms(&self) -> u32 {
        if self.fps_num == 0 {
            return 0;
        }
        let ms =
            u128::from(self.frames) * 1000 * u128::from(self.fps_den) / u128::from(self.fps_num);
        ms.min(u128::from(u32::MAX)) as u32
    }
}
