//! The presentation state of a game's clips, driven only by its recorded `video.*` events: integer anchors,
//! one end notice, the audio commands and the caption lines of each tick. It decodes nothing.

use std::collections::BTreeSet;

use game::Event;
use game::video::{ClipMeta, Playhead, VideoCmd, VideoId, VideoSet};

/// What the host reports once; the game never receives it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum VideoNotice {
    /// A non-looping clip reached its end.
    Ended { video: VideoId },
    /// A clip cannot be played.
    Failed { video: VideoId, error: String },
}

/// What the audio player should do for one clip.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum VideoAudio {
    /// Play from sample 0, replacing any voice of the clip.
    Start { video: VideoId, looping: bool },
    /// Freeze the voice.
    Pause { video: VideoId },
    /// Seek to `sample` and continue.
    Resume { video: VideoId, sample: u64 },
    /// Jump to `sample`, keeping the running or paused state.
    Seek { video: VideoId, sample: u64 },
    /// Replace the clip's voice with one at `sample`, paused unless `running`.
    Resync {
        video: VideoId,
        sample: u64,
        running: bool,
        looping: bool,
    },
    /// Change whether the voice loops.
    Loop { video: VideoId, looping: bool },
    /// Set the clip's gain, 0 to 255.
    Volume { video: VideoId, volume: u8 },
    /// End the voice.
    Stop { video: VideoId },
}

/// One tick's output.
#[derive(Clone, Default, Debug, PartialEq, Eq)]
pub struct VideoTick {
    /// Ends and failures.
    pub notices: Vec<VideoNotice>,
    /// Audio commands, in order.
    pub audio: Vec<VideoAudio>,
    /// The caption lines showing at the tick.
    pub captions: Vec<String>,
}

/// One clip's anchor: where it was at `start_tick`.
#[derive(Clone, Copy)]
struct Anchor {
    meta: &'static ClipMeta,
    start_tick: u32,
    start_frame: u32,
    start_sample: u64,
    loops: u32,
    running: bool,
    looping: bool,
    volume: u8,
    ended_reported: bool,
}

impl Anchor {
    fn playhead(&self, tick: u32, rate: u32) -> Playhead {
        if !self.running {
            return Playhead {
                frame: self.start_frame,
                loops: self.loops,
                ended: false,
            };
        }
        let (start, frame) = (self.start_tick, self.start_frame);
        self.meta
            .playhead(start, frame, self.loops, tick, rate, self.looping)
    }

    fn sample(&self, tick: u32, rate: u32) -> u64 {
        let elapsed = tick.saturating_sub(self.start_tick);
        let advance = match self.running {
            true => self.meta.audio_frame_at(elapsed, rate),
            false => 0,
        };
        let sample = self.start_sample.saturating_add(advance);
        match self.meta.audio_frames {
            0 => 0,
            frames if self.looping => sample % frames,
            frames => sample.min(frames),
        }
    }
}

/// The id of a clip that makes sound.
fn voice(clip: &Anchor) -> Option<VideoId> {
    (clip.meta.audio_frames > 0).then_some(clip.meta.id)
}

/// The commands of one tick.
type Logged = (u32, Vec<VideoCmd>);

/// One playhead per clip, kept in the order their current plays started.
pub struct VideoDirector {
    set: &'static VideoSet,
    tick_rate: u32,
    clips: Vec<Anchor>,
    /// Every tick that had video commands, in order.
    log: Vec<Logged>,
    /// The last question and its answer.
    last: Option<(Logged, VideoTick)>,
    unknown: BTreeSet<VideoId>,
}

impl VideoDirector {
    /// A director with nothing playing.
    pub fn new(set: &'static VideoSet, tick_rate: u32) -> VideoDirector {
        VideoDirector {
            set,
            tick_rate,
            clips: Vec::new(),
            log: Vec::new(),
            last: None,
            unknown: BTreeSet::new(),
        }
    }

    /// The playhead of `video` at `tick`; `None` before a play or seek and after a stop.
    pub fn playhead(&self, video: VideoId, tick: u32) -> Option<Playhead> {
        let clip = self.clips.iter().find(|c| c.meta.id == video)?;
        Some(clip.playhead(tick, self.tick_rate))
    }

    /// The clips showing at `tick` and the frame of each, in play order.
    pub fn active(&self, tick: u32) -> Vec<(VideoId, u32)> {
        self.clips
            .iter()
            .filter_map(|c| {
                let head = c.playhead(tick, self.tick_rate);
                (!head.ended).then_some((c.meta.id, head.frame))
            })
            .collect()
    }

    /// Applies the events of state tick `tick`. A tick at or before the last one asked (a rewind or a replay
    /// seek) rebuilds from the log and re-syncs every voice; the very same question gets the same answer.
    pub fn after_tick(&mut self, events: &[Event], tick: u32) -> VideoTick {
        let cmds: Vec<VideoCmd> = events
            .iter()
            .filter_map(|e| VideoCmd::from_event(*e))
            .collect();
        let asked = (tick, cmds);
        let rebuild = match &self.last {
            Some((last, out)) if *last == asked => return out.clone(),
            Some((last, _)) => tick <= last.0,
            None => false,
        };
        let voiced: Vec<VideoId> = self.clips.iter().filter_map(voice).collect();
        if rebuild {
            self.rebuild(tick);
        }
        let mut out = VideoTick::default();
        self.end(&asked.1, tick, &mut out);
        for &cmd in &asked.1 {
            self.apply(cmd, tick, &mut out);
        }
        if rebuild {
            self.resync(&voiced, tick, &mut out);
        }
        out.captions = self.captions(tick);
        if !asked.1.is_empty() {
            self.log.push(asked.clone());
        }
        self.last = Some((asked, out.clone()));
        out
    }

    /// Forgets everything: a restarted session, a reloaded config or a loaded save.
    pub fn reset(&mut self) {
        self.clips.clear();
        self.log.clear();
        self.last = None;
        self.unknown.clear();
    }

    /// Replays the log before `tick`.
    fn rebuild(&mut self, tick: u32) {
        let mut log = std::mem::take(&mut self.log);
        log.retain(|entry| entry.0 < tick);
        self.clips.clear();
        self.unknown.clear();
        for (at, cmds) in &log {
            for &cmd in cmds {
                self.apply(cmd, *at, &mut VideoTick::default());
            }
        }
        let (before, rate) = (tick.saturating_sub(1), self.tick_rate);
        for clip in &mut self.clips {
            clip.ended_reported = clip.playhead(before, rate).ended;
        }
        self.log = log;
    }

    /// Stops the voices of clips that are gone and replaces those of the clips showing.
    fn resync(&self, voiced: &[VideoId], tick: u32, out: &mut VideoTick) {
        for &video in voiced {
            if !self.clips.iter().any(|c| c.meta.id == video) {
                out.audio.push(VideoAudio::Stop { video });
            }
        }
        for clip in &self.clips {
            let Some(video) = voice(clip) else {
                continue;
            };
            if clip.playhead(tick, self.tick_rate).ended {
                continue;
            }
            out.audio.push(VideoAudio::Resync {
                video,
                sample: clip.sample(tick, self.tick_rate),
                running: clip.running,
                looping: clip.looping,
            });
            if clip.volume != 255 {
                let volume = clip.volume;
                out.audio.push(VideoAudio::Volume { video, volume });
            }
        }
    }

    /// Reports the clips that ran out before this tick's commands.
    fn end(&mut self, cmds: &[VideoCmd], tick: u32, out: &mut VideoTick) {
        for clip in &mut self.clips {
            let video = clip.meta.id;
            if clip.ended_reported || !clip.playhead(tick, self.tick_rate).ended {
                continue;
            }
            if cmds.contains(&VideoCmd::Stop { video }) {
                continue;
            }
            clip.ended_reported = true;
            out.notices.push(VideoNotice::Ended { video });
            if clip.meta.audio_frames > 0 {
                out.audio.push(VideoAudio::Stop { video });
            }
        }
    }

    fn apply(&mut self, cmd: VideoCmd, tick: u32, out: &mut VideoTick) {
        let rate = self.tick_rate;
        let Ok(video) = u16::try_from(cmd.id()).map(VideoId) else {
            return;
        };
        let Some(meta) = self.set.get(video) else {
            if self.unknown.insert(video) {
                let error = format!("unknown video id {}", video.0);
                out.notices.push(VideoNotice::Failed { video, error });
            }
            return;
        };
        let at = self.clips.iter().position(|c| c.meta.id == video);
        let fresh = Anchor {
            meta,
            start_tick: tick,
            start_frame: 0,
            start_sample: 0,
            loops: 0,
            running: false,
            looping: false,
            volume: 255,
            ended_reported: false,
        };
        let clip = at.map(|at| &mut self.clips[at]);
        let audio = match (cmd, clip) {
            (VideoCmd::Play { looping, .. }, _) => {
                if let Some(at) = at {
                    self.clips.remove(at);
                }
                self.clips.push(Anchor {
                    running: true,
                    looping,
                    ..fresh
                });
                Some(VideoAudio::Start { video, looping })
            }
            (VideoCmd::Seek { frame, .. }, clip) => {
                let frame = frame.min(meta.frames.saturating_sub(1));
                let old = clip.as_deref().copied().unwrap_or(fresh);
                let new = Anchor {
                    start_tick: tick,
                    start_frame: frame,
                    start_sample: meta.sample_at_frame(frame, rate),
                    loops: old.playhead(tick, rate).loops,
                    ended_reported: false,
                    ..old
                };
                let sample = new.start_sample;
                match clip {
                    Some(clip) => *clip = new,
                    None => self.clips.push(new),
                }
                Some(VideoAudio::Seek { video, sample })
            }
            (VideoCmd::Stop { .. }, Some(_)) => {
                self.clips.retain(|c| c.meta.id != video);
                Some(VideoAudio::Stop { video })
            }
            (VideoCmd::Pause { .. }, Some(clip)) => {
                let head = clip.playhead(tick, rate);
                (clip.running && !head.ended).then(|| {
                    clip.start_sample = clip.sample(tick, rate);
                    (clip.start_frame, clip.loops) = (head.frame, head.loops);
                    clip.running = false;
                    VideoAudio::Pause { video }
                })
            }
            (VideoCmd::Resume { .. }, Some(clip)) => (!clip.running).then(|| {
                (clip.start_tick, clip.running) = (tick, true);
                let sample = clip.start_sample;
                VideoAudio::Resume { video, sample }
            }),
            (VideoCmd::Volume { volume, .. }, Some(clip)) => {
                clip.volume = volume;
                Some(VideoAudio::Volume { video, volume })
            }
            (_, None) => None,
        };
        if meta.audio_frames > 0 {
            out.audio.extend(audio);
        }
    }

    fn captions(&self, tick: u32) -> Vec<String> {
        let mut lines: Vec<String> = Vec::new();
        for clip in &self.clips {
            let head = clip.playhead(tick, self.tick_rate);
            if head.ended {
                continue;
            }
            for cue in clip.meta.captions_at(head.frame) {
                if !cue.text.is_empty() && !lines.iter().any(|line| line == cue.text) {
                    lines.push(cue.text.to_string());
                }
            }
        }
        lines
    }
}
