//! The window of a one-bit game shows its picture square for square, with the engine's overlays on top.

use fixed::{Fx, Vec2Fx, WorldPos};
use game::one_bit::OneBit;
use game::{
    Color, ConfigError, DrawItem, DrawList, Game, Inputs, Screen, Space, StateHasher, TickCtx,
};
use render::capture::Capturer;
use runtime::game_runner::screen_setup;
use runtime::one_bit::{Display, Kind, Painter, enlarge};
use runtime::screenshot::RgbaImage;

/// Greys and black squares, scattered by the state; a light in state 2 and 3.
struct Patchwork;

impl Game for Patchwork {
    type Config = ();
    type State = i32;
    const NAME: &'static str = "patchwork";
    const TICK_RATE: u32 = 50;
    const SCREEN: Screen = Screen {
        size: [400, 240],
        ..Screen::LANDSCAPE
    };
    const ONE_BIT: Option<OneBit> = Some(OneBit::PATTERN);
    fn init(_: &(), _: u32) -> Result<i32, ConfigError> {
        Ok(0)
    }
    fn tick(_: &mut i32, _: &Inputs, _: &mut TickCtx) {}
    fn hash(state: &i32, h: &mut StateHasher) {
        h.write(state);
    }
    fn draw(state: &i32, out: &mut DrawList) {
        for i in 0..90 {
            let light = (i * 29 % 256) as u8;
            let at = |v: i32, m: i32| Fx::from_int((v * 97 + state * 3) % m);
            let patch = DrawItem::Rect {
                center: WorldPos::from_units(at(i, 400), at(i * 7, 240)),
                half: Vec2Fx::new(Fx::from_int(20), Fx::from_int(9)),
                color: Color::Rgba(game::Rgba::rgb(light, light, light)),
            };
            out.push_in(Space::Screen, i as u32, false, patch);
        }
        if (2..4).contains(state) {
            let light = DrawItem::Light {
                center: WorldPos::default(),
                radius: Fx::ONE,
                color: Color::White,
                intensity: 255,
            };
            out.push(500, false, light);
        }
    }
}

fn window(display: &Display, list: &DrawList, gpu: &mut Capturer, size: [u32; 2]) -> RgbaImage {
    gpu.set_screen(screen_setup::<Patchwork>(size, [0; 4], false));
    let frame = display.frame(list, 1, 50);
    gpu.capture_frame(&frame, size).unwrap().0
}

/// How many pixels of two images of one size differ.
fn differing(a: &RgbaImage, b: &RgbaImage) -> usize {
    assert_eq!([a.width, a.height], [b.width, b.height]);
    let pairs = a.pixels.chunks(4).zip(b.pixels.chunks(4));
    pairs.filter(|(a, b)| a[..3] != b[..3]).count()
}

#[test]
fn every_window_shows_the_exact_pixels() {
    let mut gpu = Capturer::new().expect("an adapter");
    let mut display = Display::new::<Patchwork>().unwrap();
    let mut painter = Painter::new::<Patchwork>().unwrap();
    for (state, size) in [
        (0, [400, 240]),
        (1, [1280, 720]),
        (1, [1512, 982]),
        (0, [1001, 777]),
        (4, [433, 600]),
    ] {
        assert!(display.show::<Patchwork>(&state, 1).is_empty());
        let shown = window(&display, display.list(), &mut gpu, size);
        let want = enlarge(painter.draw::<Patchwork>(&state, 1), size);
        assert_eq!(differing(&shown, &want), 0, "state {state} at {size:?}");
        let blacks = want.pixels.chunks(4).filter(|p| p[0] == 0).count();
        assert!(blacks > 1000 && want.pixels.contains(&255), "a picture");
    }
}

#[test]
fn overlays_go_on_top_and_each_lack_is_told_once() {
    let mut gpu = Capturer::new().expect("an adapter");
    let mut display = Display::new::<Patchwork>().unwrap();
    display.show::<Patchwork>(&0, 1);
    let mut list = display.list().clone();
    let mark = DrawItem::Rect {
        center: WorldPos::from_units(Fx::from_int(200), Fx::from_int(120)),
        half: Vec2Fx::new(Fx::from_int(10), Fx::from_int(10)),
        color: Color::Rgba(game::Rgba::rgb(255, 0, 0)),
    };
    list.push_in(Space::Screen, 9, false, mark);
    let size = [800, 480];
    let shown = window(&display, &list, &mut gpu, size);
    assert_eq!(shown.pixel(400, 240)[..3], [255, 0, 0]);
    let plain = window(&display, display.list(), &mut gpu, size);
    assert_eq!(differing(&shown, &plain), 1600, "only the mark");

    let told: Vec<_> = (1..5)
        .map(|state| display.show::<Patchwork>(&state, 1))
        .collect();
    assert_eq!(told, [vec![], vec![Kind::Light], vec![], vec![]]);
    assert!(Display::new::<pong::Pong>().is_none());
}
