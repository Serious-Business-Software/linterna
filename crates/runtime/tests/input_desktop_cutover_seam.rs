//! The desktop runner's frame seam: every platform adapter contributes one ordered batch per frame.

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use game::Space;
use render::present::Camera;
use runtime::bindings::ActionMap as LegacyMap;
use runtime::input::{
    DeviceEvent as D, HostEvent as H, InputBackend, KeyCode, MouseButton, PadId, QueuedInput,
    Rumble, RumbleError, RunnerInput, import_legacy,
};

const VIEWPORT: [u32; 2] = [1280, 720];

struct Script {
    calls: Arc<AtomicUsize>,
    events: Vec<H>,
}

impl Script {
    fn new(calls: &Arc<AtomicUsize>, events: Vec<H>) -> Self {
        Self {
            calls: Arc::clone(calls),
            events,
        }
    }
}

impl InputBackend for Script {
    fn drain(&mut self, out: &mut Vec<H>) {
        self.calls.fetch_add(1, Ordering::SeqCst);
        out.append(&mut self.events);
    }

    fn rumble(&mut self, _pad: PadId, _effect: Rumble) -> Result<(), RumbleError> {
        Err(RumbleError::Unsupported)
    }
}

fn camera() -> Camera {
    Camera::follow(fixed::WorldPos::default(), 10., 16. / 9.)
}

fn runner() -> RunnerInput {
    RunnerInput::new(import_legacy(&LegacyMap::default()).unwrap(), VIEWPORT)
}

#[test]
fn each_adapter_drains_exactly_once_per_frame_in_registration_order() {
    let calls = Arc::new(AtomicUsize::new(0));
    let mut input = runner();
    input.add_adapter(Script::new(
        &calls,
        vec![H::Device(D::Key(KeyCode::KeyD, true))],
    ));
    input.add_adapter(Script::new(
        &calls,
        vec![
            H::Device(D::Pointer([640., 360.])),
            H::Device(D::MouseButton(MouseButton::Left, true)),
        ],
    ));

    input.begin_frame();
    let first = input.take_tick_inputs(&camera(), Space::World);
    assert_eq!(calls.load(Ordering::SeqCst), 2);
    assert_eq!(first.players[0].axis, [1, 0]);
    assert_ne!(first.players[0].buttons, 0);
    assert!(first.mouse.is_some());

    input.begin_frame();
    assert_eq!(calls.load(Ordering::SeqCst), 4);
    input.take_tick_inputs(&camera(), Space::World);
}

#[test]
fn queued_window_events_use_the_same_frame_seam() {
    let mut input = runner();
    input.push_device(D::Key(KeyCode::KeyW, true));
    input.begin_frame();
    assert_eq!(
        input.take_tick_inputs(&camera(), Space::World).players[0].axis,
        [0, 1]
    );

    input.push_device(D::Key(KeyCode::KeyW, false));
    input.push_device(D::Key(KeyCode::KeyS, true));
    input.begin_frame();
    assert_eq!(
        input.take_tick_inputs(&camera(), Space::World).players[0].axis,
        [0, -1]
    );
}

#[test]
fn held_levels_persist_and_wheel_impulses_drain_once() {
    let mut input = runner();
    input.push_device(D::Key(KeyCode::KeyD, true));
    input.push(H::Device(D::WheelLines(1.5)));
    input.begin_frame();
    let first = input.take_tick_inputs(&camera(), Space::World);
    assert_eq!(first.players[0].axis, [1, 0]);
    assert_eq!(first.mouse.unwrap().wheel, 1);

    input.begin_frame();
    let second = input.take_tick_inputs(&camera(), Space::World);
    assert_eq!(second.players[0].axis, [1, 0]);
    assert_eq!(second.mouse.unwrap().wheel, 0);
}

#[test]
fn a_queued_input_is_an_input_backend_without_a_device() {
    let mut queued = QueuedInput::default();
    queued.push_device(D::Key(KeyCode::KeyA, true));
    let mut out = vec![];
    InputBackend::drain(&mut queued, &mut out);
    assert_eq!(out, [H::Device(D::Key(KeyCode::KeyA, true))]);
}
