//! Gamepad polling reached through the runtime crate. It lives with the app's tests because the runtime's gamepad
//! module is behind the `gamepad` feature, which the app always enables.

use fixed::{Fx, WorldPos};
use render::present::Camera;
use runtime::bindings::{ActionMap, PadButton};
use runtime::gamepad::{GamepadEvent, GamepadPoller, GamepadSource};
use runtime::input_state::InputState;
use std::collections::{BTreeMap, VecDeque};
use std::sync::{Arc, Mutex};

fn cam() -> Camera {
    Camera {
        center: WorldPos::from_units(Fx::ZERO, Fx::ZERO),
        half_extent_units: [16.0, 9.0],
    }
}

#[derive(Default)]
struct FakeState {
    events: VecDeque<GamepadEvent>,
    sticks: BTreeMap<u64, [f32; 2]>,
}

#[derive(Clone, Default)]
struct FakeSource(Arc<Mutex<FakeState>>);

impl FakeSource {
    fn push(&self, ev: GamepadEvent) {
        self.0.lock().unwrap().events.push_back(ev);
    }

    fn queued(&self) -> usize {
        self.0.lock().unwrap().events.len()
    }
}

impl GamepadSource for FakeSource {
    fn next_event(&mut self) -> Option<GamepadEvent> {
        let mut state = self.0.lock().unwrap();
        let ev = state.events.pop_front()?;
        if let GamepadEvent::LeftStick { id, stick } = ev {
            state.sticks.insert(id, stick);
        }
        Some(ev)
    }

    fn for_each_connected_stick(&self, visit: &mut dyn FnMut(u64, [f32; 2])) {
        for (&id, &stick) in &self.0.lock().unwrap().sticks {
            visit(id, stick);
        }
    }
}

#[test]
fn unfocused_events_are_drained_and_not_replayed() {
    let fake = FakeSource::default();
    fake.0.lock().unwrap().sticks.insert(10, [0.0, 0.0]);
    let mut poller = GamepadPoller::from_source(fake.clone());
    let mut input = InputState::new(ActionMap::default());
    fake.push(GamepadEvent::Button {
        id: 10,
        button: PadButton::South,
        down: true,
    });
    poller.poll_if_focused(false, &mut input);
    assert_eq!(fake.queued(), 0);
    poller.poll_if_focused(true, &mut input);
    assert_eq!(
        input.take_tick_inputs(&cam(), [1280, 720]).players[0].buttons,
        0
    );
}

#[test]
fn a_held_stick_is_synced_on_refocus() {
    let fake = FakeSource::default();
    fake.0.lock().unwrap().sticks.insert(10, [0.0, 0.0]);
    let mut poller = GamepadPoller::from_source(fake.clone());
    let mut input = InputState::new(ActionMap::default());
    poller.poll_if_focused(false, &mut input);
    fake.push(GamepadEvent::LeftStick {
        id: 10,
        stick: [0.9, -0.8],
    });
    poller.poll_if_focused(false, &mut input);
    assert_eq!(
        input.take_tick_inputs(&cam(), [1280, 720]).players[0].axis,
        [0, 0]
    );
    poller.poll_if_focused(true, &mut input);
    assert_eq!(
        input.take_tick_inputs(&cam(), [1280, 720]).players[0].axis,
        [1, -1]
    );
}
