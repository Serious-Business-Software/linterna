//! `PcmSource`: the bounded FIFO ring a directed voice reads, its generations, its flags and the seven
//! `AudioPlayer` directed methods.

use audio::stream::MAX_DIRECTED_FRAMES;
use audio::{
    AudioBackend, AudioConfig, AudioPlayer, Bus, DirectedCmd, PcmSource, PlayParams, SoundData,
};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;

const RING: usize = 2 * MAX_DIRECTED_FRAMES;

#[test]
fn push_and_read_are_a_fifo_ring() {
    let source = PcmSource::new(48_000, 96_000);
    assert_eq!(source.sample_rate(), 48_000);
    assert_eq!(source.frames(), 96_000);
    assert_eq!(source.buffered(), 0);
    assert_eq!(source.free(), RING);
    assert_eq!(source.push(&[10.0, 11.0, 12.0, 13.0]), 4);
    assert_eq!(source.buffered(), 4);
    assert_eq!(source.free(), RING - 4);
    let mut out = [0.0f32; 6];
    assert_eq!(source.read(&mut out), 6, "an underrun fills silence");
    assert_eq!(out, [10.0, 11.0, 12.0, 13.0, 0.0, 0.0]);
    assert_eq!(source.buffered(), 0);
    assert_eq!(source.position(), 3, "three stereo frames were consumed");
    let mut odd = [0.0f32; 3];
    assert_eq!(
        source.read(&mut odd),
        2,
        "only whole stereo frames are read"
    );
    assert_eq!(source.position(), 4);
    let full = vec![1.0f32; RING + 10];
    assert_eq!(source.push(&full), RING, "a full ring takes what fits");
    assert_eq!(source.free(), 0);
    assert_eq!(source.push(&[1.0, 2.0]), 0, "nothing fits in a full ring");
    assert_eq!(source.buffered(), RING);
}

#[test]
fn new_at_and_seek_give_every_stream_a_fresh_generation() {
    let a = PcmSource::new(48_000, 1_000);
    let b = PcmSource::new(48_000, 1_000);
    let c = PcmSource::new_at(48_000, 1_000, 400);
    let d = PcmSource::new_at(48_000, 1_000, 5_000);
    let all = [
        a.generation(),
        b.generation(),
        c.generation(),
        d.generation(),
    ];
    for i in 0..all.len() {
        for j in 0..all.len() {
            assert!(i == j || all[i] != all[j], "generations {i} and {j} repeat");
        }
    }
    assert_eq!(c.origin_sample(), 400);
    assert_eq!(c.position(), 400, "an empty source sits at its origin");
    assert_eq!(
        d.origin_sample(),
        1_000,
        "a start past the end is clamped to frames"
    );
    assert_eq!(d.position(), 1_000);
    let before = a.generation();
    a.seek(250);
    assert_ne!(a.generation(), before, "a seek bumps the generation");
    assert_eq!(a.origin_sample(), 250);
    assert_eq!(a.position(), 250);
    let mut out = [0.0f32; 40];
    a.read(&mut out);
    assert_eq!(a.position(), 270, "origin 250 plus 20 frames consumed");
    a.seek(9_999);
    assert_eq!(a.origin_sample(), 1_000);
    assert_eq!(a.position(), 1_000);
    assert_eq!(a.buffered(), 0, "a seek clears the buffer");
}

#[test]
fn push_if_is_all_or_nothing_and_checks_the_generation() {
    let source = PcmSource::new(48_000, 48_000);
    let generation = source.generation();
    assert_eq!(source.push_if(&[1.0, 2.0], generation + 1), 0);
    assert_eq!(source.buffered(), 0, "a stale generation takes nothing");
    assert_eq!(source.push_if(&[1.0, 2.0, 3.0, 4.0], generation), 4);
    assert_eq!(source.buffered(), 4);
    let too_big = vec![9.0f32; RING];
    assert_eq!(
        source.push_if(&too_big, generation),
        0,
        "never a partial push"
    );
    assert_eq!(source.buffered(), 4);
    let fits = vec![5.0f32; RING - 4];
    assert_eq!(source.push_if(&fits, generation), RING - 4);
    assert_eq!(source.free(), 0);
    source.seek(0);
    assert_eq!(source.push_if(&[1.0, 2.0], generation), 0);
    assert_eq!(source.buffered(), 0, "the seek cleared the ring");
    assert_eq!(source.push_if(&[1.0, 2.0], source.generation()), 2);
}

#[test]
fn pause_loop_and_end_flags_drive_the_ring() {
    let source = PcmSource::new(48_000, 100);
    assert!(!source.paused());
    source.pause();
    assert!(source.paused());
    source.resume();
    assert!(!source.paused());
    assert!(!source.looping());
    source.set_looping(true);
    assert!(source.looping());
    assert_eq!(source.push(&[1.0; 8]), 8);
    source.end();
    assert!(source.ended());
    assert_eq!(source.push(&[1.0; 2]), 0, "an ended source takes no more");
    assert_eq!(source.push_if(&[1.0; 2], source.generation()), 0);
    let mut out = [0.0f32; 16];
    assert_eq!(source.read(&mut out), 16, "buffered samples play out first");
    assert_eq!(&out[..8], &[1.0; 8]);
    assert_eq!(&out[8..], &[0.0; 8]);
    assert_eq!(source.read(&mut out), 0, "an ended, drained source reads 0");
    source.seek(0);
    assert!(!source.ended(), "a seek clears the end");
    assert_eq!(source.push(&[1.5, 2.5]), 2);
    assert_eq!(source.read(&mut out), 16);
    assert_eq!(&out[..2], &[1.5, 2.5]);
}

#[test]
fn position_grows_past_frames_on_a_looping_source() {
    let source = PcmSource::new_at(48_000, 100, 0);
    source.set_looping(true);
    let mut out = vec![0.0f32; 400];
    assert_eq!(source.read(&mut out), 400);
    assert_eq!(
        source.position(),
        200,
        "200 frames read past a 100 frame clip"
    );
    assert_eq!(source.origin_sample(), 0);
    assert!(source.looping());
}

#[test]
fn a_concurrent_seek_never_lets_a_stale_generation_land() {
    let source = PcmSource::new(48_000, 96_000);
    let generation = source.generation();
    let stop = Arc::new(AtomicBool::new(false));
    let pusher = {
        let (source, stop) = (source.clone(), stop.clone());
        thread::spawn(move || {
            while !stop.load(Ordering::Relaxed) {
                source.push_if(&[7.0, 7.0, 7.0, 7.0], generation);
            }
        })
    };
    let mut out = [0.0f32; 32];
    for step in 0..2_000u64 {
        source.seek(step * 10);
        source.read(&mut out);
    }
    stop.store(true, Ordering::Relaxed);
    pusher.join().unwrap();
    source.seek(50);
    assert_eq!(source.push_if(&[1.0, 1.0], generation), 0);
    assert_eq!(
        source.buffered(),
        0,
        "no stale sample landed after the seeks"
    );
}

#[test]
fn concurrent_pushes_and_reads_keep_the_ring_bounded() {
    let source = PcmSource::new(48_000, 96_000);
    let stop = Arc::new(AtomicBool::new(false));
    let mut handles = Vec::new();
    for _ in 0..4 {
        let (source, stop) = (source.clone(), stop.clone());
        handles.push(thread::spawn(move || {
            while !stop.load(Ordering::Relaxed) {
                let generation = source.generation();
                source.push_if(&[0.5; 64], generation);
            }
        }));
    }
    let mut out = [0.0f32; 256];
    for _ in 0..2_000 {
        source.read(&mut out);
        assert!(source.buffered() <= RING);
    }
    stop.store(true, Ordering::Relaxed);
    for handle in handles {
        handle.join().unwrap();
    }
    assert!(source.buffered() <= RING);
}

/// A backend that records the directed calls it receives.
struct Recorder {
    log: Arc<Mutex<Vec<String>>>,
}

impl AudioBackend for Recorder {
    fn play_one_shot(&mut self, _name: &str, _sound: &Arc<SoundData>, _params: PlayParams) {}
    fn play_music(&mut self, _name: &str, _sound: &Arc<SoundData>, _volume: f32) {}
    fn stop_music(&mut self) {}
    fn set_volume(&mut self, _bus: Bus, _volume: f32) {}
    fn volume(&self, _bus: Bus) -> f32 {
        1.0
    }
    fn play_directed(&mut self, id: u32, source: PcmSource, params: PlayParams) {
        let line = format!(
            "start {id} {:?} {} {} {} {} {}",
            params.bus,
            params.volume,
            params.looping,
            source.sample_rate(),
            source.frames(),
            source.origin_sample()
        );
        self.log.lock().unwrap().push(line);
    }
    fn control_directed(&mut self, id: u32, cmd: DirectedCmd) {
        self.log.lock().unwrap().push(format!("{id} {cmd:?}"));
    }
}

#[test]
fn the_seven_player_methods_reach_the_backend() {
    let log = Arc::new(Mutex::new(Vec::new()));
    let backend: Box<dyn AudioBackend> = Box::new(Recorder { log: log.clone() });
    let mut player = AudioPlayer::new(backend, AudioConfig::default());
    let source = PcmSource::new_at(48_000, 96_000, 4_800);
    let params = PlayParams {
        bus: Bus::Music,
        volume: 0.5,
        pan: 0.0,
        looping: true,
    };
    player.play_directed(3, source, params);
    player.pause_directed(3);
    player.resume_directed(3);
    player.seek_directed(3, 24_000);
    player.set_directed_looping(3, true);
    player.set_directed_volume(3, 0.25);
    player.stop_directed(3);
    let lines = log.lock().unwrap().clone();
    assert_eq!(lines.len(), 7, "{lines:?}");
    assert_eq!(lines[0], "start 3 Music 0.5 true 48000 96000 4800");
    assert_eq!(lines[1], "3 Pause");
    assert_eq!(lines[2], "3 Resume");
    assert_eq!(lines[3], "3 Seek(24000)");
    assert_eq!(lines[4], "3 Loop(true)");
    assert_eq!(lines[5], "3 Volume(0.25)");
    assert_eq!(lines[6], "3 Stop");
}
