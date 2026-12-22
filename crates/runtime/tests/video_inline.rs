//! VP-34a: without a thread (the browser) the worker decodes a bounded number of frames each pump, and waits for
//! bytes that have not arrived instead of failing.

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use audio::PcmSource;
use game::video::{ClipMeta, VideoBus, VideoId, VideoSet};
use render::video::VideoFrames;
use runtime::video::{BytesOpener, VideoCache, VideoStore, VideoWorker};
use video::{AudioDecoder, ClipBytes, FileBytes, VideoError};

const PATH: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../samples/videos/intro.ogv");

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
    captions: &[],
    license: "CC0-1.0",
    attribution: "Linterna",
    sha256: "7e4ccc98840e19bf290c37d70a0969c2fc086b52c30e2ac4ae0b5113d4a6d277",
    bytes: 25_476,
}];
static SET: VideoSet = VideoSet::new(&CLIPS);
const A: VideoId = VideoId(0);

/// The clip, of which only the first `arrived` bytes can be read.
#[derive(Debug)]
struct Arriving(FileBytes, Arc<AtomicU64>);

impl ClipBytes for Arriving {
    fn len(&self) -> u64 {
        self.0.len()
    }
    fn read_at(&mut self, offset: u64, out: &mut [u8]) -> Result<usize, VideoError> {
        let end = (offset + out.len() as u64).min(self.len());
        if end > self.1.load(Ordering::SeqCst) {
            return Err(VideoError::Pending("on its way".into()));
        }
        self.0.read_at(offset, out)
    }
}

struct Opener(Arc<AtomicU64>);

impl BytesOpener for Opener {
    fn open(
        &self,
        _: &ClipMeta,
        _: Option<&std::path::Path>,
        _: u64,
    ) -> Result<Box<dyn ClipBytes>, VideoError> {
        let file = FileBytes::open(PATH.as_ref())?;
        Ok(Box::new(Arriving(file, self.0.clone())))
    }
}

fn setup() -> (VideoWorker, VideoCache, Arc<AtomicU64>) {
    let arrived = Arc::new(AtomicU64::new(0));
    let store = || VideoStore::with_opener(Box::new(Opener(arrived.clone())));
    let cache = VideoCache::new(store(), &SET);
    let worker = VideoWorker::inline(store(), &SET, cache.clone());
    (worker, cache, arrived)
}

#[test]
fn each_pump_decodes_at_most_the_budget_once_the_bytes_are_there() {
    let (worker, cache, arrived) = setup();
    for frame in 5..8 {
        worker.request(A, frame);
    }
    for bytes in [0, 100, 5_000] {
        arrived.store(bytes, Ordering::SeqCst);
        worker.pump(8);
        assert!(worker.cached(A, 5).is_none(), "{bytes}");
    }
    assert!(cache.error(A, 5).is_none());
    arrived.store(25_476, Ordering::SeqCst);
    worker.pump(2);
    assert!(worker.cached(A, 5).is_some() && worker.cached(A, 6).is_some());
    assert!(worker.cached(A, 7).is_none());
    worker.pump(2);
    assert!(worker.cached(A, 7).is_some());
    assert!(cache.ready().frame(A, 7).is_some());
    assert!(cache.ready().frame(A, 40).is_none(), "nothing is decoded");
}

#[test]
fn sound_attached_before_its_bytes_fills_from_the_right_sample() {
    let (worker, cache, arrived) = setup();
    let source = PcmSource::new_at(48_000, 96_000, 48_000);
    worker.attach_audio(A, source.clone());
    let mut step = 0;
    while source.buffered() < 2048 {
        arrived.store(step, Ordering::SeqCst);
        worker.pump(8);
        assert!(step < 30_000, "the ring never filled");
        step += 500;
    }
    assert!(cache.error(A, 0).is_none());
    let mut got = vec![0.0; 2048];
    source.read(&mut got);
    let bytes = Box::new(FileBytes::open(PATH.as_ref()).unwrap());
    let mut decoder = AudioDecoder::open(bytes).unwrap();
    decoder.seek(48_000).unwrap();
    let mut expected = vec![0.0; 2048];
    let mut done = 0;
    while done < 1024 {
        done += decoder
            .read(&mut expected[done * 2..], 1024 - done)
            .unwrap();
    }
    assert_eq!(got, expected);
}
