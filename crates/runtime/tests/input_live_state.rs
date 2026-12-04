//! The production shared state handles held controls, pads, focus, capture, and mouse projection.

#[allow(dead_code)]
mod input_resolver;

use fixed::{Fx, WorldPos};
use game::{Inputs, PlayerInput, Space};
use input_resolver::manifest;
use render::present::Camera;
use runtime::input::{
    ActionMap, Capture, DefaultResolver, DeviceEvent as D, HostEvent as H, KeyCode, LiveInput,
    LiveState, MouseButton, PadAxis, PadButton, TextEvent,
};

const VIEWPORT: [u32; 2] = [1280, 720];

fn camera() -> Camera {
    Camera::follow(WorldPos::default(), 10., 16. / 9.)
}

fn live() -> LiveInput {
    LiveInput::new(
        ActionMap::from_profile(&manifest(), &Default::default()).unwrap(),
        VIEWPORT,
    )
}

fn tick(live: &mut LiveInput, events: &[H]) -> Inputs {
    live.ingest(events);
    live.sample(&DefaultResolver, &camera(), Space::Screen)
}

#[test]
fn held_keys_pads_and_aim_resolve_through_the_default_state() {
    let mut live = live();
    let out = tick(
        &mut live,
        &[
            H::Device(D::PadConnected(9)),
            H::Device(D::PadConnected(2)),
            H::Device(D::Key(KeyCode::KeyD, true)),
            H::Device(D::Pointer([640., 360.])),
            H::Device(D::MouseButton(MouseButton::Left, true)),
            H::Device(D::PadAxis(9, PadAxis::LeftY, 1.)),
            H::Device(D::PadAxis(9, PadAxis::RightX, 1.)),
            H::Device(D::PadAxis(2, PadAxis::LeftX, -1.)),
            H::Device(D::PadButton(2, PadButton::South, true)),
        ],
    );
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
    assert_eq!(out.aim(0), Some([i16::MAX, 0]));
    assert_eq!(live.pad_for_player(0), Some(9));
    assert_eq!(live.pad_for_player(1), Some(2));
}

#[test]
fn focus_loss_drops_levels_but_keeps_the_assignment() {
    let mut live = live();
    let held = [
        H::Device(D::PadConnected(7)),
        H::Device(D::PadButton(7, PadButton::South, true)),
        H::Device(D::PadAxis(7, PadAxis::LeftX, 1.)),
        H::Device(D::Key(KeyCode::KeyD, true)),
    ];
    assert_ne!(tick(&mut live, &held), Inputs::default());
    let out = tick(&mut live, &[H::Device(D::Focus(false))]);
    assert_eq!(out, Inputs::default());
    assert_eq!(live.pad_for_player(0), Some(7));
    let out = tick(&mut live, &[H::Device(D::Focus(true))]);
    assert_eq!(out, Inputs::default());
    let out = tick(
        &mut live,
        &[
            H::Device(D::PadAxis(7, PadAxis::LeftX, -1.)),
            H::Device(D::PadButton(7, PadButton::South, true)),
        ],
    );
    assert_eq!(
        out.players[0],
        PlayerInput {
            axis: [-1, 0],
            buttons: 1
        }
    );
}

#[test]
fn disconnecting_promotes_waiting_pads_in_connection_order() {
    let mut live = live();
    let connections = [9, 3, 6, 4, 1].map(|id| H::Device(D::PadConnected(id)));
    tick(&mut live, &connections);
    tick(
        &mut live,
        &[
            H::Device(D::PadButton(9, PadButton::South, true)),
            H::Device(D::PadButton(3, PadButton::South, true)),
            H::Device(D::PadButton(1, PadButton::South, true)),
            H::Device(D::PadAxis(1, PadAxis::LeftX, 1.)),
        ],
    );
    let out = tick(
        &mut live,
        &[
            H::Device(D::PadDisconnected(3)),
            H::Device(D::PadButton(3, PadButton::South, true)),
        ],
    );
    assert_eq!(
        std::array::from_fn::<_, 4, _>(|player| live.pad_for_player(player)),
        [Some(9), Some(1), Some(6), Some(4)]
    );
    assert_eq!(out.players.map(|p| p.buttons), [1, 0, 0, 0]);
    assert_eq!(out.players[1].axis, [0, 0]);
}

#[test]
fn capture_suppresses_device_controls_and_keeps_text_for_fields() {
    let mut live = live();
    assert_eq!(
        tick(&mut live, &[H::Device(D::Key(KeyCode::KeyD, true))]).players[0].axis,
        [1, 0]
    );
    let out = tick(
        &mut live,
        &[
            H::Capture(Capture::TextField),
            H::Device(D::Key(KeyCode::KeyD, true)),
            H::Text(TextEvent::Preedit("に".into())),
            H::Text(TextEvent::Commit("日本語".into())),
        ],
    );
    assert_eq!(out, Inputs::default());
    let mut text = vec![];
    live.take_text(&mut text);
    assert_eq!(
        text,
        [
            TextEvent::Preedit("に".into()),
            TextEvent::Commit("日本語".into())
        ]
    );
    assert_eq!(
        tick(&mut live, &[H::Capture(Capture::Play)]),
        Inputs::default()
    );
    assert_eq!(
        tick(&mut live, &[H::Device(D::Key(KeyCode::KeyD, true))]).players[0].axis,
        [1, 0]
    );
    let out = tick(
        &mut live,
        &[
            H::Capture(Capture::Rebind),
            H::Device(D::PadConnected(7)),
            H::Device(D::PadButton(7, PadButton::South, true)),
            H::Device(D::Key(KeyCode::KeyD, true)),
        ],
    );
    assert_eq!(out, Inputs::default());
    assert_eq!(live.pad_for_player(0), Some(7));
    assert_eq!(
        tick(&mut live, &[H::Capture(Capture::Play)]),
        Inputs::default()
    );
}

#[test]
fn mouse_uses_the_tick_camera_and_screen_letterbox() {
    let live = LiveState::new(VIEWPORT);
    let map = ActionMap::from_profile(&manifest(), &Default::default()).unwrap();
    let mut live = LiveInput::with_state(map, VIEWPORT, live);
    let point = |x, y| WorldPos::from_units(Fx::from_int(x), Fx::from_int(y));
    let out = live.sample(
        &DefaultResolver,
        &Camera::follow(point(2040, -1), 32., 2.),
        Space::World,
    );
    assert_eq!(out.mouse, None);
    let center = [H::Device(D::Pointer([640., 360.]))];
    let out = live.sample(
        &DefaultResolver,
        &Camera::follow(point(2040, -1), 32., 2.),
        Space::World,
    );
    assert_eq!(out.mouse, None);
    live.ingest(&center);
    let out = live.sample(
        &DefaultResolver,
        &Camera::follow(point(2040, -1), 32., 2.),
        Space::World,
    );
    assert_eq!(out.mouse.unwrap().pos, point(2040, -1));
    live.ingest(&[H::Viewport([1600, 720])]);
    live.ingest(&[H::Device(D::Pointer([20., 10.]))]);
    let bars = live.sample(
        &DefaultResolver,
        &Camera::follow(point(2040, -1), 32., 2.),
        Space::Screen,
    );
    assert_eq!(bars.mouse.unwrap().pos, point(-1, -1));
    live.ingest(&[H::Device(D::Pointer([800., 360.]))]);
    let inner = live.sample(
        &DefaultResolver,
        &Camera::follow(point(2040, -1), 32., 2.),
        Space::Screen,
    );
    assert_eq!(inner.mouse.unwrap().pos, point(640, 360));
    live.ingest(&[H::Device(D::PointerLeft)]);
    assert_eq!(
        live.sample(&DefaultResolver, &camera(), Space::Screen)
            .mouse,
        None
    );
}
