use crate::input_fixture::Fixture;
use game::{Inputs, PlayerInput};
use runtime::input::{
    Capture, DeviceEvent as D, HostEvent as H, KeyCode, MouseButton, PadAxis, PadButton, TextEvent,
};

pub fn pad_cases(input: &mut Fixture) {
    let out = input.tick(&[
        H::Device(D::PadConnected(9)),
        H::Device(D::PadConnected(2)),
        H::Device(D::Key(KeyCode::KeyD, true)),
        H::Device(D::Pointer([1., 1.])),
        H::Device(D::MouseButton(MouseButton::Left, true)),
        H::Device(D::PadAxis(9, PadAxis::LeftY, 1.)),
        H::Device(D::PadAxis(2, PadAxis::LeftX, -1.)),
        H::Device(D::PadButton(2, PadButton::South, true)),
    ]);
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/input-contract/pad-slots.json");
    let expected: [Inputs; 1] = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
    assert_eq!(out, expected[0]);
    assert_eq!(input.live.pad_for_player(0), Some(9));
    assert_eq!(input.live.pad_for_player(1), Some(2));
    assert_eq!(
        out.players,
        [
            PlayerInput {
                axis: [1, 1],
                buttons: 1
            },
            PlayerInput {
                axis: [-1, 0],
                buttons: 1
            },
            PlayerInput::default(),
            PlayerInput::default(),
        ]
    );
}

pub fn disconnect_cases(input: &mut Fixture) {
    let connections = [9, 3, 6, 4, 1].map(|id| H::Device(D::PadConnected(id)));
    input.tick(&connections);
    let out = input.tick(&[
        H::Device(D::PadButton(9, PadButton::South, true)),
        H::Device(D::PadButton(3, PadButton::South, true)),
        H::Device(D::PadButton(1, PadButton::South, true)),
        H::Device(D::PadAxis(1, PadAxis::LeftX, 1.)),
    ]);
    assert_eq!(out.players.map(|p| p.buttons), [1, 1, 0, 0]);
    let out = input.tick(&[
        H::Device(D::PadDisconnected(3)),
        H::Device(D::PadButton(3, PadButton::South, true)),
        H::Device(D::PadDisconnected(333)),
    ]);
    assert_eq!(
        std::array::from_fn::<_, 4, _>(|player| input.live.pad_for_player(player)),
        [Some(9), Some(1), Some(6), Some(4),]
    );
    assert_eq!(out.players.map(|p| p.buttons), [1, 0, 0, 0]);
    assert_eq!(out.players[1].axis, [0, 0]);
    let out = input.tick(&[H::Device(D::PadButton(1, PadButton::South, true))]);
    assert_eq!(out.players.map(|p| p.buttons), [1, 1, 0, 0]);
}

pub fn focus_cases(input: &mut Fixture) {
    let pad = 7;
    let out = input.tick(&[
        H::Device(D::PadConnected(pad)),
        H::Device(D::PadButton(pad, PadButton::South, true)),
        H::Device(D::PadAxis(pad, PadAxis::LeftX, 1.)),
        H::Device(D::Pointer([640., 360.])),
        H::Device(D::WheelLines(0.75)),
        H::Capture(Capture::TextField),
        H::Text(TextEvent::Preedit("é".into())),
        H::Capture(Capture::Play),
        H::Device(D::Key(KeyCode::KeyD, true)),
    ]);
    assert_eq!(
        out.players[0],
        PlayerInput {
            axis: [1, 0],
            buttons: 1
        }
    );
    let out = input.tick(&[
        H::Device(D::Focus(false)),
        H::Device(D::PadButton(pad, PadButton::South, true)),
        H::Device(D::PadAxis(pad, PadAxis::LeftX, 1.)),
        H::Device(D::Key(KeyCode::KeyJ, true)),
        H::Capture(Capture::TextField),
        H::Text(TextEvent::Commit("é".into())),
    ]);
    assert_eq!(out, Inputs::default());
    assert_eq!(input.live.pad_for_player(0), Some(pad));
    let mut text = vec![];
    input.live.take_text(&mut text);
    assert!(text.is_empty());
    let out = input.tick(&[
        H::Device(D::Focus(true)),
        H::Capture(Capture::Play),
        H::Device(D::PadAxis(pad, PadAxis::LeftX, -1.)),
        H::Device(D::Pointer([640., 360.])),
        H::Device(D::WheelLines(0.25)),
    ]);
    assert_eq!(
        out.players[0],
        PlayerInput {
            axis: [-1, 0],
            buttons: 0
        }
    );
    assert_eq!(out.mouse.unwrap().wheel, 0);
    let fresh = input.tick(&[H::Device(D::PadButton(pad, PadButton::South, true))]);
    assert_eq!(fresh.players[0].buttons, 1);
}
