//! Deterministic 4-slot gamepad allocator and desktop `gilrs` event poller.

#[cfg(not(target_arch = "wasm32"))]
use crate::bindings::PadButton;
#[cfg(not(target_arch = "wasm32"))]
use crate::input_state::InputState;

/// Maps opaque hardware gamepad identifiers onto deterministic player slots `0..4`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GamepadSlots {
    slots: [Option<u64>; 4],
}

impl GamepadSlots {
    pub fn new() -> GamepadSlots {
        GamepadSlots::default()
    }

    /// Assigns `id` to the lowest free slot, or returns its existing slot if already connected.
    pub fn connect(&mut self, id: u64) -> Option<usize> {
        if let Some(existing) = self.slot_of(id) {
            return Some(existing);
        }
        let free = self.slots.iter().position(Option::is_none)?;
        self.slots[free] = Some(id);
        Some(free)
    }

    /// Removes `id` and returns the slot it freed, if it was connected.
    pub fn disconnect(&mut self, id: u64) -> Option<usize> {
        let slot = self.slot_of(id)?;
        self.slots[slot] = None;
        Some(slot)
    }

    pub fn slot_of(&self, id: u64) -> Option<usize> {
        self.slots.iter().position(|&entry| entry == Some(id))
    }

    pub fn connected_count(&self) -> usize {
        self.slots.iter().filter(|entry| entry.is_some()).count()
    }
}

/// Maps a `gilrs::Button` onto the platform-independent `PadButton`.
#[cfg(not(target_arch = "wasm32"))]
pub fn map_gilrs_button(button: gilrs::Button) -> Option<PadButton> {
    use gilrs::Button;
    match button {
        Button::South => Some(PadButton::South),
        Button::East => Some(PadButton::East),
        Button::West => Some(PadButton::West),
        Button::North => Some(PadButton::North),
        Button::DPadUp => Some(PadButton::DPadUp),
        Button::DPadDown => Some(PadButton::DPadDown),
        Button::DPadLeft => Some(PadButton::DPadLeft),
        Button::DPadRight => Some(PadButton::DPadRight),
        Button::LeftTrigger => Some(PadButton::LeftBumper),
        Button::RightTrigger => Some(PadButton::RightBumper),
        Button::LeftTrigger2 => Some(PadButton::LeftTrigger),
        Button::RightTrigger2 => Some(PadButton::RightTrigger),
        Button::Start => Some(PadButton::Start),
        Button::Select => Some(PadButton::Select),
        Button::LeftThumb => Some(PadButton::LeftThumb),
        Button::RightThumb => Some(PadButton::RightThumb),
        _ => None,
    }
}

/// Normalized gamepad event produced by a `GamepadSource`.
#[cfg(not(target_arch = "wasm32"))]
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum GamepadEvent {
    Connected(u64),
    Disconnected(u64),
    Button {
        id: u64,
        button: PadButton,
        down: bool,
    },
    LeftStick {
        id: u64,
        stick: [f32; 2],
    },
    Other,
}

/// Abstract event and stick-state source for `GamepadPoller`.
#[cfg(not(target_arch = "wasm32"))]
pub trait GamepadSource {
    fn next_event(&mut self) -> Option<GamepadEvent>;
    fn for_each_connected_stick(&self, visit: &mut dyn FnMut(u64, [f32; 2]));
}

#[cfg(not(target_arch = "wasm32"))]
impl GamepadSource for gilrs::Gilrs {
    fn next_event(&mut self) -> Option<GamepadEvent> {
        let ev = gilrs::Gilrs::next_event(self)?;
        let id = usize::from(ev.id) as u64;
        let mapped = match ev.event {
            gilrs::EventType::Connected => GamepadEvent::Connected(id),
            gilrs::EventType::Disconnected => GamepadEvent::Disconnected(id),
            gilrs::EventType::ButtonPressed(btn, _) => match map_gilrs_button(btn) {
                Some(button) => GamepadEvent::Button {
                    id,
                    button,
                    down: true,
                },
                None => GamepadEvent::Other,
            },
            gilrs::EventType::ButtonReleased(btn, _) => match map_gilrs_button(btn) {
                Some(button) => GamepadEvent::Button {
                    id,
                    button,
                    down: false,
                },
                None => GamepadEvent::Other,
            },
            gilrs::EventType::AxisChanged(
                gilrs::Axis::LeftStickX | gilrs::Axis::LeftStickY,
                _,
                _,
            ) => {
                let pad = self.gamepad(ev.id);
                GamepadEvent::LeftStick {
                    id,
                    stick: [
                        pad.value(gilrs::Axis::LeftStickX),
                        pad.value(gilrs::Axis::LeftStickY),
                    ],
                }
            }
            _ => GamepadEvent::Other,
        };
        Some(mapped)
    }

    fn for_each_connected_stick(&self, visit: &mut dyn FnMut(u64, [f32; 2])) {
        for (id, pad) in self.gamepads() {
            if pad.is_connected() {
                visit(
                    usize::from(id) as u64,
                    [
                        pad.value(gilrs::Axis::LeftStickX),
                        pad.value(gilrs::Axis::LeftStickY),
                    ],
                );
            }
        }
    }
}

/// Desktop gamepad poller backed by `gilrs`, degrading to a silent no-op if unavailable.
#[cfg(not(target_arch = "wasm32"))]
pub struct GamepadPoller {
    source: Option<Box<dyn GamepadSource>>,
    slots: GamepadSlots,
    was_focused: bool,
}

#[cfg(not(target_arch = "wasm32"))]
impl GamepadPoller {
    /// Builds a poller backed by a `GamepadSource`, assigning slots to initially connected pads.
    pub fn from_source<S: GamepadSource + 'static>(source: S) -> GamepadPoller {
        let mut slots = GamepadSlots::new();
        source.for_each_connected_stick(&mut |id, _| {
            slots.connect(id);
        });
        GamepadPoller {
            source: Some(Box::new(source)),
            slots,
            was_focused: true,
        }
    }

    /// Builds a poller from an attempted `gilrs` open result, degrading to a silent no-op on error.
    pub fn from_open_result<E: std::fmt::Display>(
        opened: Result<gilrs::Gilrs, E>,
    ) -> GamepadPoller {
        match opened {
            Ok(g) => Self::from_source(g),
            Err(err) => {
                eprintln!("gamepad support disabled: {err}");
                GamepadPoller {
                    source: None,
                    slots: GamepadSlots::new(),
                    was_focused: true,
                }
            }
        }
    }

    pub fn try_new() -> GamepadPoller {
        if crate::devices::disabled() {
            return GamepadPoller {
                source: None,
                slots: GamepadSlots::new(),
                was_focused: true,
            };
        }
        Self::from_open_result(gilrs::Gilrs::new())
    }

    pub fn is_available(&self) -> bool {
        self.source.is_some()
    }

    /// Polls gamepads when focused; drains and discards events and clears pads while unfocused.
    ///
    /// On refocus, reads live left-stick positions from connected gamepads so held sticks take
    /// effect immediately rather than reporting zero until they move.
    pub fn poll_if_focused(&mut self, focused: bool, input: &mut InputState) {
        if focused {
            let refocused = !self.was_focused;
            self.was_focused = true;
            self.poll(input);
            if refocused {
                self.sync_connected_sticks(input);
            }
        } else {
            self.was_focused = false;
            self.drain_unfocused();
            input.clear_all_pads();
        }
    }

    fn drain_unfocused(&mut self) {
        let Some(source) = self.source.as_mut() else {
            return;
        };
        while let Some(ev) = source.next_event() {
            match ev {
                GamepadEvent::Connected(id) => {
                    self.slots.connect(id);
                }
                GamepadEvent::Disconnected(id) => {
                    self.slots.disconnect(id);
                }
                GamepadEvent::Button { .. }
                | GamepadEvent::LeftStick { .. }
                | GamepadEvent::Other => {}
            }
        }
    }

    fn sync_connected_sticks(&mut self, input: &mut InputState) {
        let Some(source) = self.source.as_ref() else {
            return;
        };
        let slots = &mut self.slots;
        source.for_each_connected_stick(&mut |id, stick| {
            if let Some(slot) = slots.connect(id) {
                input.set_pad_stick(slot, stick);
            }
        });
    }

    /// Drains pending controller events into `input` and clears slots on disconnect.
    pub fn poll(&mut self, input: &mut InputState) {
        let Some(source) = self.source.as_mut() else {
            return;
        };
        while let Some(ev) = source.next_event() {
            match ev {
                GamepadEvent::Connected(id) => {
                    self.slots.connect(id);
                }
                GamepadEvent::Disconnected(id) => {
                    if let Some(slot) = self.slots.disconnect(id) {
                        input.clear_pad(slot);
                    }
                }
                GamepadEvent::Button {
                    id,
                    button,
                    down: true,
                } => {
                    if let Some(slot) = self.slots.connect(id) {
                        input.set_pad_button(slot, button, true);
                    }
                }
                GamepadEvent::Button {
                    id,
                    button,
                    down: false,
                } => {
                    if let Some(slot) = self.slots.slot_of(id) {
                        input.set_pad_button(slot, button, false);
                    }
                }
                GamepadEvent::LeftStick { id, stick } => {
                    if let Some(slot) = self.slots.connect(id) {
                        input.set_pad_stick(slot, stick);
                    }
                }
                GamepadEvent::Other => {}
            }
        }
    }
}
