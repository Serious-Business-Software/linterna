//! VP-34: the web player's video step over a fetch that arrives in pieces.

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use audio::captions::Captions;
use audio::{AudioBackend, AudioCommand, AudioConfig, AudioPlayer, DirectedCmd, NullBackend};
use game::Event;
use game::video::{CaptionCue, ClipMeta, VideoBus, VideoCmd, VideoId, VideoSet};
use runtime::video::{VideoCache, VideoStore};
use web::video::{FetchQueue, Transport, VideoPlayback, WebPump};

const DIR: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../samples/videos");

static CLIPS: [ClipMeta; 1] = [ClipMeta {
    id: VideoId(0),
    name: "intro",
    file: "intro.ogv",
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
    captions: &[CaptionCue {
        from: 0,
        to: 48,
        text: "Hello",
    }],
    license: "CC0-1.0",
    attribution: "Linterna",
    sha256: "7e4ccc98840e19bf290c37d70a0969c2fc086b52c30e2ac4ae0b5113d4a6d277",
    bytes: 25_476,
}];
static SET: VideoSet = VideoSet::new(&CLIPS);
const A: VideoId = VideoId(0);

/// Serves the clip once `open` bytes have been let through.
struct Slow(Arc<AtomicU64>);

impl Transport for Slow {
    fn poll(&mut self, queue: &mut FetchQueue) {
        let file = std::fs::read(format!("{DIR}/intro.ogv")).unwrap();
        for request in queue.requests() {
            let limit = self.0.load(Ordering::SeqCst).min(file.len() as u64);
            let end = (request.offset + request.len).min(limit);
            if end > request.offset {
                let data = &file[request.offset as usize..end as usize];
                queue.deliver(request.serial, request.offset, data);
            }
            queue.done(request.serial, None);
        }
    }
}

fn playback() -> (VideoPlayback, Arc<AtomicU64>) {
    let open = Arc::new(AtomicU64::new(0));
    let pump = WebPump::with_transport(Box::new(Slow(open.clone())));
    (VideoPlayback::new(&SET, 60, pump), open)
}

fn play() -> Vec<Event> {
    let cmd = VideoCmd::Play {
        video: A,
        looping: false,
    };
    vec![cmd.event()]
}

#[test]
fn a_tick_draws_its_own_frame_or_nothing_while_bytes_are_on_the_way() {
    let (mut playback, open) = playback();
    playback.after_tick(&play(), 1);
    for _ in 0..5 {
        assert!(playback.frame(1).is_none());
    }
    open.store(25_476, Ordering::SeqCst);
    let store = VideoStore::in_dir(DIR);
    let file = VideoCache::new(store, &SET);
    for tick in 2..=76 {
        playback.after_tick(&[], tick);
    }
    let mut frame = None;
    for _ in 0..50 {
        frame = frame.or_else(|| playback.frame(76));
    }
    assert_eq!(frame, file.get(A, 30));
    assert_eq!(playback.captions(), ["Hello"]);
    playback.after_tick(&[], 121);
    assert!(playback.frame(121).is_none(), "the clip has ended");
}

#[test]
fn sound_and_captions_follow_the_ticks() {
    let (mut playback, open) = playback();
    open.store(25_476, Ordering::SeqCst);
    let backend: Box<dyn AudioBackend> = Box::new(NullBackend::recording());
    let mut audio = AudioPlayer::new(backend, AudioConfig::default());
    let mut captions = Captions::new(&AudioConfig::default());
    playback.step(&play(), 1, Some(&mut audio), Some(&mut captions));
    assert_eq!(captions.lines(), ["Hello"]);
    let source = playback.source(A).expect("a voice");
    for _ in 0..50 {
        playback.pump();
    }
    assert!(source.buffered() > 0);
    let filled = source.buffered();
    let mut drain = vec![0.0; filled * 2];
    source.read(&mut drain);
    playback.pump();
    assert!(source.buffered() > 0, "polls keep the ring full");
    let stop = VideoCmd::Stop { video: A };
    playback.step(&[stop.event()], 2, Some(&mut audio), Some(&mut captions));
    assert!(captions.lines().is_empty());
    assert!(playback.source(A).is_none());
    playback.restart(Some(&mut audio), Some(&mut captions));
}

#[test]
fn the_player_hears_each_command() {
    let (mut playback, _) = playback();
    let mut audio = AudioPlayer::new(NullBackend::recording(), AudioConfig::default());
    playback.step(&play(), 1, Some(&mut audio), None);
    let pause = VideoCmd::Pause { video: A };
    playback.step(&[pause.event()], 31, Some(&mut audio), None);
    let heard: Vec<DirectedCmd> = audio
        .backend()
        .commands()
        .iter()
        .filter_map(|command| match command {
            AudioCommand::Directed { id: 0, cmd } => Some(*cmd),
            _ => None,
        })
        .collect();
    assert!(matches!(heard[0], DirectedCmd::Start { .. }));
    assert_eq!(heard[1], DirectedCmd::Pause);
}
