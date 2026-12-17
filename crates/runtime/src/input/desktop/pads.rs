//! Native pad lifecycle, button and axis translation, and initial snapshot ordering.

use std::collections::HashSet;

use crate::input::{DeviceEvent, HostEvent, PadAxis, PadButton, PadId};

/// One recorded native pad report.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PadInput {
    Connected(PadId),
    Disconnected(PadId),
    Button(PadId, PadButton, bool),
    Axis(PadId, PadAxis, f32),
}

/// Quantize one native axis report: finite samples clamp to `[-1, 1]`, non-finite become zero.
pub fn axis_value(value: f32) -> f32 {
    if value.is_finite() {
        value.clamp(-1.0, 1.0)
    } else {
        0.0
    }
}

/// Translate one recorded pad report into the ordered host stream.
pub fn translate_pad(input: PadInput) -> Option<DeviceEvent> {
    Some(match input {
        PadInput::Connected(id) => DeviceEvent::PadConnected(id),
        PadInput::Disconnected(id) => DeviceEvent::PadDisconnected(id),
        PadInput::Button(id, button, down) => DeviceEvent::PadButton(id, button, down),
        PadInput::Axis(id, axis, value) => DeviceEvent::PadAxis(id, axis, axis_value(value)),
    })
}

/// Initial or simultaneous snapshot discoveries, sorted by backend ID before emitting connects.
pub fn initial_connects(ids: impl IntoIterator<Item = PadId>) -> Vec<DeviceEvent> {
    let mut ids: Vec<PadId> = ids.into_iter().collect();
    ids.sort_unstable();
    ids.dedup();
    ids.into_iter().map(DeviceEvent::PadConnected).collect()
}

/// A pollable native pad report source.
pub trait PadReports {
    /// The next pending report, including hotplug changes found by polling.
    fn next_report(&mut self) -> Option<PadInput>;

    /// Pads connected right now, in any order.
    fn connected(&self) -> Vec<PadId>;

    /// Whether the pad advertises force feedback. Unknown pads report false.
    fn supports_force_feedback(&self, _pad: PadId) -> bool {
        false
    }

    /// Every connected pad's current axis positions, in any order. Sources that cannot read them report none.
    fn axes(&self) -> Vec<(PadId, PadAxis, f32)> {
        Vec::new()
    }
}

impl<T: PadReports + ?Sized> PadReports for Box<T> {
    fn next_report(&mut self) -> Option<PadInput> {
        (**self).next_report()
    }

    fn connected(&self) -> Vec<PadId> {
        (**self).connected()
    }

    fn supports_force_feedback(&self, pad: PadId) -> bool {
        (**self).supports_force_feedback(pad)
    }

    fn axes(&self) -> Vec<(PadId, PadAxis, f32)> {
        (**self).axes()
    }
}

/// Wraps a native report source: emits the sorted initial snapshot first, then each report.
pub struct DesktopPads<S> {
    source: S,
    connected: HashSet<PadId>,
    pending: Vec<HostEvent>,
}

impl<S: PadReports> DesktopPads<S> {
    pub fn new(source: S) -> Self {
        let snapshot = source.connected();
        Self {
            connected: snapshot.iter().copied().collect(),
            pending: initial_connects(snapshot)
                .into_iter()
                .map(HostEvent::Device)
                .collect(),
            source,
        }
    }

    /// Append the pending initial connects and every queued report to `out`.
    pub fn drain(&mut self, out: &mut Vec<HostEvent>) {
        out.append(&mut self.pending);
        while let Some(report) = self.source.next_report() {
            match report {
                PadInput::Connected(id) => {
                    if !self.connected.insert(id) {
                        continue;
                    }
                }
                PadInput::Disconnected(id) => {
                    self.connected.remove(&id);
                }
                PadInput::Button(..) | PadInput::Axis(..) => {}
            }
            if let Some(event) = translate_pad(report) {
                out.push(HostEvent::Device(event));
            }
        }
    }

    /// Queues each connected pad's current axis positions, ordered by pad (each pad's in the source's order), ahead of the next drain's
    /// reports, so a report that arrives later still wins.
    pub fn resync(&mut self) {
        let mut axes = self.source.axes();
        axes.retain(|(id, ..)| self.connected.contains(id));
        axes.sort_by_key(|&(id, ..)| id);
        for (id, axis, value) in axes {
            if let Some(event) = translate_pad(PadInput::Axis(id, axis, value)) {
                self.pending.push(HostEvent::Device(event));
            }
        }
    }

    /// Whether the pad is connected and advertises force feedback.
    pub fn supports_force_feedback(&self, pad: PadId) -> bool {
        self.connected.contains(&pad) && self.source.supports_force_feedback(pad)
    }
}

/// The gilrs axes the contract carries, read back by `GilrsPads::axes`.
#[cfg(feature = "gamepad")]
const GILRS_AXES: [gilrs::Axis; 6] = [
    gilrs::Axis::LeftStickX,
    gilrs::Axis::LeftStickY,
    gilrs::Axis::RightStickX,
    gilrs::Axis::RightStickY,
    gilrs::Axis::LeftZ,
    gilrs::Axis::RightZ,
];

/// The contract pad axis for a gilrs axis, or `None` for axes the contract does not carry.
#[cfg(feature = "gamepad")]
pub fn gilrs_axis(axis: gilrs::Axis) -> Option<PadAxis> {
    match axis {
        gilrs::Axis::LeftStickX => Some(PadAxis::LeftX),
        gilrs::Axis::LeftStickY => Some(PadAxis::LeftY),
        gilrs::Axis::RightStickX => Some(PadAxis::RightX),
        gilrs::Axis::RightStickY => Some(PadAxis::RightY),
        gilrs::Axis::LeftZ => Some(PadAxis::LeftTrigger),
        gilrs::Axis::RightZ => Some(PadAxis::RightTrigger),
        gilrs::Axis::DPadX | gilrs::Axis::DPadY | gilrs::Axis::Unknown => None,
    }
}

/// Translate one gilrs event, dropping buttons and axes the contract does not carry.
#[cfg(feature = "gamepad")]
pub fn gilrs_report(event: &gilrs::Event) -> Option<PadInput> {
    let id = usize::from(event.id) as u64;
    Some(match event.event {
        gilrs::EventType::Connected => PadInput::Connected(id),
        gilrs::EventType::Disconnected => PadInput::Disconnected(id),
        gilrs::EventType::ButtonPressed(button, _) => {
            PadInput::Button(id, crate::gamepad::map_gilrs_button(button)?, true)
        }
        gilrs::EventType::ButtonReleased(button, _) => {
            PadInput::Button(id, crate::gamepad::map_gilrs_button(button)?, false)
        }
        gilrs::EventType::AxisChanged(axis, value, _) => {
            PadInput::Axis(id, gilrs_axis(axis)?, value)
        }
        _ => return None,
    })
}

/// The gilrs-backed desktop pad source, inert when devices are disabled or gilrs cannot open.
/// It also owns the live effects, so pads and force feedback share one gilrs instance.
#[cfg(feature = "gamepad")]
pub struct GilrsPads {
    gilrs: Option<gilrs::Gilrs>,
    effects: std::collections::HashMap<PadId, gilrs::ff::Effect>,
}

#[cfg(feature = "gamepad")]
impl GilrsPads {
    pub fn try_new() -> Self {
        let gilrs = if crate::devices::disabled() {
            None
        } else {
            gilrs::Gilrs::new().ok()
        };
        Self {
            gilrs,
            effects: std::collections::HashMap::new(),
        }
    }

    pub fn is_available(&self) -> bool {
        self.gilrs.is_some()
    }

    /// Play a best-effort effect on the pad, or stop it when the duration is zero.
    pub fn play(
        &mut self,
        pad: PadId,
        effect: crate::input::Rumble,
    ) -> Result<(), crate::input::RumbleError> {
        use crate::input::RumbleError;
        let Some(gilrs) = self.gilrs.as_mut() else {
            return Err(RumbleError::Unavailable);
        };
        let id = gilrs
            .gamepads()
            .find(|(id, _)| usize::from(*id) as u64 == pad)
            .map(|(id, _)| id)
            .ok_or(RumbleError::Disconnected)?;
        let supported = gilrs
            .connected_gamepad(id)
            .is_some_and(|gamepad| gamepad.is_ff_supported());
        if !supported {
            return Err(RumbleError::Unsupported);
        }
        if effect.duration_ms == 0 {
            self.effects.remove(&pad);
            return Ok(());
        }
        let scheduling = gilrs::ff::Replay {
            after: gilrs::ff::Ticks::from_ms(0),
            play_for: gilrs::ff::Ticks::from_ms(u32::from(effect.duration_ms)),
            with_delay: gilrs::ff::Ticks::from_ms(0),
        };
        let mut builder = gilrs::ff::EffectBuilder::new();
        builder
            .add_effect(gilrs::ff::BaseEffect {
                kind: gilrs::ff::BaseEffectType::Strong {
                    magnitude: effect.high,
                },
                scheduling,
                envelope: gilrs::ff::Envelope::default(),
            })
            .add_effect(gilrs::ff::BaseEffect {
                kind: gilrs::ff::BaseEffectType::Weak {
                    magnitude: effect.low,
                },
                scheduling,
                envelope: gilrs::ff::Envelope::default(),
            })
            .gamepads(&[id])
            .repeat(gilrs::ff::Repeat::For(scheduling.play_for));
        let effect = builder
            .finish(gilrs)
            .map_err(|_| RumbleError::Unavailable)?;
        effect.play().map_err(|_| RumbleError::Unavailable)?;
        self.effects.insert(pad, effect);
        Ok(())
    }
}

#[cfg(feature = "gamepad")]
impl PadReports for GilrsPads {
    fn next_report(&mut self) -> Option<PadInput> {
        let gilrs = self.gilrs.as_mut()?;
        loop {
            let event = gilrs.next_event()?;
            if let Some(report) = gilrs_report(&event) {
                return Some(report);
            }
        }
    }

    fn connected(&self) -> Vec<PadId> {
        let Some(gilrs) = &self.gilrs else {
            return Vec::new();
        };
        gilrs
            .gamepads()
            .filter(|(_, pad)| pad.is_connected())
            .map(|(id, _)| usize::from(id) as u64)
            .collect()
    }

    fn supports_force_feedback(&self, pad: PadId) -> bool {
        let Some(gilrs) = &self.gilrs else {
            return false;
        };
        gilrs
            .gamepads()
            .any(|(id, gamepad)| usize::from(id) as u64 == pad && gamepad.is_ff_supported())
    }

    fn axes(&self) -> Vec<(PadId, PadAxis, f32)> {
        let Some(gilrs) = &self.gilrs else {
            return Vec::new();
        };
        let mut axes = Vec::new();
        for (id, gamepad) in gilrs.gamepads().filter(|(_, pad)| pad.is_connected()) {
            for axis in GILRS_AXES {
                if let Some(ours) = gilrs_axis(axis) {
                    axes.push((usize::from(id) as u64, ours, gamepad.value(axis)));
                }
            }
        }
        axes
    }
}

/// One gilrs instance shared by the polled pad source and the effect sink.
#[cfg(feature = "gamepad")]
#[derive(Clone)]
pub struct SharedGilrs(std::rc::Rc<std::cell::RefCell<GilrsPads>>);

#[cfg(feature = "gamepad")]
impl SharedGilrs {
    pub fn new(pads: GilrsPads) -> Self {
        Self(std::rc::Rc::new(std::cell::RefCell::new(pads)))
    }

    pub fn is_available(&self) -> bool {
        self.0.borrow().is_available()
    }
}

#[cfg(feature = "gamepad")]
impl PadReports for SharedGilrs {
    fn next_report(&mut self) -> Option<PadInput> {
        self.0.borrow_mut().next_report()
    }

    fn connected(&self) -> Vec<PadId> {
        self.0.borrow().connected()
    }

    fn supports_force_feedback(&self, pad: PadId) -> bool {
        self.0.borrow().supports_force_feedback(pad)
    }

    fn axes(&self) -> Vec<(PadId, PadAxis, f32)> {
        self.0.borrow().axes()
    }
}

#[cfg(feature = "gamepad")]
impl crate::input::desktop::RumbleSink for SharedGilrs {
    fn play(
        &mut self,
        pad: PadId,
        effect: crate::input::Rumble,
    ) -> Result<(), crate::input::RumbleError> {
        self.0.borrow_mut().play(pad, effect)
    }
}
