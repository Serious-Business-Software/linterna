use crate::input_fixture::Fixture;
use game::{Fx, Inputs, Space, WorldPos};
use render::present::Camera;
use runtime::input::{DeviceEvent as D, HostEvent as H, MouseButton, PadAxis};

pub fn quantization_cases(input: &mut Fixture) {
    let initial = [
        H::Device(D::PadConnected(7)),
        H::Device(D::Pointer([640.5, 360.25])),
        H::Device(D::WheelLines(f32::INFINITY)),
    ];
    input.live.ingest(&initial);
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/input-contract/quantization.json");
    let golden: [Inputs; 4] = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();

    let above_deadzone = f32::from_bits(0.25_f32.to_bits() + 1);
    for ((x, y), expected) in [
        (0.25, -0.25),
        (above_deadzone, -above_deadzone),
        (45., -12.),
        (f32::NAN, f32::INFINITY),
    ]
    .into_iter()
    .zip(golden)
    {
        let actual = input.tick(&[
            H::Device(D::PadAxis(7, PadAxis::LeftX, x)),
            H::Device(D::PadAxis(7, PadAxis::LeftY, y)),
            H::Device(D::Pointer([f32::NAN, 1.])),
        ]);
        assert_eq!(actual, expected);
    }
    let out = input.tick(&[
        H::Device(D::WheelLines(80_000.)),
        H::Device(D::WheelLines(-0.5)),
    ]);
    assert_eq!(out.mouse.unwrap().wheel, i16::MAX - 1);
    assert_eq!(
        input
            .tick(&[H::Device(D::WheelPixels(8.))])
            .mouse
            .unwrap()
            .wheel,
        1
    );
    let out = input.tick(&[H::Device(D::WheelLines(-80_000.))]);
    assert_eq!(out.mouse.unwrap().wheel, i16::MIN);
    assert_eq!(input.tick(&[]).mouse.unwrap().wheel, 0);
}

pub fn mouse_cases(input: &mut Fixture) {
    let center = [H::Device(D::Pointer([640., 360.]))];
    let point = |x, y| WorldPos::from_units(Fx::from_int(x), Fx::from_int(y));
    assert_eq!(input.tick(&[]), Inputs::default());
    input.space = Space::World;
    input.camera = Camera::follow(point(2040, -1), 32., 2.);
    assert_eq!(input.tick(&center).mouse.unwrap().pos, point(2040, -1));
    let corner = input.tick(&[H::Device(D::Pointer([960., 180.]))]);
    assert_eq!(corner.mouse.unwrap().pos, point(2072, 15));
    input.camera = Camera::follow(point(-2049, 1025), 9., 1.);
    input.tick(&center);
    assert_eq!(input.tick(&[]).mouse.unwrap().pos, point(-2049, 1025));
    input.live.ingest(&[H::Viewport([0, 0])]);
    assert_eq!(input.tick(&[]).mouse.unwrap().pos, point(-2049, 1025));

    input.space = Space::Screen;
    assert_eq!(input.tick(&[]).mouse, None);
    input.live.ingest(&[H::Viewport([1600, 720])]);
    let bars = input
        .tick(&[
            H::Device(D::Pointer([20., 10.])),
            H::Device(D::MouseButton(MouseButton::Left, true)),
        ])
        .mouse
        .unwrap();
    assert_eq!(bars.pos, point(-1, -1));
    assert_eq!(bars.buttons, 1);
    let inner = input
        .tick(&[H::Device(D::Pointer([800., 360.]))])
        .mouse
        .unwrap();
    assert_eq!(inner.pos, point(640, 360));
    let left = input.tick(&[H::Device(D::PointerLeft)]);
    assert_eq!(left.mouse, None);
    assert_eq!(left.players[0].buttons, 0);
}
