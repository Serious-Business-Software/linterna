//! VP-26: a background thread decodes requested frames into the cache and keeps attached audio rings full.

use std::time::{Duration, Instant};

use audio::PcmSource;
use game::video::{ClipMeta, VideoBus, VideoId, VideoSet};
use runtime::video::{VideoCache, VideoStore, VideoWorker};
use video::{AudioDecoder, FileBytes};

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

fn store() -> VideoStore {
    VideoStore::in_dir(VIDEOS_DIR)
}

fn setup() -> (VideoWorker, VideoCache) {
    let cache = VideoCache::new(store(), &SET);
    (VideoWorker::new(store(), &SET, cache.clone()), cache)
}

fn wait(what: &str, mut done: impl FnMut() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(20);
    while !done() {
        assert!(Instant::now() < deadline, "{what}");
        std::thread::sleep(Duration::from_millis(2));
    }
}

/// The first samples of the sound track from stereo frame `start`.
fn track(start: u64) -> Vec<f32> {
    let path = format!("{VIDEOS_DIR}/intro.ogv");
    let bytes = Box::new(FileBytes::open(path.as_ref()).unwrap());
    let mut decoder = AudioDecoder::open(bytes).unwrap();
    decoder.seek(start).unwrap();
    let mut out = vec![0.0; 2048];
    let mut done = 0;
    while done < 1024 {
        done += decoder.read(&mut out[done * 2..], 1024 - done).unwrap();
    }
    out
}

fn take(source: &PcmSource, what: &str) -> Vec<f32> {
    wait(what, || source.buffered() >= 2048);
    let mut out = vec![0.0; 2048];
    source.read(&mut out);
    out
}

#[test]
fn requested_frames_arrive_with_the_same_pixels_as_a_miss() {
    let (worker, cache) = setup();
    assert!(worker.cached(A, 5).is_none());
    worker.request(A, 5);
    worker.request(A, 6);
    wait("frames", || {
        worker.cached(A, 5).is_some() && worker.cached(A, 6).is_some()
    });
    let alone = VideoCache::new(store(), &SET);
    for frame in [5, 6] {
        assert_eq!(worker.cached(A, frame), alone.get(A, frame));
        assert_eq!(cache.get(A, frame), alone.get(A, frame));
    }
}

#[test]
fn an_attached_ring_is_refilled_and_replaced_without_requests() {
    let (worker, _cache) = setup();
    let source = PcmSource::new(48_000, 96_000);
    worker.attach_audio(A, source.clone());
    assert_eq!(take(&source, "first fill"), track(0));
    wait("full", || source.free() < 4096);
    let mut drain = vec![0.0; source.buffered()];
    source.read(&mut drain);
    wait("refill", || source.buffered() > 0);
    let later = PcmSource::new_at(48_000, 96_000, 24_000);
    worker.attach_audio(A, later.clone());
    assert_eq!(take(&later, "the new source"), track(24_000));
    worker.detach_audio(A);
}

#[test]
fn failures_are_shared_and_shutdown_ends_the_thread() {
    let (mut worker, cache) = setup();
    worker.request(GONE, 0);
    wait("failure", || cache.error(GONE, 0).is_some());
    assert!(cache.error(GONE, 0).unwrap().contains("not found"));
    let found = worker.failures().lock().unwrap().drain();
    assert_eq!(found.len(), 1);
    worker.shutdown();
    worker.shutdown();
    worker.request(A, 1);
    std::thread::sleep(Duration::from_millis(20));
    assert!(worker.cached(A, 1).is_none());
}
