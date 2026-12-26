//! A one-bit game is taken as its handheld shows it, everywhere a picture of a game is taken.

use fixed::{Fx, Vec2Fx, WorldPos};
use game::one_bit::OneBit;
use game::replay::GameReplay;
use game::session::Session;
use game::{
    Color, ConfigError, DrawItem, DrawList, Game, Inputs, Screen, Space, StateHasher, TickCtx,
};
use runtime::clip::{ClipSpec, clip_frames};
use runtime::one_bit::{described, enlarge, image, save_png, screen};
use runtime::screenshot::{RgbaImage, Screenshots, size_for};

/// A black square that moves a pixel a tick, over the left half in grey, and a light from tick 2 on.
struct Walk;

impl Game for Walk {
    type Config = ();
    type State = u32;
    const NAME: &'static str = "walk";
    const TICK_RATE: u32 = 50;
    const SCREEN: Screen = Screen {
        size: [40, 24],
        ..Screen::LANDSCAPE
    };
    const ONE_BIT: Option<OneBit> = Some(OneBit::PATTERN);
    fn init(_: &(), _: u32) -> Result<u32, ConfigError> {
        Ok(0)
    }
    fn tick(state: &mut u32, _: &Inputs, _: &mut TickCtx) {
        *state += 1;
    }
    fn hash(state: &u32, h: &mut StateHasher) {
        h.write(state);
    }
    fn draw(state: &u32, out: &mut DrawList) {
        let block = |x: i32, y: i32, w: i32, h: i32, color| DrawItem::Rect {
            center: WorldPos::from_units(Fx::ratio(2 * x + w, 2), Fx::ratio(2 * y + h, 2)),
            half: Vec2Fx::new(Fx::ratio(w, 2), Fx::ratio(h, 2)),
            color,
        };
        let grey = Color::Rgba(game::Rgba::rgb(128, 128, 128));
        out.push_in(Space::Screen, 1, false, block(0, 0, 20, 24, grey));
        let square = block(20 + *state as i32, 8, 8, 8, Color::Black);
        out.push_in(Space::Screen, 2, false, square);
        if *state >= 2 {
            let light = DrawItem::Light {
                center: WorldPos::default(),
                radius: Fx::ONE,
                color: Color::White,
                intensity: 255,
            };
            out.push(3, false, light);
        }
    }
}

fn walked(ticks: u32) -> Session<Walk> {
    let mut session = Session::<Walk>::new((), 1, 0).unwrap();
    for _ in 0..ticks {
        session.step(&Inputs::default());
    }
    session
}

fn black(image: &RgbaImage, x: u32, y: u32) -> bool {
    match image.pixel(x, y) {
        [0, 0, 0, 255] => true,
        [255, 255, 255, 255] => false,
        other => panic!("{other:?} at {x}, {y} is neither black nor white"),
    }
}

#[test]
fn a_picture_is_the_handhelds_own_pixels() {
    let (shot, left_out) = described(&walked(1)).unwrap();
    assert_eq!([shot.width, shot.height], [40, 24]);
    assert_eq!(left_out, None);
    for (x, y) in (0..24).flat_map(|y| (20..40).map(move |x| (x, y))) {
        let square = (21..29).contains(&x) && (8..16).contains(&y);
        assert_eq!(black(&shot, x, y), square, "{x}, {y}");
    }
    let grey = (0..480).filter(|i| black(&shot, i % 20, i / 20)).count();
    assert_eq!(grey, 240, "half of the grey is black");
    let (_, left_out) = described(&walked(2)).unwrap();
    assert!(left_out.unwrap().contains("lights"));
}

/// Where a 400 by 240 picture goes in `size` pixels.
fn placed(size: [u32; 2]) -> [u32; 4] {
    let handheld = Screen {
        size: [400, 240],
        ..Screen::LANDSCAPE
    };
    screen(handheld).place(size, [0; 4], false).rect
}

#[test]
fn it_is_enlarged_by_a_whole_number_in_the_middle_of_black() {
    assert_eq!(placed([400, 240]), [0, 0, 400, 240]);
    assert_eq!(placed([1280, 720]), [40, 0, 1200, 720]);
    assert_eq!(placed([1279, 719]), [239, 119, 800, 480]);
    assert_eq!(placed([200, 200]), [0, 40, 200, 120]);
    assert_eq!(placed([300, 60]), [100, 0, 100, 60]);
    assert_eq!(placed([0, 0])[2..], [0, 0]);
    let small = image(&walked(0)).unwrap();
    let mut shots = Screenshots::for_game::<Walk>(None).unwrap();
    let (big, _) = shots.described(&walked(0), [90, 80]).unwrap();
    for (x, y) in (0..80).flat_map(|y| (0..90).map(move |x| (x, y))) {
        let inside = (5..85).contains(&x) && (16..64).contains(&y);
        let want = !inside || black(&small, (x - 5) / 2, (y - 16) / 2);
        assert_eq!(black(&big, x, y), want, "{x}, {y}");
    }
}

#[test]
fn screenshots_files_and_clips_take_the_same_picture() {
    assert_eq!(size_for(Walk::SCREEN), [40, 24]);
    let want: Vec<_> = (0..3).map(|t| image(&walked(t)).unwrap()).collect();
    let mut shots = Screenshots::for_game::<Walk>(None).unwrap();
    let phone = game::platform::Platform::touch_screen();
    let on = shots.image_on(&walked(1), [40, 24], &phone).unwrap();
    assert_eq!(on, want[1]);
    let spec = ClipSpec {
        from: 0,
        to: 2,
        every: 1,
        size: [40, 24],
    };
    let replay: GameReplay = walked(2).record();
    assert_eq!(clip_frames::<Walk>(&replay, &spec).unwrap(), want);
    let name = format!("one-bit-pictures-{}-files", std::process::id());
    let folder = std::env::temp_dir().join(name);
    let path = folder.join("walk.png");
    save_png(&walked(1), &path).unwrap();
    let file = std::fs::read(&path).unwrap();
    std::fs::remove_dir_all(&folder).unwrap();
    assert_eq!(file, want[1].png_bytes().unwrap());
}

#[test]
fn any_other_game_has_no_such_picture() {
    let session = Session::<pong::Pong>::new(Default::default(), 1, 0).unwrap();
    assert!(image(&session).is_none());
    let error = save_png(&session, std::path::Path::new("never-written.png"));
    assert!(
        error
            .unwrap_err()
            .to_string()
            .contains("not a one-bit game")
    );
    let mut painter = runtime::one_bit::Painter::new::<Walk>().unwrap();
    painter.draw::<Walk>(&0, 0);
    let empty = enlarge(painter.frame(), [0, 0]);
    assert!(empty.pixels.is_empty());
}
