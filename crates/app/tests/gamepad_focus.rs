//! Verifies unfocused gamepad event draining and refocus stick re-reading without real devices.

use app::bindings::{ActionMap, PadButton};
use app::gamepad::{GamepadEvent, GamepadPoller, GamepadSource};
use app::input_state::InputState;
use fixed::{Fx, WorldPos};
use game::buttons;
use render::present::Camera;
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
    connected_sticks: BTreeMap<u64, [f32; 2]>,
    pending_connect_sticks: BTreeMap<u64, [f32; 2]>,
}

#[derive(Clone, Default)]
struct FakeSource(Arc<Mutex<FakeState>>);

impl FakeSource {
    fn connect_initial(&self, id: u64, stick: [f32; 2]) {
        self.0.lock().unwrap().connected_sticks.insert(id, stick);
    }

    fn set_stick_on_connect(&self, id: u64, stick: [f32; 2]) {
        self.0
            .lock()
            .unwrap()
            .pending_connect_sticks
            .insert(id, stick);
    }

    fn push(&self, ev: GamepadEvent) {
        self.0.lock().unwrap().events.push_back(ev);
    }

    fn queued_len(&self) -> usize {
        self.0.lock().unwrap().events.len()
    }
}

impl GamepadSource for FakeSource {
    fn next_event(&mut self) -> Option<GamepadEvent> {
        let mut state = self.0.lock().unwrap();
        let ev = state.events.pop_front()?;
        match ev {
            GamepadEvent::Connected(id) => {
                let stick = state
                    .pending_connect_sticks
                    .remove(&id)
                    .unwrap_or([0.0, 0.0]);
                state.connected_sticks.insert(id, stick);
            }
            GamepadEvent::Disconnected(id) => {
                state.connected_sticks.remove(&id);
            }
            GamepadEvent::LeftStick { id, stick } => {
                state.connected_sticks.insert(id, stick);
            }
            GamepadEvent::Button { .. } | GamepadEvent::Other => {}
        }
        Some(ev)
    }

    fn for_each_connected_stick(&self, visit: &mut dyn FnMut(u64, [f32; 2])) {
        let state = self.0.lock().unwrap();
        for (&id, &stick) in &state.connected_sticks {
            visit(id, stick);
        }
    }
}

#[test]
fn unfocused_events_are_drained_and_never_replay_on_refocus() {
    let fake = FakeSource::default();
    fake.connect_initial(10, [0.0, 0.0]);
    let mut poller = GamepadPoller::from_source(fake.clone());
    let mut input = InputState::new(ActionMap::default());

    fake.push(GamepadEvent::Button {
        id: 10,
        button: PadButton::South,
        down: true,
    });
    fake.push(GamepadEvent::Button {
        id: 10,
        button: PadButton::East,
        down: true,
    });
    poller.poll_if_focused(false, &mut input);

    assert_eq!(
        fake.queued_len(),
        0,
        "unfocused poll must drain pending events"
    );
    let unfocused = input.take_tick_inputs(&cam(), [1280, 720]);
    assert_eq!(unfocused.players[0].buttons, 0);
    assert_eq!(unfocused.players[0].axis, [0, 0]);

    // Refocusing with no new events must not replay any button presses from while unfocused.
    poller.poll_if_focused(true, &mut input);
    let refocused = input.take_tick_inputs(&cam(), [1280, 720]);
    assert_eq!(refocused.players[0].buttons, 0);
    assert_eq!(refocused.players[0].axis, [0, 0]);

    // Subsequent focused input still works normally.
    fake.push(GamepadEvent::Button {
        id: 10,
        button: PadButton::South,
        down: true,
    });
    poller.poll_if_focused(true, &mut input);
    let active = input.take_tick_inputs(&cam(), [1280, 720]);
    assert_ne!(active.players[0].buttons & buttons::ACTION, 0);
}

#[test]
fn refocus_reads_held_stick_state_without_waiting_for_motion() {
    let fake = FakeSource::default();
    fake.connect_initial(10, [0.0, 0.0]);
    let mut poller = GamepadPoller::from_source(fake.clone());
    let mut input = InputState::new(ActionMap::default());

    // Move stick while focused.
    fake.push(GamepadEvent::LeftStick {
        id: 10,
        stick: [0.9, -0.8],
    });
    poller.poll_if_focused(true, &mut input);
    assert_eq!(
        input.take_tick_inputs(&cam(), [1280, 720]).players[0].axis,
        [1, -1]
    );

    // Lose focus: stick clears to zero even though the physical stick is still held.
    poller.poll_if_focused(false, &mut input);
    assert_eq!(
        input.take_tick_inputs(&cam(), [1280, 720]).players[0].axis,
        [0, 0]
    );

    // Refocus with zero new events: held stick must be restored immediately.
    poller.poll_if_focused(true, &mut input);
    assert_eq!(
        input.take_tick_inputs(&cam(), [1280, 720]).players[0].axis,
        [1, -1]
    );

    // Lose focus again and move stick while unfocused, then refocus without moving it again.
    poller.poll_if_focused(false, &mut input);
    fake.push(GamepadEvent::LeftStick {
        id: 10,
        stick: [-0.9, 0.8],
    });
    poller.poll_if_focused(false, &mut input);
    assert_eq!(fake.queued_len(), 0);
    assert_eq!(
        input.take_tick_inputs(&cam(), [1280, 720]).players[0].axis,
        [0, 0]
    );

    poller.poll_if_focused(true, &mut input);
    assert_eq!(
        input.take_tick_inputs(&cam(), [1280, 720]).players[0].axis,
        [-1, 1]
    );
}

#[test]
fn unfocused_connect_and_disconnect_update_slots_for_refocus() {
    let fake = FakeSource::default();
    fake.connect_initial(10, [0.9, 0.0]);
    let mut poller = GamepadPoller::from_source(fake.clone());
    let mut input = InputState::new(ActionMap::default());

    poller.poll_if_focused(false, &mut input);
    fake.push(GamepadEvent::Disconnected(10));
    fake.set_stick_on_connect(20, [0.0, 0.9]);
    fake.push(GamepadEvent::Connected(20));
    poller.poll_if_focused(false, &mut input);

    assert_eq!(fake.queued_len(), 0);
    assert_eq!(
        input.take_tick_inputs(&cam(), [1280, 720]).players[0].axis,
        [0, 0]
    );

    // Pad 10 disconnected (freeing slot 0), pad 20 connected into slot 0 with stick [0.0, 0.9].
    poller.poll_if_focused(true, &mut input);
    let out = input.take_tick_inputs(&cam(), [1280, 720]);
    assert_eq!(out.players[0].axis, [0, 1]);
    assert_eq!(out.players[1].axis, [0, 0]);
}
