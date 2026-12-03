//! Pong and Lantern ask for full daylight, and at full daylight lights change nothing: a game's capture is the same,
//! byte for byte, as the same draw list with bright lights all over it, rendered on the same machine in the same run.

use app::game_cmd::{Common, capture_image, session_at};
use fixed::{Fx, Vec2Fx, WorldPos};
use game::session::Session;
use game::{
    Color, ConfigError, DrawItem, DrawList, Game, Inputs, Shell, StateHasher, TickCtx, View,
    buttons,
};
use render::capture::Capturer;
use render::pipeline::clear_color;

const SIZE: [u32; 2] = [320, 180];

fn common(sets: &[&str]) -> Common {
    Common {
        sets: sets.iter().map(|s| s.to_string()).collect(),
        seed: 1,
        ..Common::default()
    }
}

/// Captures the game's draw list as is, then with full-intensity lights of several colours over the view centre
/// and its corners, and asserts the two images are identical.
fn assert_lights_change_nothing<G: Game>(session: &Session<G>) {
    let state = session.state();
    let view = G::view(state);
    let ambient = G::ambient(state);
    assert_eq!(ambient, 255, "the game asks for full daylight");
    let mut plain = DrawList::default();
    G::draw(state, &mut plain);
    let mut lit = DrawList::default();
    G::draw(state, &mut lit);
    let reach = Fx(view.half_height.0 * 2);
    let colors = [
        Color::White,
        Color::Orange,
        Color::Blue,
        Color::Red,
        Color::Cyan,
    ];
    for (i, (dx, dy)) in [(0, 0), (-1, -1), (1, -1), (-1, 1), (1, 1)]
        .into_iter()
        .enumerate()
    {
        let off = |d: i32| Fx(view.half_height.0 * d);
        let c = view.center;
        let center = WorldPos {
            chunk: c.chunk,
            local: [Fx(c.local[0].0 + off(dx).0), Fx(c.local[1].0 + off(dy).0)],
        };
        let light = DrawItem::Light {
            center,
            radius: reach,
            color: colors[i],
            intensity: 255,
        };
        lit.push(u32::MAX - i as u32, false, light);
    }
    let clear = clear_color(G::background(state));
    let mut capturer = Capturer::new().expect("gpu");
    let a = capturer
        .capture_with_ambient(&plain, &view, SIZE, clear, ambient)
        .unwrap();
    let b = capturer
        .capture_with_ambient(&lit, &view, SIZE, clear, ambient)
        .unwrap();
    assert!(
        a.pixels.iter().any(|&p| p > 0),
        "the capture shows something"
    );
    let off = a
        .pixels
        .chunks(4)
        .zip(b.pixels.chunks(4))
        .filter(|(x, y)| x != y)
        .count();
    assert_eq!(off, 0, "pixels changed by lights at full daylight");
}

#[test]
fn pong_stays_in_full_daylight_and_lights_change_nothing() {
    let session = session_at::<pong::Pong>(
        include_str!("../../pong/pong.json"),
        &common(&["/p1=\"bot\"", "/p2=\"bot\""]),
        300,
    )
    .unwrap();
    assert_lights_change_nothing(&session);
}

#[test]
fn lantern_stays_in_full_daylight_and_lights_change_nothing() {
    let session = session_at::<lantern::Lantern>(
        include_str!("../../lantern/lantern.json"),
        &common(&["/bot=true"]),
        120,
    )
    .unwrap();
    assert_lights_change_nothing(&session);
}

struct Room;

impl Game for Room {
    type Config = u8;
    type State = u8;
    const NAME: &'static str = "Room";
    const TICK_RATE: u32 = 60;

    fn init(ambient: &u8, _: u32) -> Result<u8, ConfigError> {
        Ok(*ambient)
    }

    fn tick(_: &mut u8, _: &Inputs, _: &mut TickCtx) {}

    fn hash(ambient: &u8, h: &mut StateHasher) {
        h.write_u32(u32::from(*ambient));
    }

    fn draw(_: &u8, out: &mut DrawList) {
        out.push(
            1,
            false,
            DrawItem::Rect {
                center: WorldPos::default(),
                half: Vec2Fx::new(Fx::ONE, Fx::ONE),
                color: Color::White,
            },
        );
    }

    fn view(_: &u8) -> View {
        View {
            center: WorldPos::default(),
            half_height: Fx::from_int(9),
        }
    }

    fn ambient(ambient: &u8) -> u8 {
        *ambient
    }
}

#[test]
fn game_capture_uses_the_games_ambient() {
    let day = Session::<Room>::new(255, 1, 600).unwrap();
    let night = Session::<Room>::new(0, 1, 600).unwrap();
    assert_eq!(capture_image(&day, SIZE).unwrap().pixel(160, 90), [255; 4]);
    assert_eq!(
        capture_image(&night, SIZE).unwrap().pixel(160, 90),
        [0, 0, 0, 255]
    );
}

#[test]
fn the_shell_forwards_ambient_during_play() {
    let mut session = Session::<Shell<Room>>::new(64, 1, 600).unwrap();
    assert_eq!(Shell::<Room>::ambient(session.state()), 255);
    let mut start = Inputs::default();
    start.players[0].buttons = buttons::START;
    session.step(&start);
    assert_eq!(Shell::<Room>::ambient(session.state()), 64);
}
