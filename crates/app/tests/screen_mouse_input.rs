use app::bindings::{ActionMap, MouseButton};
use app::input_state::InputState;
use fixed::{Fx, WorldPos};
use game::{Game, Space, mouse_buttons};
use lantern::Lantern;
use pong::Pong;
use render::frame::screen_camera;

fn point(x: i32, y: i32) -> WorldPos {
    WorldPos::from_units(Fx::from_int(x), Fx::from_int(y))
}

#[test]
fn screen_mouse_matches_virtual_pixels_in_both_letterbox_orientations() {
    let mut state = InputState::new(ActionMap::default());
    let mut camera = screen_camera();
    camera.center = point(5000, -2000);

    state.set_cursor_px([640.0, 400.0]);
    let input = state.take_tick_inputs_in(&camera, [1280, 800], Space::Screen);
    assert_eq!(input.mouse.unwrap().pos, point(640, 360));

    state.set_cursor_px([1184.0, 60.0]);
    let input = state.take_tick_inputs_in(&camera, [1600, 720], Space::Screen);
    assert_eq!(input.mouse.unwrap().pos, point(1024, 60));

    state.set_cursor_px([300.75, 600.75]);
    let input = state.take_tick_inputs_in(&camera, [1920, 1080], Space::Screen);
    assert_eq!(
        input.mouse.unwrap().pos,
        WorldPos::from_units(
            Fx::from_int(200).add(Fx(Fx::ONE.raw() / 2)),
            Fx::from_int(400).add(Fx(Fx::ONE.raw() / 2))
        )
    );
}

#[test]
fn bars_preserve_mouse_button_edges_and_leaving_clears_the_screen_pointer() {
    let mut state = InputState::new(ActionMap::default());
    let camera = screen_camera();
    let size = [1600, 720];
    assert!(
        state
            .take_tick_inputs_in(&camera, size, Space::Screen)
            .mouse
            .is_none()
    );

    state.set_cursor_px([159.75, 40.0]);
    state.set_mouse_button(MouseButton::Left, true);
    state.add_wheel_lines(2.0);
    let bar = state
        .take_tick_inputs_in(&camera, size, Space::Screen)
        .mouse
        .unwrap();
    assert_eq!(bar.pos, point(-1, -1));
    assert_eq!(bar.buttons, mouse_buttons::LEFT);
    assert_eq!(bar.wheel, 2);

    state.set_cursor_px([160.0, 40.0]);
    let edge = state
        .take_tick_inputs_in(&camera, size, Space::Screen)
        .mouse
        .unwrap();
    assert_eq!(edge.pos, point(0, 40));
    assert_eq!(edge.buttons, mouse_buttons::LEFT);
    assert_eq!(edge.wheel, 0);

    state.set_cursor_px([1440.0, 40.0]);
    assert_eq!(
        state
            .take_tick_inputs_in(&camera, size, Space::Screen)
            .mouse
            .unwrap()
            .pos,
        point(-1, -1)
    );
    assert!(
        state
            .take_tick_inputs_in(&camera, [0, 0], Space::Screen)
            .mouse
            .is_none()
    );

    state.cursor_left();
    assert!(
        state
            .take_tick_inputs_in(&camera, size, Space::Screen)
            .mouse
            .is_none()
    );
    assert_eq!(
        state.take_tick_inputs(&camera, size).mouse.unwrap().buttons,
        0
    );
}

#[test]
fn existing_games_and_input_callers_still_use_world_space() {
    let pong = Pong::init(&Default::default(), 1).unwrap();
    let lantern = Lantern::init(&Default::default(), 1).unwrap();
    assert_eq!(Pong::mouse_space(&pong), Space::World);
    assert_eq!(Lantern::mouse_space(&lantern), Space::World);

    let mut state = InputState::new(ActionMap::default());
    let mut camera = screen_camera();
    camera.center = point(5000, -2000);
    state.set_cursor_px([800.0, 360.0]);
    let legacy = state.take_tick_inputs(&camera, [1600, 720]);
    assert_eq!(legacy.mouse.unwrap().pos, camera.center);
    assert_eq!(
        state.take_tick_inputs_in(&camera, [1600, 720], Space::World),
        legacy
    );
}
