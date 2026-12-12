//! The game-independent halves of two retired render contract tests: every existing render golden is unchanged
//! (conformance test 1), and `game-capture` and F9 bug reports draw the game's plan through
//! `Capturer::capture_frame` (conformance test 15, capture half), with a split-screen game defined here.

use app::game_cmd::capture_image;
use fixed::{Fx, Vec2Fx, WorldPos};
use game::render::{CameraDesc, CameraId, RenderPlan, Viewport};
use game::session::Session;
use game::{Color, ConfigError, DrawItem, DrawList, Game, Inputs, StateHasher, TickCtx, View};
use render::capture::Capturer;
use render::compose::GameFrame;
use render::readback::RgbaImage;
use runtime::bug_report::{SCREENSHOT_SIZE, save};
use runtime::config::SNAPSHOT_EVERY;

/// FNV-1a (64 bit) of every PNG under `crates/*/tests/data` when the render contract landed.
const GOLDENS: [(&str, u64); 7] = [
    ("render/tests/data/light-one.png", 0x32380d340e959ce1),
    ("render/tests/data/light-two.png", 0xb44356a573c01bdd),
    ("render/tests/data/nineslice-atlas.png", 0xcb67bb8e839a6c30),
    ("render/tests/data/sprite-atlas.png", 0x1fbe1a6a0a30924d),
    ("render/tests/data/sprite-scene.png", 0xc09e7a9d6101c31e),
    ("render/tests/data/text-scene.png", 0x14c5992de2015e38),
    ("render/tests/data/transform-atlas.png", 0x4136d4f5e8356dc0),
];

fn fnv1a(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf29ce484222325, |h, &b| {
        (h ^ u64::from(b)).wrapping_mul(0x100000001b3)
    })
}

#[test]
fn existing_render_goldens_are_unchanged() {
    let crates = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    for (path, hash) in GOLDENS {
        let bytes = std::fs::read(crates.join(path)).unwrap_or_else(|e| panic!("{path}: {e}"));
        assert_eq!(fnv1a(&bytes), hash, "{path} changed");
    }
}

fn decode(path: &std::path::Path) -> RgbaImage {
    let decoder = png::Decoder::new(std::fs::File::open(path).unwrap());
    let mut reader = decoder.read_info().unwrap();
    let mut pixels = vec![0; reader.output_buffer_size()];
    let info = reader.next_frame(&mut pixels).unwrap();
    pixels.truncate(info.buffer_size());
    RgbaImage {
        width: info.width,
        height: info.height,
        pixels,
    }
}

/// The frame every capture path should draw for `session`'s current state.
fn expected<G: Game>(session: &Session<G>, size: [u32; 2]) -> RgbaImage {
    let state = session.state();
    let mut list = DrawList::default();
    G::draw(state, &mut list);
    let mut plan = RenderPlan::default();
    G::render(state, &mut plan);
    let (view, background, ambient) = (G::view(state), G::background(state), G::ambient(state));
    let tick = session.tick_index();
    let frame = GameFrame::still(&list, &plan, view, background, ambient, tick, G::TICK_RATE);
    Capturer::new()
        .unwrap()
        .capture_frame(&frame, size)
        .unwrap()
        .0
}

/// A white floor seen by one camera in the right half of the screen, on black.
#[derive(Clone)]
struct Split;

impl Game for Split {
    type Config = u8;
    type State = u8;
    const NAME: &'static str = "split";
    const TICK_RATE: u32 = 60;

    fn init(_: &u8, _: u32) -> Result<u8, ConfigError> {
        Ok(0)
    }

    fn tick(_: &mut u8, _: &Inputs, _: &mut TickCtx) {}

    fn hash(s: &u8, h: &mut StateHasher) {
        h.write_u32(u32::from(*s));
    }

    fn draw(_: &u8, out: &mut DrawList) {
        let half = Vec2Fx::new(Fx::from_int(40), Fx::from_int(20));
        let floor = DrawItem::Rect {
            center: WorldPos::default(),
            half,
            color: Color::White,
        };
        out.push(1, false, floor);
    }

    fn view(_: &u8) -> View {
        View {
            center: WorldPos::default(),
            half_height: Fx::from_int(9),
        }
    }

    fn background(_: &u8) -> Option<Color> {
        Some(Color::Black)
    }

    fn render(_: &u8, plan: &mut RenderPlan) {
        let camera = CameraDesc::new(Self::view(&0)).viewport(Viewport::RIGHT_HALF);
        plan.camera(CameraId(0), camera);
    }
}

#[test]
fn game_capture_and_bug_reports_draw_the_plan() {
    let session = Session::<Split>::new(0, 1, SNAPSHOT_EVERY).unwrap();
    let image = capture_image(&session, [320, 180]).unwrap();
    assert_eq!(
        image.pixel(40, 90),
        [10, 10, 12, 255],
        "outside the camera: the black background"
    );
    assert_eq!(image.pixel(280, 90), [255; 4], "inside the camera");
    assert!(image.pixels == expected(&session, [320, 180]).pixels);
    let dir = std::env::temp_dir().join(format!("linterna-split-report-{}", std::process::id()));
    let folder = save(&session, &dir).unwrap();
    let shot = decode(&folder.join("screenshot.png"));
    assert!(shot.pixels == expected(&session, SCREENSHOT_SIZE).pixels);
    let _ = std::fs::remove_dir_all(&dir);
}
