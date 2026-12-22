//! VP-25: a director asked about an earlier tick rebuilds from its own log, and unknown clips are reported once.

use game::Event;
use game::video::{ClipMeta, VideoBus, VideoCmd, VideoId, VideoSet};
use runtime::video::{VideoAudio, VideoDirector, VideoNotice, VideoTick};

const fn clip(id: u16, name: &'static str) -> ClipMeta {
    ClipMeta {
        id: VideoId(id),
        name,
        file: "x.ogv",
        width: 16,
        height: 16,
        fps_num: 24,
        fps_den: 1,
        frames: 48,
        audio_rate: 48_000,
        audio_channels: 2,
        audio_frames: 96_000,
        bus: VideoBus::Music,
        volume: 255,
        captions: &[],
        license: "CC0",
        attribution: "test",
        sha256: "",
        bytes: 1,
    }
}

static CLIPS: [ClipMeta; 2] = [clip(0, "a"), clip(1, "b")];
static SET: VideoSet = VideoSet::new(&CLIPS);
const A: VideoId = VideoId(0);
const B: VideoId = VideoId(1);

fn at(director: &mut VideoDirector, tick: u32, cmds: &[VideoCmd]) -> VideoTick {
    let events: Vec<Event> = cmds.iter().map(|cmd| cmd.event()).collect();
    director.after_tick(&events, tick)
}

fn play(video: VideoId) -> VideoCmd {
    VideoCmd::Play {
        video,
        looping: false,
    }
}

fn resync(video: VideoId, sample: u64, running: bool) -> VideoAudio {
    VideoAudio::Resync {
        video,
        sample,
        running,
        looping: false,
    }
}

/// `a` plays from tick 0 with volume 9, `b` from tick 60; run through tick 200.
fn run() -> VideoDirector {
    let mut d = VideoDirector::new(&SET, 60);
    let volume = VideoCmd::Volume {
        video: A,
        volume: 9,
    };
    at(&mut d, 0, &[play(A), volume]);
    for tick in 1..=200 {
        let cmds = if tick == 60 { vec![play(B)] } else { vec![] };
        at(&mut d, tick, &cmds);
    }
    d
}

#[test]
fn an_earlier_tick_rebuilds_and_resyncs_the_voices() {
    let mut d = run();
    let back = at(&mut d, 90, &[]);
    assert!(back.notices.is_empty());
    let volume = VideoAudio::Volume {
        video: A,
        volume: 9,
    };
    let audio = [resync(A, 72_000, true), volume, resync(B, 24_000, true)];
    assert_eq!(back.audio, audio);
    assert_eq!(at(&mut d, 90, &[]), back, "the same question twice");
    assert_eq!(d.active(90), [(A, 36), (B, 12)]);
    let end = at(&mut d, 120, &[]);
    assert_eq!(end.notices, [VideoNotice::Ended { video: A }]);
}

#[test]
fn a_rewind_past_a_play_stops_its_voice() {
    let mut d = run();
    at(&mut d, 90, &[]);
    let back = at(&mut d, 30, &[VideoCmd::Pause { video: A }]);
    let stop = VideoAudio::Stop { video: B };
    let pause = VideoAudio::Pause { video: A };
    let volume = VideoAudio::Volume {
        video: A,
        volume: 9,
    };
    assert_eq!(back.audio, [pause, stop, resync(A, 24_000, false), volume]);
    assert_eq!(d.playhead(B, 30), None);
}

#[test]
fn an_end_already_reported_stays_reported_after_a_rebuild() {
    let mut d = run();
    for (tick, ended) in [(121, false), (120, true), (119, false)] {
        let out = at(&mut d, tick, &[]);
        let expected = ended.then_some(VideoNotice::Ended { video: A });
        assert_eq!(out.notices, Vec::from_iter(expected), "tick {tick}");
    }
}

#[test]
fn an_unknown_clip_fails_once_until_the_timeline_changes() {
    let mut d = VideoDirector::new(&SET, 60);
    let ghost = VideoId(7);
    let failed = VideoNotice::Failed {
        video: ghost,
        error: "unknown video id 7".to_string(),
    };
    let first = at(&mut d, 5, &[play(ghost), play(ghost)]);
    assert_eq!(first.notices, std::slice::from_ref(&failed));
    assert!(at(&mut d, 6, &[play(ghost)]).notices.is_empty());
    assert!(at(&mut d, 6, &[]).notices.is_empty(), "rebuilt from 5");
    assert_eq!(at(&mut d, 2, &[play(ghost)]).notices, [failed]);
}

#[test]
fn reset_forgets_the_log() {
    let mut d = run();
    d.reset();
    assert_eq!(at(&mut d, 30, &[]), VideoTick::default());
    assert!(d.active(30).is_empty());
}
