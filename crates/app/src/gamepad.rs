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

/// Desktop gamepad poller backed by `gilrs`, degrading to a silent no-op if unavailable.
#[cfg(not(target_arch = "wasm32"))]
pub struct GamepadPoller {
    gilrs: Option<gilrs::Gilrs>,
    slots: GamepadSlots,
}

#[cfg(not(target_arch = "wasm32"))]
impl GamepadPoller {
    /// Builds a poller from an attempted `gilrs` open result, degrading to a silent no-op on error.
    pub fn from_open_result<E: std::fmt::Display>(
        opened: Result<gilrs::Gilrs, E>,
    ) -> GamepadPoller {
        let mut slots = GamepadSlots::new();
        let gilrs = match opened {
            Ok(g) => {
                for (id, pad) in g.gamepads() {
                    if pad.is_connected() {
                        slots.connect(usize::from(id) as u64);
                    }
                }
                Some(g)
            }
            Err(err) => {
                eprintln!("gamepad support disabled: {err}");
                None
            }
        };
        GamepadPoller { gilrs, slots }
    }

    pub fn try_new() -> GamepadPoller {
        if audio::devices_disabled() {
            return GamepadPoller {
                gilrs: None,
                slots: GamepadSlots::new(),
            };
        }
        Self::from_open_result(gilrs::Gilrs::new())
    }

    pub fn is_available(&self) -> bool {
        self.gilrs.is_some()
    }

    /// Polls gamepads when the window is focused; clears all pad slots and skips polling otherwise.
    pub fn poll_if_focused(&mut self, focused: bool, input: &mut InputState) {
        if focused {
            self.poll(input);
        } else {
            input.clear_all_pads();
        }
    }

    /// Drains pending controller events into `input` and clears slots on disconnect.
    pub fn poll(&mut self, input: &mut InputState) {
        let Some(gilrs) = self.gilrs.as_mut() else {
            return;
        };
        while let Some(ev) = gilrs.next_event() {
            let id = usize::from(ev.id) as u64;
            match ev.event {
                gilrs::EventType::Connected => {
                    self.slots.connect(id);
                }
                gilrs::EventType::Disconnected => {
                    if let Some(slot) = self.slots.disconnect(id) {
                        input.clear_pad(slot);
                    }
                }
                gilrs::EventType::ButtonPressed(btn, _) => {
                    if let (Some(slot), Some(pb)) = (self.slots.connect(id), map_gilrs_button(btn))
                    {
                        input.set_pad_button(slot, pb, true);
                    }
                }
                gilrs::EventType::ButtonReleased(btn, _) => {
                    if let (Some(slot), Some(pb)) = (self.slots.slot_of(id), map_gilrs_button(btn))
                    {
                        input.set_pad_button(slot, pb, false);
                    }
                }
                gilrs::EventType::AxisChanged(
                    gilrs::Axis::LeftStickX | gilrs::Axis::LeftStickY,
                    _,
                    _,
                ) => {
                    if let Some(slot) = self.slots.connect(id) {
                        let pad = gilrs.gamepad(ev.id);
                        input.set_pad_stick(
                            slot,
                            [
                                pad.value(gilrs::Axis::LeftStickX),
                                pad.value(gilrs::Axis::LeftStickY),
                            ],
                        );
                    }
                }
                _ => {}
            }
        }
    }
}
