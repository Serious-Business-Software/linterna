//! The runner imports legacy maps and drains I-2's real desktop window backend.

use fixed::WorldPos;
use game::Space;
use render::present::Camera;
use runtime::bindings::ActionMap as LegacyMap;
use runtime::game_runner::{runner_input_map, shell_input_map};
use runtime::input::desktop::{DesktopBackend, SharedDesktop, WindowInput, key_code, mouse_button};
use runtime::input::{
    ActionMap, Binding, DigitalSource, KeyCode, MouseButton, RunnerInput, import_legacy,
};
use winit::event::MouseButton as WinitMouseButton;
use winit::keyboard::KeyCode as WinitKey;

fn camera() -> Camera {
    Camera::follow(WorldPos::default(), 10., 16. / 9.)
}

#[test]
fn window_keys_and_mouse_map_to_the_engine_host_types() {
    for code in [
        WinitKey::KeyW,
        WinitKey::KeyA,
        WinitKey::KeyS,
        WinitKey::KeyD,
        WinitKey::Space,
        WinitKey::ShiftLeft,
        WinitKey::ArrowUp,
        WinitKey::Escape,
        WinitKey::Enter,
        WinitKey::NumpadEnter,
        WinitKey::F12,
    ] {
        let expected: KeyCode = serde_json::from_value(serde_json::json!(format!("{code:?}")))
            .expect("the listed winit keys have engine names");
        assert_eq!(key_code(code), Some(expected), "{code:?}");
    }
    assert_eq!(key_code(WinitKey::F13), None);

    assert_eq!(
        mouse_button(WinitMouseButton::Left),
        Some(MouseButton::Left)
    );
    assert_eq!(
        mouse_button(WinitMouseButton::Right),
        Some(MouseButton::Right)
    );
    assert_eq!(
        mouse_button(WinitMouseButton::Middle),
        Some(MouseButton::Middle)
    );
    assert_eq!(mouse_button(WinitMouseButton::Back), None);
}

#[test]
fn the_runner_imports_a_legacy_session_map() {
    let legacy = LegacyMap::default();
    let from_runner = runner_input_map(&legacy).unwrap();
    let expected = import_legacy(&legacy).unwrap();
    let bindings = |map: &ActionMap| {
        map.bindings(0)
            .map(|(target, binding)| (target, binding.clone()))
            .collect::<Vec<_>>()
    };
    assert_eq!(bindings(&from_runner), bindings(&expected));
    assert_eq!(from_runner.deadzone(), expected.deadzone());
    assert!(
        from_runner
            .bindings(0)
            .any(|(_, binding)| matches!(binding, Binding::Button(v) if !v.is_empty()))
    );
}

#[test]
fn the_shell_map_adds_escape_to_the_shared_back_binding() {
    let legacy = LegacyMap::default();
    let plain = import_legacy(&legacy).unwrap();
    let shell = shell_input_map(legacy).unwrap();
    let has_escape = |map: &ActionMap| match map.binding(0, "back") {
        Some(Binding::Button(sources)) => sources.contains(&DigitalSource::Key(KeyCode::Escape)),
        _ => false,
    };
    assert!(!has_escape(&plain));
    assert!(has_escape(&shell));
}

#[test]
fn the_shared_desktop_backend_feeds_the_runner_frame_seam() {
    let shared = SharedDesktop::new(DesktopBackend::new());
    assert!(shared.push(WindowInput::Key {
        code: WinitKey::KeyD,
        down: true,
        repeat: false,
    }));
    assert!(shared.push(WindowInput::Cursor([640., 360.])));
    assert!(shared.push(WindowInput::MouseButton {
        button: WinitMouseButton::Left,
        down: true,
    }));

    let mut input = RunnerInput::new(
        runner_input_map(&LegacyMap::default()).unwrap(),
        [1280, 720],
    )
    .with_adapter(shared);
    input.begin_frame();
    let out = input.take_tick_inputs(&camera(), Space::World);
    assert_eq!(out.players[0].axis, [1, 0]);
    assert_ne!(out.players[0].buttons, 0);
    assert!(out.mouse.is_some());
}
