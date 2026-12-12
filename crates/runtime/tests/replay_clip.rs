//! QW-2b: a replay's tick range drawn headlessly as frames, an animated GIF or a PNG sequence, checked against
//! the replay's hashes.

use fixed::{Fx, Vec2Fx, WorldPos};
use game::session::Session;
use game::{
    Color, ConfigError, DrawItem, DrawList, FillShape, Game, Inputs, Space, StateHasher, TickCtx,
    View,
};
use runtime::clip::{ClipSpec, clip_each, clip_frames, save_gif, save_png_sequence};

/// A red bar 40 virtual pixels wide that moves 40 pixels right each tick, on blue.
struct Slide;

impl Game for Slide {
    type Config = u32;
    type State = u32;
    const NAME: &'static str = "slide";
    const TICK_RATE: u32 = 60;

    fn init(config: &u32, _seed: u32) -> Result<u32, ConfigError> {
        Ok(*config)
    }

    fn tick(state: &mut u32, _: &Inputs, _: &mut TickCtx) {
        *state += 1;
    }

    fn hash(state: &u32, h: &mut StateHasher) {
        h.write_u32(*state);
    }

    fn draw(state: &u32, out: &mut DrawList) {
        let x = 20 + 40 * *state as i32;
        let bar = DrawItem::Fill {
            center: WorldPos::from_units(Fx::from_int(x), Fx::from_int(360)),
            half: Vec2Fx::new(Fx::from_int(20), Fx::from_int(360)),
            shape: FillShape::Rect,
            color: Color::Red.into(),
            layer: 0,
        };
        out.push_in(Space::Screen, 1, false, bar);
    }

    fn view(_: &u32) -> View {
        View {
            center: WorldPos::from_units(Fx::ZERO, Fx::ZERO),
            half_height: Fx::from_int(10),
        }
    }

    fn background(_: &u32) -> Option<Color> {
        Some(Color::Blue)
    }
}

fn replay(ticks: u32) -> game::replay::GameReplay {
    let mut session = Session::<Slide>::new(0, 1, 10).unwrap();
    for _ in 0..ticks {
        session.step(&Inputs::default());
    }
    session.record()
}

fn spec(from: u32, to: u32, every: u32) -> ClipSpec {
    ClipSpec {
        from,
        to,
        every,
        size: [320, 180],
    }
}

/// The left edge, in image pixels, of the red bar.
fn bar_left(frame: &render::readback::RgbaImage) -> u32 {
    (0..frame.width)
        .find(|x| {
            let [r, _, b, _] = frame.pixel(*x, 90);
            r > 200 && b < 100
        })
        .expect("a red bar")
}

fn temp(tag: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("linterna-clip-{}-{tag}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn frames_show_the_ticks_asked_for() {
    let frames = clip_frames::<Slide>(&replay(8), &spec(2, 6, 2)).unwrap();
    assert_eq!(frames.len(), 3, "ticks 2, 4 and 6");
    let lefts: Vec<u32> = frames.iter().map(bar_left).collect();
    // 40 virtual pixels a tick is 10 image pixels at 320 wide.
    assert_eq!(lefts, [20, 40, 60]);
    let mut ticks = Vec::new();
    clip_each::<Slide>(&replay(8), &spec(0, 8, 3), |t, _| {
        ticks.push(t);
        Ok(())
    })
    .unwrap();
    assert_eq!(ticks, [0, 3, 6]);
}

#[test]
fn a_gif_holds_every_frame_with_its_delay() {
    let path = temp("gif").join("clip.gif");
    assert_eq!(
        save_gif::<Slide>(&replay(6), &spec(0, 6, 2), &path).unwrap(),
        4
    );
    let bytes = std::fs::read(&path).unwrap();
    assert!(bytes.starts_with(b"GIF89a"));
    let mut options = gif::DecodeOptions::new();
    options.set_color_output(gif::ColorOutput::RGBA);
    let mut decoder = options.read_info(bytes.as_slice()).unwrap();
    let mut delays = Vec::new();
    while let Some(frame) = decoder.read_next_frame().unwrap() {
        assert_eq!((frame.width, frame.height), (320, 180));
        delays.push(frame.delay);
    }
    assert_eq!(delays, [3, 4, 3, 3]);
}

#[test]
fn a_png_sequence_names_each_tick() {
    let dir = temp("png");
    let files = save_png_sequence::<Slide>(&replay(4), &spec(1, 4, 3), &dir).unwrap();
    let names: Vec<_> = files
        .iter()
        .map(|p| p.file_name().unwrap().to_owned())
        .collect();
    assert_eq!(names, ["tick-000001.png", "tick-000004.png"]);
    assert!(files.iter().all(|p| p.is_file()));
}

#[test]
fn a_replay_that_drifted_or_a_bad_spec_is_refused() {
    let mut drifted = replay(5);
    drifted.hashes[2] = "0000000000000000".to_string();
    let err = clip_frames::<Slide>(&drifted, &spec(0, 5, 1))
        .unwrap_err()
        .to_string();
    assert!(err.contains("tick 2"), "{err}");
    assert!(
        clip_frames::<Slide>(&drifted, &spec(0, 2, 1)).is_ok(),
        "ticks before the drift are fine"
    );

    let mut other = replay(3);
    other.game = "pong".to_string();
    assert!(clip_frames::<Slide>(&other, &spec(0, 1, 1)).is_err());
    let good = replay(3);
    for bad in [spec(0, 4, 1), spec(2, 1, 1), spec(0, 3, 0)] {
        assert!(clip_frames::<Slide>(&good, &bad).is_err(), "{bad:?}");
    }
    let huge = ClipSpec {
        size: [1920, 1920],
        ..spec(0, 3, 1)
    };
    assert!(huge.ticks(3).is_ok());
    assert!(
        clip_frames::<Slide>(&replay(30), &ClipSpec { to: 30, ..huge }).is_err(),
        "too much to hold"
    );
    assert!(
        ClipSpec {
            size: [0, 10],
            ..spec(0, 1, 1)
        }
        .ticks(3)
        .is_err()
    );
    assert!(spec(0, 600, 1).ticks(600).is_err(), "601 frames");
}
