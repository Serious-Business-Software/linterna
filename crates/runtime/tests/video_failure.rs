//! VP-23: the frame cache is bounded, records a broken clip once, and a capture names what it left out.

use std::sync::Arc;

use fixed::{Fx, Vec2Fx, WorldPos};
use game::session::Session;
use game::video::{ClipMeta, VideoBus, VideoId, VideoSet};
use game::{ConfigError, DrawItem, DrawList, Game, Inputs, StateHasher, TickCtx, View};
use render::video::{FrameRgba, VideoFrames};
use runtime::screenshot::Screenshots;
use runtime::video::{VideoCache, VideoStore};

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

static CLIPS: [ClipMeta; 4] = [
    clip(0, "a", "intro.ogv"),
    clip(1, "b", "intro.ogv"),
    clip(2, "c", "intro.ogv"),
    clip(3, "gone", "gone.ogv"),
];
static SET: VideoSet = VideoSet::new(&CLIPS);

fn cache() -> VideoCache {
    VideoCache::new(VideoStore::in_dir(VIDEOS_DIR), &SET)
}

fn get(cache: &VideoCache, video: u16, frame: u32) -> FrameRgba {
    cache.get(VideoId(video), frame).unwrap()
}

fn same(a: &FrameRgba, b: &FrameRgba) -> bool {
    Arc::ptr_eq(&a.pixels, &b.pixels)
}

#[test]
fn a_broken_clip_is_recorded_once_and_retried_only_after_clear() {
    let cache = cache();
    let failures = cache.failures();
    assert!(cache.get(VideoId(3), 0).is_none());
    assert!(cache.get(VideoId(3), 1).is_none());
    assert!(cache.get(VideoId(9), 0).is_none());
    let found = failures.lock().unwrap().drain();
    let ids: Vec<_> = found.iter().map(|f| f.0).collect();
    assert_eq!(ids, [VideoId(3), VideoId(9)]);
    assert!(cache.error(VideoId(3), 0).unwrap().contains("not found"));
    assert_eq!(cache.error(VideoId(9), 0).unwrap(), "unknown video id 9");
    failures.lock().unwrap().clear();
    assert!(cache.get(VideoId(3), 0).is_none());
    assert_eq!(failures.lock().unwrap().drain().len(), 1);
}

#[test]
fn a_frame_past_the_end_draws_nothing_and_is_no_failure() {
    let cache = cache();
    assert!(cache.get(VideoId(0), 48).is_none());
    assert!(cache.error(VideoId(0), 48).unwrap().contains("48 frames"));
    assert!(cache.failures().lock().unwrap().drain().is_empty());
    assert_eq!(get(&cache, 0, 47).pixels.len(), 320 * 180 * 4);
}

#[test]
fn the_cache_keeps_three_frames_of_two_clips() {
    let cache = cache();
    let first = get(&cache, 0, 0);
    assert!(same(&first, &get(&cache.clone(), 0, 0)), "shared by clones");
    for frame in 1..4 {
        get(&cache, 0, frame);
    }
    let again = get(&cache, 0, 0);
    assert!(!same(&first, &again), "three frames a clip");
    assert_eq!(first, again, "a miss decodes the same frame");
    let b = get(&cache, 1, 0);
    let c = get(&cache, 2, 0);
    assert!(!same(&c, &get(&cache, 2, 0)), "a third clip is not cached");
    assert!(same(&b, &get(&cache, 1, 0)));
    cache.insert(VideoId(2), 0, c.clone());
    assert!(same(&c, &get(&cache, 2, 0)));
    assert!(same(&b, &get(&cache, 1, 0)), "the older clip left");
    assert!(!same(&again, &get(&cache, 0, 0)));
}

#[test]
fn the_cache_is_shareable_between_threads() {
    fn shared<T: Send + Sync + Clone + std::fmt::Debug + VideoFrames>() {}
    shared::<VideoCache>();
}

struct Broken;

impl Game for Broken {
    type Config = ();
    type State = ();
    const NAME: &'static str = "broken-tv-test";
    const TICK_RATE: u32 = 60;

    fn init(_config: &(), _seed: u32) -> Result<(), ConfigError> {
        Ok(())
    }
    fn tick(_state: &mut (), _inputs: &Inputs, _ctx: &mut TickCtx) {}
    fn hash(_state: &(), _h: &mut StateHasher) {}
    fn draw(_state: &(), out: &mut DrawList) {
        out.push(
            1,
            false,
            DrawItem::Video {
                center: WorldPos::default(),
                half: Vec2Fx::new(Fx::from_int(16), Fx::from_int(9)),
                video: VideoId(3),
                frame: 0,
                source: None,
                angle: Default::default(),
                flip_x: false,
                flip_y: false,
                tint: game::Rgba::rgb(255, 255, 255),
                layer: 0,
            },
        );
    }
    fn view(_state: &()) -> View {
        View {
            center: WorldPos::default(),
            half_height: Fx::from_int(9),
        }
    }
    fn videos() -> &'static VideoSet {
        &SET
    }
}

#[test]
fn a_capture_of_a_broken_clip_succeeds_and_says_why() {
    let session = Session::<Broken>::new((), 1, 60).unwrap();
    let mut shots = Screenshots::new().unwrap();
    shots.video_dir(VIDEOS_DIR);
    let (_, described) = shots.described(&session, [64, 36]).unwrap();
    let described = described.unwrap();
    assert!(
        described.contains("video gone frame 0: video not found"),
        "{described}"
    );
}
