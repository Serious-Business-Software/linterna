//! Desktop and controller shoulder bindings map cleanly to `buttons::SHOULDER_L` and `buttons::SHOULDER_R`.

use game::platform::InputKind;
use game::widget::PromptControl;
use game::{Space, WorldPos, buttons};
use render::present::Camera;
use runtime::bindings::{Action, InputSource, PadButton};
use runtime::input::{
    ActionMap, DefaultResolver, DeviceEvent, HostEvent, KeyCode, LiveInput, default_manifest,
    prompt_label,
};
use runtime::input_state::InputState;
use ui::{PromptTable, UiControls};

#[test]
fn keyboard_and_controller_shoulders_reach_inputs_and_prompts() {
    let legacy = runtime::bindings::ActionMap::default();
    assert!(
        legacy
            .sources(0, Action::ShoulderLeft)
            .contains(&InputSource::Key(winit::keyboard::KeyCode::KeyQ))
    );
    assert!(
        legacy
            .sources(0, Action::ShoulderLeft)
            .contains(&InputSource::Pad(PadButton::LeftBumper))
    );
    assert!(
        legacy
            .sources(0, Action::ShoulderRight)
            .contains(&InputSource::Key(winit::keyboard::KeyCode::KeyR))
    );
    assert!(
        legacy
            .sources(0, Action::ShoulderRight)
            .contains(&InputSource::Pad(PadButton::RightBumper))
    );

    let cam = Camera::follow(WorldPos::default(), 10.0, 16.0 / 9.0);
    let mut old = InputState::new(legacy);
    old.set_key(winit::keyboard::KeyCode::KeyQ, true);
    old.set_pad_button(0, PadButton::RightBumper, true);
    let sampled_old = old.take_tick_inputs_in(&cam, [1280, 720], Space::World);
    assert_eq!(
        sampled_old.players[0].buttons,
        buttons::SHOULDER_L | buttons::SHOULDER_R
    );

    let shared = ActionMap::from_profile(&default_manifest(), &Default::default()).unwrap();
    let mut live = LiveInput::new(shared.clone(), [1280, 720]);
    live.ingest(&[
        HostEvent::Device(DeviceEvent::PadConnected(1)),
        HostEvent::Device(DeviceEvent::Key(KeyCode::KeyQ, true)),
        HostEvent::Device(DeviceEvent::PadButton(1, PadButton::RightBumper, true)),
    ]);
    let sampled_live = live.sample(&DefaultResolver, &cam, Space::World);
    assert_eq!(
        sampled_live.players[0].buttons,
        buttons::SHOULDER_L | buttons::SHOULDER_R
    );

    let prompts = PromptTable::from_bindings(&UiControls::default(), |bit, kind| {
        prompt_label(&shared, bit, kind)
    });
    assert_eq!(
        prompts.label(
            PromptControl::Button(buttons::SHOULDER_L),
            InputKind::KeyboardMouse
        ),
        "Q"
    );
    assert_eq!(
        prompts.label(
            PromptControl::Button(buttons::SHOULDER_L),
            InputKind::Controller
        ),
        "LB"
    );
    assert_eq!(
        prompts.label(
            PromptControl::Button(buttons::SHOULDER_R),
            InputKind::Controller
        ),
        "RB"
    );
}
