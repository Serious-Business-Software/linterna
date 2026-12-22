//! VP-23: headless captures of a video item show the frame of the tick, the same way every time.

use fixed::{Fx, Vec2Fx, WorldPos};
use game::progress::DrawCtx;
use game::session::Session;
use game::video::{ClipMeta, VideoBus, VideoId, VideoSet};
use game::{ConfigError, DrawItem, DrawList, Game, Inputs, StateHasher, TickCtx, View};
use runtime::screenshot::{RgbaImage, Screenshots};

const VIDEOS_DIR: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../samples/videos");
const SIZE: [u32; 2] = [320, 180];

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

struct Tv;

impl Game for Tv {
    type Config = ();
    type State = ();
    const NAME: &'static str = "tv-test";
    const TICK_RATE: u32 = 60;

    fn init(_config: &(), _seed: u32) -> Result<(), ConfigError> {
        Ok(())
    }
    fn tick(_state: &mut (), _inputs: &Inputs, _ctx: &mut TickCtx) {}
    fn hash(_state: &(), _h: &mut StateHasher) {}
    fn draw(_state: &(), _out: &mut DrawList) {}
    fn draw_with(_state: &(), ctx: &DrawCtx, out: &mut DrawList) {
        out.push(
            1,
            false,
            DrawItem::Video {
                center: WorldPos::default(),
                half: Vec2Fx::new(Fx::from_int(16), Fx::from_int(9)),
                video: VideoId(0),
                frame: CLIPS[0].frame_at(ctx.tick, 60),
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

fn session_at(tick: u32) -> Session<Tv> {
    let mut session = Session::<Tv>::new((), 1, 60).unwrap();
    for _ in 0..tick {
        session.step(&Inputs::default());
    }
    session
}

fn shots() -> Screenshots {
    let mut shots = Screenshots::new().unwrap();
    shots.video_dir(VIDEOS_DIR);
    shots
}

fn capture(shots: &mut Screenshots, tick: u32) -> RgbaImage {
    shots.image(&session_at(tick), SIZE).unwrap()
}

#[test]
fn a_tick_captures_the_same_video_frame_every_time() {
    let (mut first, mut second) = (shots(), shots());
    let at_40 = capture(&mut first, 40);
    assert_eq!(capture(&mut second, 40).pixels, at_40.pixels);
    assert_eq!(capture(&mut second, 41).pixels, at_40.pixels, "held frame");
    assert_ne!(capture(&mut second, 43).pixels, at_40.pixels, "next frame");
    for tick in [0, 100, 10, 60] {
        capture(&mut second, tick);
    }
    assert_eq!(capture(&mut second, 40).pixels, at_40.pixels, "warm cache");
    let (image, described) = second.described(&session_at(40), SIZE).unwrap();
    assert_eq!(image.pixels, at_40.pixels);
    assert_eq!(described, None);
}

#[test]
fn a_new_folder_replaces_the_cached_frames() {
    let mut shots = shots();
    let good = capture(&mut shots, 40);
    let empty = std::env::temp_dir().join(format!("vp23-none-{}", std::process::id()));
    shots.video_dir(&empty);
    assert_ne!(capture(&mut shots, 40).pixels, good.pixels);
    shots.video_dir(VIDEOS_DIR);
    assert_eq!(capture(&mut shots, 40).pixels, good.pixels);
}
