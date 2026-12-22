//! VP-28: a game reaches video through the facade, and every capture path loads clips from the folder it is given.

use std::sync::atomic::{AtomicU32, Ordering};

use linterna::game::progress::DrawCtx;
use linterna::prelude::*;
use linterna::screenshot::Screenshots;

const VIDEOS_DIR: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../samples/videos");
const SIZE: [u32; 2] = [64, 36];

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
        to: 1,
        text: "Hello",
    }],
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
    const NAME: &'static str = "video-facade-test";
    const TICK_RATE: u32 = 60;

    fn init(_: &(), _seed: u32) -> Result<(), ConfigError> {
        Ok(())
    }
    fn tick(_: &mut (), _: &Inputs, ctx: &mut TickCtx) {
        if ctx.tick() == 0 {
            ctx.video(VideoCmd::Play {
                video: VideoId(0),
                looping: false,
            });
        }
    }
    fn hash(_: &(), _: &mut StateHasher) {}
    fn draw(_: &(), _: &mut DrawList) {}
    fn draw_with(_: &(), ctx: &DrawCtx, out: &mut DrawList) {
        let head: Playhead = CLIPS[0].playhead(0, 0, 0, ctx.tick, 60, false);
        out.push(
            1,
            false,
            DrawItem::Video {
                center: WorldPos::from_units(Fx::ZERO, Fx::ZERO),
                half: Vec2Fx::new(Fx::from_int(16), Fx::from_int(9)),
                video: VideoId(0),
                frame: head.frame,
                source: None,
                angle: Angle::ZERO,
                flip_x: false,
                flip_y: false,
                tint: Rgba::rgb(255, 255, 255),
                layer: 0,
            },
        );
    }
    fn view(_: &()) -> View {
        View {
            center: WorldPos::from_units(Fx::ZERO, Fx::ZERO),
            half_height: Fx::from_int(9),
        }
    }
    fn videos() -> &'static VideoSet {
        &SET
    }
}

fn temp() -> std::path::PathBuf {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let n = NEXT.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("vp28-{}-{n}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn session() -> Session<Tv> {
    let mut session = Session::<Tv>::new((), 1, 60).unwrap();
    for _ in 0..40 {
        session.step(&Inputs::default());
    }
    session
}

fn spec() -> linterna::clip::ClipSpec {
    serde_json::from_value(serde_json::json!({
        "from": 40, "to": 40, "every": 1, "size": SIZE
    }))
    .unwrap()
}

fn expected() -> linterna::screenshot::RgbaImage {
    let mut shots = Screenshots::new().unwrap();
    shots.video_dir(VIDEOS_DIR);
    shots.image(&session(), SIZE).unwrap()
}

#[test]
fn play_keeps_the_videos_folder() {
    assert_eq!(linterna::play::<Tv>(()).videos_dir(), None);
    let play = linterna::play::<Tv>(()).video_dir(VIDEOS_DIR);
    assert_eq!(play.videos_dir(), Some(std::path::Path::new(VIDEOS_DIR)));
    assert_eq!(linterna::video::MAX_ACTIVE_CLIPS, 2);
}

#[test]
fn a_clip_of_a_replay_shows_the_video() {
    let replay = session().record();
    let dir = std::path::Path::new(VIDEOS_DIR);
    let shown = linterna::clip::clip_frames_in::<Tv>(&replay, &spec(), Some(dir)).unwrap();
    assert_eq!(shown[0].pixels, expected().pixels);
    let without = linterna::clip::clip_frames::<Tv>(&replay, &spec()).unwrap();
    assert_ne!(without[0].pixels, shown[0].pixels);
    let out = temp();
    let json = serde_json::to_string(&replay).unwrap();
    std::fs::write(out.join("run.json"), json).unwrap();
    let request = linterna::ClipRequest {
        replay: out.join("run.json"),
        spec: spec(),
        out: out.join("frames"),
        png: true,
    };
    request.run_in::<Tv>(Some(dir)).unwrap();
    let written = std::fs::read(out.join("frames/tick-000040.png")).unwrap();
    expected()
        .write_png_opaque(&out.join("expected.png"))
        .unwrap();
    assert_eq!(written, std::fs::read(out.join("expected.png")).unwrap());
}

#[test]
fn store_screenshots_and_bug_reports_show_the_video() {
    let dir = std::path::Path::new(VIDEOS_DIR);
    let displays = [linterna::app_store::StoreDisplay {
        folder: "small",
        label: "small",
        portrait: [36, 64],
    }];
    let start = || Ok(Session::<Tv>::new((), 1, 60)?);
    let (with, without) = (temp(), temp());
    let shown = linterna::app_store::capture_in::<Tv>(start, &displays, &with, Some(dir)).unwrap();
    let bare = linterna::app_store::capture::<Tv>(start, &displays, &without).unwrap();
    let read = |path: &std::path::Path| std::fs::read(path).unwrap();
    assert_ne!(read(&shown[0]), read(&bare[0]));
    let save = linterna::runtime::bug_report::save_with_videos::<Tv>;
    let with = save(&session(), &temp(), None, Some(dir)).unwrap();
    let without = linterna::runtime::bug_report::save::<Tv>(&session(), &temp()).unwrap();
    let shot = "screenshot.png";
    assert_ne!(read(&with.join(shot)), read(&without.join(shot)));
}
