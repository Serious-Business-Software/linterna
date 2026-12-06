//! Sleep action bindings do not clash with existing keys, and fast-forward scales frame tick budgets.

use game::buttons;
use render::draw_list::camera_for_view;
use render::present::Camera;
use runtime::bindings::{Action, ActionMap, InputSource, PadButton};
use runtime::game_runner::frame_tick_budget;
use runtime::input_state::InputState;
use winit::keyboard::KeyCode;

#[test]
fn sleep_binding_is_unique_and_maps_to_sleep_button() {
    let map = ActionMap::default();
    let sleep_sources = map.sources(0, Action::Sleep);
    assert!(sleep_sources.contains(&InputSource::Key(KeyCode::KeyZ)));
    assert!(sleep_sources.contains(&InputSource::Pad(PadButton::North)));

    let other_actions = [
        Action::MoveLeft,
        Action::MoveRight,
        Action::MoveDown,
        Action::MoveUp,
        Action::Action,
        Action::Start,
        Action::Back,
        Action::Secondary,
        Action::Run,
        Action::Interact,
    ];
    for action in other_actions {
        for source in sleep_sources {
            assert!(
                !map.sources(0, action).contains(source),
                "sleep source {source:?} clashes with {action:?}"
            );
        }
    }

    let mut state = InputState::new(map);
    state.set_key(KeyCode::KeyZ, true);
    let camera: Camera = camera_for_view(
        &game::View {
            center: fixed::WorldPos::default(),
            half_height: fixed::Fx::from_int(16),
        },
        16.0 / 9.0,
    );
    let inputs = state.take_tick_inputs(&camera, [1280, 720]);
    assert_eq!(inputs.players[0].buttons & buttons::SLEEP, buttons::SLEEP);
    assert_eq!(inputs.players[0].buttons & !buttons::SLEEP, 0);
}

#[test]
fn frame_tick_budget_scales_sleep_fast_forward_without_changing_normal_play() {
    assert_eq!(frame_tick_budget(0, 1), 0);
    assert_eq!(frame_tick_budget(0, 8), 0);
    assert_eq!(frame_tick_budget(1, 1), 1);
    assert_eq!(frame_tick_budget(3, 1), 3);
    assert_eq!(frame_tick_budget(1, 8), 8);
    assert_eq!(frame_tick_budget(2, 8), 8);
}
