//! E5 rule 14: `Screenshots` and F9 reports keep 1280 by 720 for landscape games and capture at the screen's size
//! for others; `game-capture` without `--size` captures at the screen's size and an explicit size still wins; and a
//! capture's draw context carries the screen's view at the capture size.

use app::game_cmd::{Common, DEFAULT_SIZE, GameCommand, execute};
use fixed::{Fx, Vec2Fx, WorldPos};
use game::progress::DrawCtx;
use game::session::Session;
use game::{
    ConfigError, DrawItem, DrawList, FillShape, Game, Inputs, Rgba, Screen, Space, StateHasher,
    TickCtx, View,
};
use runtime::bug_report::SCREENSHOT_SIZE;
use runtime::screenshot::{SIZE, Screenshots, size_for};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize, JsonSchema)]
struct NoConfig {}

const RED: Rgba = Rgba::rgb(230, 20, 20);
const GREEN: Rgba = Rgba::rgb(20, 200, 40);

fn fill(x: i32, y: i32, w: i32, h: i32, color: Rgba) -> DrawItem {
    let half = Vec2Fx::new(Fx(w << 15), Fx(h << 15));
    DrawItem::Fill {
        center: WorldPos::from_units(Fx(x << 16).add(half.x), Fx(y << 16).add(half.y)),
        half,
        shape: FillShape::Rect,
        color,
        layer: 0,
    }
}

/// A portrait game that fills its screen red, or green when the draw context reports a view of its screen.
struct Upright;

impl Game for Upright {
    type Config = NoConfig;
    type State = u32;
    const NAME: &'static str = "upright";
    const TICK_RATE: u32 = 60;
    const SCREEN: Screen = Screen::PORTRAIT;
    fn init(_: &NoConfig, _: u32) -> Result<u32, ConfigError> {
        Ok(0)
    }
    fn tick(_: &mut u32, _: &Inputs, _: &mut TickCtx) {}
    fn hash(state: &u32, h: &mut StateHasher) {
        h.write_u32(*state);
    }
    fn draw(_: &u32, out: &mut DrawList) {
        out.push_in(Space::Screen, 1, true, fill(0, 0, 720, 1280, RED));
    }
    fn draw_with(_: &u32, ctx: &DrawCtx, out: &mut DrawList) {
        let full = ctx
            .screen
            .is_some_and(|v| v.left <= 0 && v.right >= 720 && v.bottom >= 1280);
        out.push_in(
            Space::Screen,
            1,
            true,
            fill(0, 0, 720, 1280, if full { GREEN } else { RED }),
        );
    }
    fn view(_: &u32) -> View {
        View {
            center: WorldPos::default(),
            half_height: Fx::ONE,
        }
    }
}

fn png_size(path: &std::path::Path) -> [u32; 2] {
    let bytes = std::fs::read(path).unwrap();
    let be = |i: usize| u32::from_be_bytes(bytes[i..i + 4].try_into().unwrap());
    [be(16), be(20)]
}

#[test]
fn default_capture_sizes_follow_the_screen() {
    assert_eq!(size_for(Screen::LANDSCAPE), SIZE);
    assert_eq!(
        size_for(Screen::LANDSCAPE),
        SCREENSHOT_SIZE,
        "F9 keeps 1280 by 720 for landscape games"
    );
    assert_eq!(size_for(Screen::PORTRAIT), [720, 1280]);
    assert_eq!(DEFAULT_SIZE, [0, 0]);
}

#[test]
fn game_capture_defaults_to_the_screens_size() {
    let dir = std::env::temp_dir().join(format!("e5-capture-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    for (size, want) in [(DEFAULT_SIZE, [720, 1280]), ([300, 200], [300, 200])] {
        let out = dir.join(format!("{}x{}.png", size[0], size[1]));
        let cmd = GameCommand::Capture {
            common: Common {
                seed: 1,
                ..Common::default()
            },
            tick: 0,
            out: out.clone(),
            size,
        };
        execute::<Upright>("{}", cmd).unwrap();
        assert_eq!(png_size(&out), want);
    }
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn captures_draw_with_the_screens_view() {
    let session = Session::<Upright>::new(NoConfig {}, 1, 60).unwrap();
    let mut shots = Screenshots::new().unwrap();
    let image = shots.image(&session, size_for(Upright::SCREEN)).unwrap();
    assert_eq!([image.width, image.height], [720, 1280]);
    let [r, g, b, _] = image.pixel(360, 640);
    assert!(
        g > 150 && r < 80 && b < 100,
        "the context saw the screen's view: {:?}",
        [r, g, b]
    );
    // A wider capture shows the bars beside the frame, and the context still reports the screen inside it.
    let wide = shots.image(&session, [1280, 720]).unwrap();
    let [r, g, _, _] = wide.pixel(640, 360);
    assert!(g > 150 && r < 80);
    let [r, g, b, _] = wide.pixel(100, 360);
    assert!(
        r < 120 && g < 120 && b < 120,
        "the background outside the 405 wide frame: {:?}",
        [r, g, b]
    );
}
