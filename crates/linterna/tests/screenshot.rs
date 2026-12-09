//! Any game crate can take a headless screenshot of a session from its own tests or examples through the facade,
//! with no window and no registration in the `linterna` tool: `linterna::screenshot::save_png(&session, size,
//! path)`. It draws through the same renderer as the window, with the game's background and ambient light.

use linterna::prelude::*;
use linterna::screenshot::{SIZE, Screenshots, save_png};

/// A red bar over the left half of the virtual screen, on a blue background.
struct Halves;

impl Game for Halves {
    type Config = u32;
    type State = u32;
    const NAME: &'static str = "halves";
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

    fn draw(_: &u32, out: &mut DrawList) {
        let bar = DrawItem::Fill {
            center: WorldPos::from_units(Fx::from_int(320), Fx::from_int(360)),
            half: Vec2Fx::new(Fx::from_int(320), Fx::from_int(360)),
            shape: linterna::game::FillShape::Rect,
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

fn temp_png(tag: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("linterna-screenshot-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    dir.join(format!("{tag}.png"))
}

#[test]
fn a_screenshot_shows_the_game_with_its_background() {
    let mut session = Session::<Halves>::new(0, 1, 10).unwrap();
    session.step(&Inputs::default());
    let image = Screenshots::new()
        .unwrap()
        .image(&session, [320, 180])
        .unwrap();
    assert_eq!([image.width, image.height], [320, 180]);
    let [r, g, b, _] = image.pixel(40, 90);
    assert!(
        r > 200 && g < 100 && b < 100,
        "left half is red: {r} {g} {b}"
    );
    let [r, _, b, _] = image.pixel(280, 90);
    assert!(b > r + 50, "right half is the blue background: {r} {b}");
}

#[test]
fn save_png_writes_the_same_frame_as_image() {
    let session = Session::<Halves>::new(0, 1, 10).unwrap();
    let path = temp_png("save");
    let _ = std::fs::remove_file(&path);
    save_png(&session, SIZE, &path).unwrap();
    let mut shots = Screenshots::new().unwrap();
    let image = shots.image(&session, SIZE).unwrap();
    assert_eq!([image.width, image.height], [1280, 720]);
    assert_eq!(std::fs::read(&path).unwrap(), image.png_bytes().unwrap());
    let again = temp_png("again");
    shots.save_png(&session, SIZE, &again).unwrap();
    assert_eq!(
        std::fs::read(&again).unwrap(),
        std::fs::read(&path).unwrap()
    );
}

#[test]
fn an_empty_size_is_an_error() {
    let session = Session::<Halves>::new(0, 1, 10).unwrap();
    let err = Screenshots::new()
        .unwrap()
        .image(&session, [0, 720])
        .unwrap_err();
    assert!(err.to_string().contains("empty"), "{err}");
}
