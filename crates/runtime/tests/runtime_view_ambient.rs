//! The game's ambient light level travels into the frame the players draw.

use fixed::{Fx, WorldPos};
use game::session::Session;
use game::{Color, DrawItem, DrawList, Game, View};
use pong::Pong;
use render::frame::Frame;
use runtime::game_runner::build_view_frame_with_ambient;

fn pos(x: i32, y: i32) -> WorldPos {
    WorldPos::from_units(Fx::from_int(x), Fx::from_int(y))
}

#[test]
fn the_ambient_reaches_the_frame_with_its_lights() {
    let mut list = DrawList::default();
    list.push(
        1,
        false,
        DrawItem::Light {
            center: pos(12, 1),
            radius: Fx::from_int(3),
            color: Color::Orange,
            intensity: 255,
        },
    );
    let view = View {
        center: pos(10, 0),
        half_height: Fx::from_int(9),
    };
    let mut frame = Frame::default();
    build_view_frame_with_ambient(&view, &list, &list, 1.0, 16.0 / 9.0, 64, &mut frame);
    assert_eq!(frame.ambient, 64);
    assert_eq!(frame.lights.len(), 1);
    assert_eq!(frame.lights[0].pos, [2.0, 1.0]);
}

#[test]
fn games_default_to_full_daylight() {
    let config = serde_json::from_str(include_str!("../../pong/pong.json")).unwrap();
    let session = Session::<Pong>::new(config, 1, 5).unwrap();
    assert_eq!(Pong::ambient(session.state()), 255);
}
