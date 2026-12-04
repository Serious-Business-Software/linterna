//! Browser batches and frozen replays use the same contract fixtures as the desktop runner.

use game::{Inputs, Space, WorldPos};
use render::present::Camera;
use runtime::input::{
    ActionManifest, ActionMap, AxisSlot, AxisSource, Binding, DefaultResolver, DeviceEvent as D,
    DigitalSource, HostEvent, InputBackend, KeyCode, LiveInput, MouseButton, PadAxis, PadButton,
    RecordedControl, SignedAxis,
};
use web::input::WebInput;
use winit::event::MouseButton as WinitMouseButton;
use winit::keyboard::KeyCode as WinitKeyCode;

fn frozen(name: &str) -> String {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/input-contract")
        .join(name);
    std::fs::read_to_string(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()))
}

fn axis(sources: Vec<AxisSource>) -> Binding {
    Binding::Axis {
        negative: vec![],
        positive: vec![],
        analog: sources
            .into_iter()
            .map(|source| SignedAxis {
                source,
                inverted: false,
            })
            .collect(),
    }
}

fn manifest() -> ActionManifest {
    use DigitalSource::{Key, Mouse, Pad, Tap};
    let mut manifest = ActionManifest {
        targets: [
            ("action".into(), RecordedControl::Button(0)),
            ("move_x".into(), RecordedControl::Axis(AxisSlot::X)),
            ("move_y".into(), RecordedControl::Axis(AxisSlot::Y)),
        ]
        .into(),
        ..ActionManifest::default()
    };
    for bindings in &mut manifest.defaults {
        bindings.insert(
            "action".into(),
            Binding::Button(vec![Pad(PadButton::South)]),
        );
        bindings.insert("move_x".into(), axis(vec![AxisSource::Pad(PadAxis::LeftX)]));
        bindings.insert("move_y".into(), axis(vec![AxisSource::Pad(PadAxis::LeftY)]));
    }
    let first = &mut manifest.defaults[0];
    first.insert(
        "action".into(),
        Binding::Button(vec![
            Pad(PadButton::South),
            Key(KeyCode::KeyJ),
            Mouse(MouseButton::Left),
            Tap,
        ]),
    );
    first.insert(
        "move_x".into(),
        Binding::Axis {
            negative: vec![Key(KeyCode::KeyA)],
            positive: vec![Key(KeyCode::KeyD)],
            analog: vec![
                SignedAxis {
                    source: AxisSource::Pad(PadAxis::LeftX),
                    inverted: false,
                },
                SignedAxis {
                    source: AxisSource::DragX,
                    inverted: false,
                },
                SignedAxis {
                    source: AxisSource::Pinch,
                    inverted: false,
                },
            ],
        },
    );
    first.insert(
        "move_y".into(),
        Binding::Axis {
            negative: vec![Key(KeyCode::KeyS)],
            positive: vec![Key(KeyCode::KeyW)],
            analog: vec![
                SignedAxis {
                    source: AxisSource::Pad(PadAxis::LeftY),
                    inverted: false,
                },
                SignedAxis {
                    source: AxisSource::DragY,
                    inverted: false,
                },
            ],
        },
    );
    manifest
}

fn tick(input: &mut WebInput, live: &mut LiveInput) -> Inputs {
    let mut events: Vec<HostEvent> = vec![];
    input.drain(&mut events);
    live.ingest(&events);
    live.sample(
        &DefaultResolver,
        &Camera::follow(WorldPos::default(), 10., 16. / 9.),
        Space::Screen,
    )
}

#[test]
fn browser_batches_match_the_cross_platform_fixture() {
    let map = ActionMap::from_profile(&manifest(), &Default::default()).unwrap();
    let mut live = LiveInput::new(map, [1280, 720]);
    let mut input = WebInput::new();

    input.key(WinitKeyCode::KeyD, true);
    input.pointer([640., 360.]);
    input.mouse_button(WinitMouseButton::Left, true);
    input.device(D::PadConnected(3));
    input.device(D::PadAxis(3, PadAxis::LeftX, 1.));
    input.device(D::PadConnected(9));
    input.device(D::PadButton(9, PadButton::South, true));
    let first = tick(&mut input, &mut live);

    input.wheel_lines(1.5);
    input.device(D::PadDisconnected(3));
    let second = tick(&mut input, &mut live);

    input.wheel_pixels(8.);
    input.key(WinitKeyCode::KeyD, false);
    let third = tick(&mut input, &mut live);

    let expected: Vec<Inputs> = serde_json::from_str(&frozen("same-batches.json")).unwrap();
    assert_eq!([first, second, third].as_slice(), expected);
}

#[test]
fn frozen_contract_replays_and_saves_verify_through_web() {
    for (game, replay_hash, save_hash) in [
        ("pong", "36c22fa30c3a0518", "c87991358d0e0472"),
        ("lantern", "1c9293ff0315e9d4", "5703cf48951190ec"),
    ] {
        let replay = frozen(&format!("{game}-replay.json"));
        assert_eq!(
            web::verify_game_replay(game, &replay).unwrap(),
            replay_hash,
            "{game} replay"
        );
        let short = frozen(&format!("{game}-short-replay.json"));
        assert_eq!(
            web::verify_game_replay(game, &short).unwrap(),
            replay_hash,
            "{game} short replay"
        );
        assert_eq!(web::game_replay_hash(game, &short), replay_hash);
        assert!(web::game_replay_hash(game, "{").starts_with("error:"));
        let save = frozen(&format!("{game}-shell.json"));
        assert_eq!(
            web::verify_game_save(game, &save).unwrap(),
            save_hash,
            "{game} shell save"
        );
        assert_eq!(web::game_save_hash(game, &save), save_hash);
        assert!(web::game_save_hash(game, "{").starts_with("error:"));
    }
    assert!(web::verify_game_replay("unknown", "{}").is_err());
    assert!(web::verify_game_save("unknown", "{}").is_err());
}
