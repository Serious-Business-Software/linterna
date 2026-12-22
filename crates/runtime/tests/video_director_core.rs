//! VP-24: the director turns `video.*` events into playheads, one end notice, audio commands and captions.

use game::Event;
use game::video::{CaptionCue, ClipMeta, Playhead, VideoBus, VideoCmd, VideoId, VideoSet};
use runtime::video::{VideoAudio, VideoDirector, VideoNotice, VideoTick};

const CUES: &[CaptionCue] = &[CaptionCue {
    from: 0,
    to: 12,
    text: "Hello",
}];

const fn clip(id: u16, name: &'static str, audio_frames: u64) -> ClipMeta {
    ClipMeta {
        id: VideoId(id),
        name,
        file: "x.ogv",
        width: 16,
        height: 16,
        fps_num: 24,
        fps_den: 1,
        frames: 48,
        audio_rate: if audio_frames == 0 { 0 } else { 48_000 },
        audio_channels: if audio_frames == 0 { 0 } else { 2 },
        audio_frames,
        bus: VideoBus::Music,
        volume: 255,
        captions: CUES,
        license: "CC0",
        attribution: "test",
        sha256: "",
        bytes: 1,
    }
}

static CLIPS: [ClipMeta; 3] = [
    clip(0, "a", 96_000),
    clip(1, "b", 30_000),
    clip(2, "silent", 0),
];
static SET: VideoSet = VideoSet::new(&CLIPS);
const A: VideoId = VideoId(0);
const B: VideoId = VideoId(1);
const SILENT: VideoId = VideoId(2);

fn director() -> VideoDirector {
    VideoDirector::new(&SET, 60)
}

fn at(director: &mut VideoDirector, tick: u32, cmds: &[VideoCmd]) -> VideoTick {
    let events: Vec<Event> = cmds.iter().map(|cmd| cmd.event()).collect();
    director.after_tick(&events, tick)
}

fn play(video: VideoId, looping: bool) -> VideoCmd {
    VideoCmd::Play { video, looping }
}

#[test]
fn a_play_follows_the_clip_timeline_and_ends_once() {
    let mut d = director();
    assert_eq!(d.playhead(A, 0), None);
    let tick = at(&mut d, 10, &[play(A, false)]);
    let start = VideoAudio::Start {
        video: A,
        looping: false,
    };
    assert_eq!(tick.audio, [start]);
    assert_eq!(tick.captions, ["Hello"]);
    for t in 11..130 {
        let tick = at(&mut d, t, &[]);
        assert!(tick.notices.is_empty() && tick.audio.is_empty(), "{t}");
        let expected = CLIPS[0].playhead(10, 0, 0, t, 60, false);
        assert_eq!(d.playhead(A, t), Some(expected));
        assert_eq!(d.active(t), [(A, expected.frame)]);
    }
    let end = at(&mut d, 130, &[]);
    assert_eq!(end.notices, [VideoNotice::Ended { video: A }]);
    assert_eq!(end.audio, [VideoAudio::Stop { video: A }]);
    assert!(end.captions.is_empty() && d.active(130).is_empty());
    assert_eq!(d.playhead(A, 130).map(|p| p.ended), Some(true));
    assert_eq!(at(&mut d, 131, &[]), VideoTick::default());
}

#[test]
fn a_restart_at_the_end_still_ends_and_a_stop_there_does_not() {
    let mut d = director();
    at(&mut d, 10, &[play(A, false), play(B, false)]);
    for t in 11..130 {
        at(&mut d, t, &[]);
    }
    let tick = at(&mut d, 130, &[play(A, false), VideoCmd::Stop { video: B }]);
    assert_eq!(tick.notices, [VideoNotice::Ended { video: A }]);
    assert_eq!(d.playhead(B, 130), None);
    assert_eq!(d.active(130), [(A, 0)]);
    let audio = [
        VideoAudio::Stop { video: A },
        VideoAudio::Start {
            video: A,
            looping: false,
        },
        VideoAudio::Stop { video: B },
    ];
    assert_eq!(tick.audio, audio);
}

#[test]
fn pause_freezes_and_resume_and_seek_anchor_frame_and_sample() {
    let mut d = director();
    at(&mut d, 0, &[play(A, false)]);
    let paused = at(&mut d, 30, &[VideoCmd::Pause { video: A }]);
    assert_eq!(paused.audio, [VideoAudio::Pause { video: A }]);
    let frozen = d.playhead(A, 30).unwrap();
    assert_eq!(frozen.frame, 12);
    assert_eq!(d.playhead(A, 500), Some(frozen));
    assert_eq!(at(&mut d, 500, &[]), VideoTick::default());
    let resumed = at(&mut d, 600, &[VideoCmd::Resume { video: A }]);
    let resume = VideoAudio::Resume {
        video: A,
        sample: 24_000,
    };
    assert_eq!(resumed.audio, [resume]);
    assert_eq!(d.playhead(A, 630).unwrap().frame, 24);
    let seek = VideoCmd::Seek {
        video: A,
        frame: 999,
    };
    let sought = at(&mut d, 640, &[seek]);
    let to = VideoAudio::Seek {
        video: A,
        sample: CLIPS[0].sample_at_frame(47, 60),
    };
    assert_eq!(sought.audio, [to]);
    assert_eq!(d.playhead(A, 640).unwrap().frame, 47);
    let end = at(&mut d, 643, &[]);
    assert_eq!(end.notices, [VideoNotice::Ended { video: A }]);
}

#[test]
fn a_seek_before_play_is_paused_until_resume() {
    let mut d = director();
    let ignored = [
        VideoCmd::Pause { video: A },
        VideoCmd::Resume { video: A },
        VideoCmd::Stop { video: A },
        VideoCmd::Volume {
            video: A,
            volume: 9,
        },
    ];
    assert_eq!(at(&mut d, 1, &ignored), VideoTick::default());
    let seek = VideoCmd::Seek {
        video: A,
        frame: 24,
    };
    at(&mut d, 2, &[seek]);
    let held = Playhead {
        frame: 24,
        loops: 0,
        ended: false,
    };
    assert_eq!(d.playhead(A, 90), Some(held));
    at(&mut d, 100, &[VideoCmd::Resume { video: A }]);
    assert_eq!(d.playhead(A, 130).unwrap().frame, 36);
}

#[test]
fn a_loop_never_ends_and_wraps_its_audio_without_seeking() {
    let mut d = director();
    at(&mut d, 0, &[play(B, true), play(SILENT, false)]);
    for t in 1..400 {
        let tick = at(&mut d, t, &[]);
        assert!(tick.audio.is_empty(), "no seek per wrap, none for silence");
    }
    let quiet = at(
        &mut d,
        400,
        &[
            VideoCmd::Pause { video: B },
            VideoCmd::Volume {
                video: B,
                volume: 7,
            },
            VideoCmd::Stop { video: SILENT },
        ],
    );
    let volume = VideoAudio::Volume {
        video: B,
        volume: 7,
    };
    assert_eq!(quiet.audio, [VideoAudio::Pause { video: B }, volume]);
    let resumed = at(&mut d, 401, &[VideoCmd::Resume { video: B }]);
    let resume = VideoAudio::Resume {
        video: B,
        sample: 320_000 % 30_000,
    };
    assert_eq!(resumed.audio, [resume]);
    assert_eq!(d.playhead(B, 401).unwrap().loops, 3);
}

#[test]
fn the_same_line_from_two_clips_shows_once() {
    let mut d = director();
    let tick = at(&mut d, 0, &[play(A, false), play(B, false)]);
    assert_eq!(tick.captions, ["Hello"]);
}
