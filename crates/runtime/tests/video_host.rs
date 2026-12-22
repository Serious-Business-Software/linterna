//! VP-27a: the host side of a tick: the director, the worker's requests, failures once each, and the audio
//! commands on the player.

use std::time::{Duration, Instant};

use audio::{AudioCommand, AudioConfig, AudioPlayer, Bus, DirectedCmd, NullBackend};
use game::Event;
use game::video::{ClipMeta, VideoBus, VideoCmd, VideoId, VideoSet};
use runtime::video::{VideoHost, VideoNotice, VideoTick};

const VIDEOS_DIR: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../samples/videos");

const fn clip(id: u16, name: &'static str, file: &'static str) -> ClipMeta {
    ClipMeta {
        id: VideoId(id),
        name,
        file,
        width: 320,
        height: 180,
        fps_num: 24,
        fps_den: 1,
        frames: 48,
        audio_rate: 48_000,
        audio_channels: 2,
        audio_frames: 96_000,
        bus: VideoBus::Music,
        volume: 255,
        captions: &[],
        license: "CC0-1.0",
        attribution: "Linterna",
        sha256: "7e4ccc98840e19bf290c37d70a0969c2fc086b52c30e2ac4ae0b5113d4a6d277",
        bytes: 25_476,
    }
}

static CLIPS: [ClipMeta; 2] = [clip(0, "a", "intro.ogv"), clip(1, "gone", "gone.ogv")];
static SET: VideoSet = VideoSet::new(&CLIPS);
const A: VideoId = VideoId(0);
const GONE: VideoId = VideoId(1);

type Player = AudioPlayer<NullBackend>;

fn setup() -> (VideoHost, Player) {
    let host = VideoHost::new(Some(VIDEOS_DIR.as_ref()), &SET, 60);
    let audio = AudioPlayer::new(NullBackend::recording(), AudioConfig::default());
    (host, audio)
}

fn tick(host: &mut VideoHost, audio: &mut Player, at: u32, cmds: &[VideoCmd]) -> VideoTick {
    let events: Vec<Event> = cmds.iter().map(|cmd| cmd.event()).collect();
    let out = host.after_tick(&events, at);
    host.play(&out.audio, audio);
    out
}

/// The directed commands recorded since `seen`, for voice 0.
fn directed(audio: &Player, seen: &mut usize) -> Vec<DirectedCmd> {
    let all = audio.backend().commands();
    let new = all[*seen..].iter().map(|command| match command {
        AudioCommand::Directed { id: 0, cmd } => *cmd,
        other => panic!("unexpected {other:?}"),
    });
    let new = new.collect();
    *seen = all.len();
    new
}

fn wait(what: &str, mut done: impl FnMut() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(20);
    while !done() {
        assert!(Instant::now() < deadline, "{what}");
        std::thread::sleep(Duration::from_millis(2));
    }
}

#[test]
fn commands_reach_the_player_and_the_worker() {
    let (mut host, mut audio) = setup();
    let mut seen = audio.backend().commands().len();
    let play = VideoCmd::Play {
        video: A,
        looping: false,
    };
    let start = DirectedCmd::Start {
        bus: Bus::Music,
        volume: 1.0,
        looping: false,
    };
    tick(&mut host, &mut audio, 0, &[play]);
    assert_eq!(directed(&audio, &mut seen), [start]);
    let source = host.source(A).unwrap();
    wait("the worker fills the voice", || source.buffered() > 0);
    tick(&mut host, &mut audio, 30, &[VideoCmd::Pause { video: A }]);
    assert_eq!(directed(&audio, &mut seen), [DirectedCmd::Pause]);
    tick(&mut host, &mut audio, 40, &[VideoCmd::Resume { video: A }]);
    let resumed = [DirectedCmd::Seek(24_000), DirectedCmd::Resume];
    assert_eq!(directed(&audio, &mut seen), resumed);
    let seek = VideoCmd::Seek {
        video: A,
        frame: 24,
    };
    tick(&mut host, &mut audio, 50, &[seek]);
    assert_eq!(directed(&audio, &mut seen), [DirectedCmd::Seek(48_000)]);
    tick(&mut host, &mut audio, 45, &[]);
    let resync = directed(&audio, &mut seen);
    assert_eq!(resync, [DirectedCmd::Stop, start]);
    assert_eq!(host.source(A).unwrap().origin_sample(), 28_000);
    tick(&mut host, &mut audio, 46, &[VideoCmd::Stop { video: A }]);
    assert_eq!(directed(&audio, &mut seen), [DirectedCmd::Stop]);
    assert!(host.source(A).is_none());
    tick(&mut host, &mut audio, 47, &[seek]);
    assert_eq!(directed(&audio, &mut seen), [start, DirectedCmd::Pause]);
    host.reset(&mut audio);
    assert_eq!(directed(&audio, &mut seen), [DirectedCmd::Stop]);
    assert!(host.upcoming(47).is_empty());
}

#[test]
fn the_next_frames_of_each_playing_clip_are_asked_for() {
    let (mut host, mut audio) = setup();
    let play = VideoCmd::Play {
        video: A,
        looping: false,
    };
    tick(&mut host, &mut audio, 0, &[play]);
    assert_eq!(host.upcoming(40), [(A, 16), (A, 17), (A, 18)]);
    wait("frames are prepared", || {
        host.frames().get(A, 0).is_some() && host.upcoming(0)[0] == (A, 0)
    });
}

#[test]
fn a_clip_fails_once_whoever_notices() {
    let (mut host, mut audio) = setup();
    let ghost = VideoId(9);
    let bogus = VideoCmd::Play {
        video: ghost,
        looping: false,
    };
    assert!(host.frames().get(ghost, 0).is_none());
    assert!(host.frames().get(GONE, 0).is_none());
    let first = tick(&mut host, &mut audio, 0, &[bogus]);
    let failed: Vec<VideoId> = first
        .notices
        .iter()
        .map(|n| match n {
            VideoNotice::Failed { video, .. } => *video,
            other => panic!("unexpected {other:?}"),
        })
        .collect();
    assert_eq!(failed, [ghost, GONE]);
    assert!(tick(&mut host, &mut audio, 1, &[bogus]).notices.is_empty());
    host.reset(&mut audio);
    assert!(host.frames().get(GONE, 0).is_none());
    assert_eq!(tick(&mut host, &mut audio, 2, &[]).notices.len(), 1);
}
