//! Gamepad API snapshots to the shared device stream.

use std::collections::BTreeMap;

use runtime::input::{DeviceEvent, HostEvent, PadAxis, PadButton, PadId};

/// Button slots in the browser's standard mapping, including the guide button.
pub const WEB_PAD_BUTTONS: usize = 17;
/// Stick axes in the browser's standard mapping.
pub const WEB_PAD_AXES: usize = 4;

/// One browser pad reading after the standard mapping has been applied. Stick axes are reported
/// positive down, as the browser does; trigger travel lives in `values` for their button slots.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PadSnapshot {
    pub id: PadId,
    pub buttons: [bool; WEB_PAD_BUTTONS],
    pub values: [f32; WEB_PAD_BUTTONS],
    pub axes: [f32; WEB_PAD_AXES],
}

impl PadSnapshot {
    /// A neutral reading for one pad: nothing held, sticks centred.
    pub fn new(id: PadId) -> Self {
        Self {
            id,
            buttons: [false; WEB_PAD_BUTTONS],
            values: [0.0; WEB_PAD_BUTTONS],
            axes: [0.0; WEB_PAD_AXES],
        }
    }

    /// The engine button for a standard mapping slot, or `None` for the guide button.
    pub fn button(index: usize) -> Option<PadButton> {
        Some(match index {
            0 => PadButton::South,
            1 => PadButton::East,
            2 => PadButton::West,
            3 => PadButton::North,
            4 => PadButton::LeftBumper,
            5 => PadButton::RightBumper,
            6 => PadButton::LeftTrigger,
            7 => PadButton::RightTrigger,
            8 => PadButton::Select,
            9 => PadButton::Start,
            10 => PadButton::LeftThumb,
            11 => PadButton::RightThumb,
            12 => PadButton::DPadUp,
            13 => PadButton::DPadDown,
            14 => PadButton::DPadLeft,
            15 => PadButton::DPadRight,
            _ => return None,
        })
    }

    /// Every quantized axis in engine order: sticks positive right and up, triggers 0..1.
    pub fn axes(&self) -> [(PadAxis, f32); 6] {
        [
            (PadAxis::LeftX, signed(self.axes[0])),
            (PadAxis::LeftY, -signed(self.axes[1])),
            (PadAxis::RightX, signed(self.axes[2])),
            (PadAxis::RightY, -signed(self.axes[3])),
            (PadAxis::LeftTrigger, trigger(self.values[6])),
            (PadAxis::RightTrigger, trigger(self.values[7])),
        ]
    }

    /// Reports what changed since `previous`, and every axis when `all_axes` is set.
    fn report(&self, previous: &PadSnapshot, all_axes: bool, out: &mut Vec<HostEvent>) {
        for (index, &down) in self.buttons.iter().enumerate() {
            if down != previous.buttons[index]
                && let Some(button) = PadSnapshot::button(index)
            {
                out.push(device(DeviceEvent::PadButton(self.id, button, down)));
            }
        }
        for (axis, value) in self.axes() {
            let was = previous
                .axes()
                .into_iter()
                .find(|(candidate, _)| *candidate == axis)
                .map_or(0.0, |(_, value)| value);
            if all_axes || value != was {
                out.push(device(DeviceEvent::PadAxis(self.id, axis, value)));
            }
        }
    }
}

fn signed(value: f32) -> f32 {
    if value.is_finite() {
        value.clamp(-1.0, 1.0)
    } else {
        0.0
    }
}

fn trigger(value: f32) -> f32 {
    if value.is_finite() {
        value.clamp(0.0, 1.0)
    } else {
        0.0
    }
}

fn device(event: DeviceEvent) -> HostEvent {
    HostEvent::Device(event)
}

/// The pads seen by the last poll, in backend ID order.
#[derive(Clone, Debug, Default)]
pub struct PadSnapshots {
    pads: BTreeMap<PadId, PadSnapshot>,
    /// Set by `resync`: the next update reports every axis of the pads that stay connected.
    resync: bool,
}

impl PadSnapshots {
    pub fn new() -> Self {
        Self::default()
    }

    /// Records a fresh snapshot list and returns the ordered changes: disconnects first, then
    /// connects in backend ID order, then button and axis changes for pads that stay connected.
    /// A duplicate ID keeps its last report.
    pub fn update(&mut self, snapshots: &[PadSnapshot]) -> Vec<HostEvent> {
        let current: BTreeMap<PadId, PadSnapshot> = snapshots
            .iter()
            .map(|snapshot| (snapshot.id, *snapshot))
            .collect();
        let resync = std::mem::take(&mut self.resync);
        let mut out = Vec::new();
        for id in self.pads.keys().filter(|id| !current.contains_key(id)) {
            out.push(device(DeviceEvent::PadDisconnected(*id)));
        }
        for (id, snapshot) in &current {
            match self.pads.get(id) {
                Some(previous) => snapshot.report(previous, resync, &mut out),
                None => {
                    out.push(device(DeviceEvent::PadConnected(*id)));
                    snapshot.report(&PadSnapshot::new(*id), false, &mut out);
                }
            }
        }
        self.pads = current;
        out
    }

    /// Makes the next update report every axis of each pad that stays connected, whether it changed or not, so a
    /// stick held while the runner's controls were cleared (the console was open) reads its real position again.
    pub fn resync(&mut self) {
        self.resync = true;
    }

    /// Whether the last poll still reported `id`.
    pub fn is_connected(&self, id: PadId) -> bool {
        self.pads.contains_key(&id)
    }
}
