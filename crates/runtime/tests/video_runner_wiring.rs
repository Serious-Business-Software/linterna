//! VP-27b: what the window does with video after each step, with or without sound.

use audio::captions::Captions;
use audio::{AudioConfig, AudioPlayer, NullBackend};
use game::Event;
use game::video::{CaptionCue, ClipMeta, VideoBus, VideoCmd, VideoId, VideoSet};
use runtime::video::VideoHost;

const CUES: &[CaptionCue] = &[CaptionCue {
    from: 0,
    to: 48,
    text: "Hello",
}];

static CLIPS: [ClipMeta; 1] = [ClipMeta {
    id: VideoId(0),
    name: "a",
    file: "gone.ogv",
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
    captions: CUES,
    license: "CC0",
    attribution: "test",
    sha256: "",
    bytes: 1,
}];
static SET: VideoSet = VideoSet::new(&CLIPS);
const A: VideoId = VideoId(0);

fn step(
    host: &mut VideoHost,
    audio: Option<&mut AudioPlayer<NullBackend>>,
    captions: &mut Captions,
    tick: u32,
    cmds: &[VideoCmd],
) -> Vec<String> {
    let events: Vec<Event> = cmds.iter().map(|cmd| cmd.event()).collect();
    host.step(&events, tick, audio, Some(captions));
    captions.lines()
}

#[test]
fn captions_follow_the_clip_and_voices_follow_the_session() {
    let mut host = VideoHost::new(None, &SET, 60);
    let config = AudioConfig::default();
    let mut captions = Captions::new(&config);
    let mut audio = AudioPlayer::new(NullBackend::recording(), config);
    let play = VideoCmd::Play {
        video: A,
        looping: false,
    };
    let pause = VideoCmd::Pause { video: A };
    let lines = step(&mut host, Some(&mut audio), &mut captions, 0, &[play]);
    assert_eq!(lines, ["Hello"]);
    assert!(host.source(A).is_some());
    let held = step(&mut host, Some(&mut audio), &mut captions, 30, &[pause]);
    assert_eq!(held, ["Hello"]);
    let stop = VideoCmd::Stop { video: A };
    assert!(step(&mut host, Some(&mut audio), &mut captions, 31, &[stop]).is_empty());
    assert!(host.source(A).is_none());
    step(&mut host, Some(&mut audio), &mut captions, 32, &[play]);
    host.restart(Some(&mut audio), Some(&mut captions));
    assert!(host.source(A).is_none());
    assert!(captions.lines().is_empty());
}

#[test]
fn without_a_player_the_captions_still_follow() {
    let mut host = VideoHost::new(None, &SET, 60);
    let mut captions = Captions::new(&AudioConfig::default());
    let play = VideoCmd::Play {
        video: A,
        looping: false,
    };
    let lines = step(&mut host, None, &mut captions, 0, &[play]);
    assert_eq!(lines, ["Hello"]);
    assert!(step(&mut host, None, &mut captions, 120, &[]).is_empty());
    host.restart::<NullBackend>(None, Some(&mut captions));
}
