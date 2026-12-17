//! End-to-end test of the web player input path (`WebDevTools` -> `WebInput` -> `LiveInput` ->
//! `Session::step` -> `Session::record`): verifies that no previously held or newly pressed game
//! key (nor pointer button / pad input) survives the developer console opening into recorded tick
//! inputs, and that held keys do not stick after closing.

use game::Space;
use game::session::Session;
use pong::{Pong, PongConfig};
use render::present::Camera;
use runtime::bindings::{ActionMap as LegacyMap, PadButton};
use runtime::input::{
    DefaultResolver, DeviceEvent as D, InputBackend, KeyCode, LiveInput, PadAxis, import_legacy,
};
use web::dev_tools::WebDevTools;
use web::input::{WebInput, key};
use winit::event::MouseButton as WinitMouse;
use winit::keyboard::KeyCode as WinitKey;

fn camera() -> Camera {
    Camera::follow(fixed::WorldPos::default(), 10.0, 16.0 / 9.0)
}

fn route_web_key(
    dev: &mut WebDevTools,
    host: &mut WebInput,
    code: WinitKey,
    down: bool,
    text: Option<&str>,
    session: &Session<Pong>,
) {
    if !dev.handle_key(key(code), down, false, text, false, session) {
        host.key(code, down);
    }
}

fn step_web_frame(
    dev: &mut WebDevTools,
    host: &mut WebInput,
    input: &mut LiveInput,
    session: &mut Session<Pong>,
) {
    let mut events = Vec::new();
    host.drain(&mut events);
    input.ingest(&events);
    if dev.take_clear_keys() {
        input.clear_controls();
    }
    let sampled = input.sample(&DefaultResolver, &camera(), Space::World);
    session.step(&sampled);
}

#[test]
fn web_player_path_prevents_any_game_key_from_surviving_console_open() {
    let mut session = Session::<Pong>::new(PongConfig::default(), 7, 60).unwrap();
    let mut dev = WebDevTools::for_game::<Pong>();
    let mut host = WebInput::new();
    let map = import_legacy(&LegacyMap::default()).unwrap();
    let mut input = LiveInput::new(map, [1280, 720]);

    // Frame 1 (tick 0): player holds W, left mouse button, and pad stick/button while playing.
    host.device(D::PadConnected(1));
    host.pointer([640.0, 360.0]);
    host.mouse_button(WinitMouse::Left, true);
    host.device(D::PadButton(1, PadButton::South, true));
    host.device(D::PadAxis(1, PadAxis::LeftX, 1.0));
    route_web_key(
        &mut dev,
        &mut host,
        WinitKey::KeyW,
        true,
        Some("w"),
        &session,
    );
    step_web_frame(&mut dev, &mut host, &mut input, &mut session);

    // Frame 2 (tick 1): player opens the console while W, mouse, and pad are still held, then
    // types a command key ('s') that would otherwise move down.
    route_web_key(
        &mut dev,
        &mut host,
        WinitKey::Backquote,
        true,
        Some("`"),
        &session,
    );
    route_web_key(
        &mut dev,
        &mut host,
        WinitKey::Backquote,
        false,
        None,
        &session,
    );
    assert!(dev.console.is_open());
    route_web_key(
        &mut dev,
        &mut host,
        WinitKey::KeyS,
        true,
        Some("s"),
        &session,
    );
    route_web_key(&mut dev, &mut host, WinitKey::KeyS, false, None, &session);
    step_web_frame(&mut dev, &mut host, &mut input, &mut session);

    // Frame 3 (tick 2): W is released while the console is open (release swallowed by console),
    // and another click/pad event arrives while open.
    route_web_key(&mut dev, &mut host, WinitKey::KeyW, false, None, &session);
    host.mouse_button(WinitMouse::Right, true);
    host.device(D::PadButton(1, PadButton::Start, true));
    step_web_frame(&mut dev, &mut host, &mut input, &mut session);

    // Frame 4 (tick 3): console closes with Escape; no lingering W or pad input may leak.
    route_web_key(&mut dev, &mut host, WinitKey::Escape, true, None, &session);
    route_web_key(&mut dev, &mut host, WinitKey::Escape, false, None, &session);
    assert!(!dev.console.is_open());
    step_web_frame(&mut dev, &mut host, &mut input, &mut session);

    // Frame 5 (tick 4): pressing KeyW after closing works immediately.
    route_web_key(
        &mut dev,
        &mut host,
        WinitKey::KeyW,
        true,
        Some("w"),
        &session,
    );
    step_web_frame(&mut dev, &mut host, &mut input, &mut session);

    let recorded = &session.record().inputs;
    assert_eq!(recorded.len(), 5);

    // Tick 0: gameplay inputs recorded before console opened.
    assert_eq!(recorded[0].players[0].axis, [1, 1]);
    assert_ne!(recorded[0].players[0].buttons, 0);
    assert_ne!(recorded[0].mouse.unwrap().buttons, 0);

    // Ticks 1 & 2: while console opened and remained open, zero keys/buttons/axes survived.
    for tick in [1usize, 2] {
        assert_eq!(
            recorded[tick].players[0].axis,
            [0, 0],
            "tick {tick} leaked axis while console open"
        );
        assert_eq!(
            recorded[tick].players[0].buttons, 0,
            "tick {tick} leaked buttons while console open"
        );
        assert_eq!(
            recorded[tick].mouse.unwrap().buttons,
            0,
            "tick {tick} leaked mouse button while console open"
        );
    }

    // Tick 3: after closing with no keys pressed, previously held W did not stick.
    assert_eq!(recorded[3].players[0].axis, [0, 0]);
    assert_eq!(recorded[3].players[0].buttons, 0);

    // Tick 4: fresh W press after closing is recorded cleanly.
    assert_eq!(recorded[4].players[0].axis, [0, 1]);
    assert_eq!(dev.console.input(), "s");
    // Sanity check: KeyW mapping matches runtime KeyCode::KeyW.
    assert_eq!(key(WinitKey::KeyW), Some(KeyCode::KeyW));
}
