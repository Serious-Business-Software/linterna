use std::collections::{HashMap, HashSet, VecDeque};

use game::{MouseInput, Space};
use render::present::Camera;

use crate::input_state::InputState;

use super::{
    AimSource, AxisSource, Capture, ControlSnapshot, Controls, DeviceEvent, DigitalSource,
    Gestures, HostEvent, LiveInputState, PadAxis, PadId, TextEvent,
};

/// The production shared state. It owns assignment, held controls, capture, text, gestures,
/// and the canonical mouse projection sampled once per due tick.
///
/// A key, mouse or pad button that goes down is latched until the next sample, so a tap whose press and release
/// both arrive between two ticks still reads as down for one tick. The sample is what the session records, so
/// replays see the tap exactly as the live run did.
pub struct LiveState {
    pads: [Option<PadId>; 4],
    waiting: VecDeque<PadId>,
    pad_buttons: [HashSet<DigitalSource>; 4],
    pad_axes: [HashMap<PadAxis, f32>; 4],
    keys: HashSet<DigitalSource>,
    mouse_buttons: HashSet<DigitalSource>,
    /// Keys and mouse buttons pressed since the last sample, and pad buttons per slot.
    tapped: HashSet<DigitalSource>,
    pad_tapped: [HashSet<DigitalSource>; 4],
    mouse: InputState,
    gestures: Gestures,
    viewport: [u32; 2],
    capture: Capture,
    focused: bool,
    pointer_3d: Option<game::d3::PointerMode3d>,
    raw_look_active: bool,
    text: Vec<TextEvent>,
}

impl LiveState {
    pub fn new(viewport: [u32; 2]) -> Self {
        Self::with_gestures(viewport, Gestures::new(viewport))
    }

    pub fn with_gestures(viewport: [u32; 2], gestures: Gestures) -> Self {
        let mut gestures = gestures;
        gestures.reset(viewport);
        Self {
            pads: [None; 4],
            waiting: VecDeque::new(),
            pad_buttons: Default::default(),
            pad_axes: Default::default(),
            keys: HashSet::new(),
            mouse_buttons: HashSet::new(),
            tapped: HashSet::new(),
            pad_tapped: Default::default(),
            mouse: InputState::new(Default::default()),
            gestures,
            viewport,
            capture: Capture::Play,
            focused: true,
            pointer_3d: None,
            raw_look_active: false,
            text: Vec::new(),
        }
    }

    fn slot(&self, id: PadId) -> Option<usize> {
        self.pads.iter().position(|&pad| pad == Some(id))
    }

    fn connect(&mut self, id: PadId) {
        if self.slot(id).is_some() || self.waiting.contains(&id) {
            return;
        }
        if let Some(slot) = self.pads.iter_mut().find(|slot| slot.is_none()) {
            *slot = Some(id);
        } else {
            self.waiting.push_back(id);
        }
    }

    fn disconnect(&mut self, id: PadId) {
        if let Some(slot) = self.slot(id) {
            self.pad_buttons[slot].clear();
            self.pad_tapped[slot].clear();
            self.pad_axes[slot].clear();
            self.pads[slot] = self.waiting.pop_front();
        } else {
            self.waiting.retain(|&pad| pad != id);
        }
    }

    fn clear(&mut self, viewport: [u32; 2]) {
        self.keys.clear();
        self.mouse_buttons.clear();
        self.tapped.clear();
        for tapped in &mut self.pad_tapped {
            tapped.clear();
        }
        self.mouse.clear_focus();
        self.gestures.reset(viewport);
        self.text.clear();
        for (buttons, axes) in self.pad_buttons.iter_mut().zip(&mut self.pad_axes) {
            buttons.clear();
            axes.clear();
        }
    }

    fn device(&mut self, event: &DeviceEvent) {
        use DeviceEvent as D;
        match *event {
            D::Key(key, down) if self.capture == Capture::Play => {
                let key = DigitalSource::Key(key);
                level(&mut self.keys, &mut self.tapped, key, down);
            }
            D::Pointer(px) => self.mouse.set_cursor_px(px),
            D::PointerLeft => {
                self.mouse.cursor_left();
                self.mouse_buttons.clear();
                self.tapped
                    .retain(|s| !matches!(s, DigitalSource::Mouse(_)));
            }
            D::RawMouseDelta(delta) if self.raw_look_active && self.capture == Capture::Play => {
                self.mouse.add_raw_mouse_delta(delta);
            }
            D::MouseButton(button, down) => {
                self.mouse.set_mouse_button(button, down);
                let source = DigitalSource::Mouse(button);
                level(&mut self.mouse_buttons, &mut self.tapped, source, down);
            }
            D::WheelLines(lines) => self.mouse.add_wheel_lines(lines),
            D::WheelPixels(pixels) => self.mouse.add_wheel_pixels(pixels),
            D::PadButton(id, button, down) => {
                if let Some(slot) = self.slot(id) {
                    let (held, tapped) = (&mut self.pad_buttons[slot], &mut self.pad_tapped[slot]);
                    level(held, tapped, DigitalSource::Pad(button), down);
                }
            }
            D::PadAxis(id, axis, value) => {
                if let Some(slot) = self.slot(id) {
                    let value = if value.is_finite() {
                        value.clamp(-1., 1.)
                    } else {
                        0.
                    };
                    self.pad_axes[slot].insert(axis, value);
                }
            }
            D::Touch { id, phase, px } => self.gestures.contact(id, phase, px),
            _ => {}
        }
    }
}

/// Holds or releases `source`; a press is also latched in `tapped` until the next sample.
fn level(
    held: &mut HashSet<DigitalSource>,
    tapped: &mut HashSet<DigitalSource>,
    source: DigitalSource,
    down: bool,
) {
    if down {
        held.insert(source);
        tapped.insert(source);
    } else {
        held.remove(&source);
    }
}

fn direction(value: f32, deadzone: f32) -> i8 {
    i8::from(value > deadzone) - i8::from(value < -deadzone)
}

impl LiveInputState for LiveState {
    fn set_screen(&mut self, setup: game::ScreenSetup) {
        self.mouse.set_screen(setup);
        self.gestures.set_screen(setup);
    }

    fn clear_keys(&mut self) {
        self.keys.clear();
        self.tapped.retain(|s| !matches!(s, DigitalSource::Key(_)));
    }

    fn clear_controls(&mut self) {
        self.keys.clear();
        self.mouse_buttons.clear();
        self.tapped.clear();
        self.mouse.clear_mouse_buttons();
        self.mouse.clear_wheel();
        for buttons in &mut self.pad_buttons {
            buttons.clear();
        }
        for tapped in &mut self.pad_tapped {
            tapped.clear();
        }
        for axes in &mut self.pad_axes {
            axes.clear();
        }
        self.gestures.reset(self.viewport);
    }

    fn ingest(&mut self, event: &HostEvent, viewport: [u32; 2]) {
        use DeviceEvent as D;
        match event {
            HostEvent::Viewport(_) => {
                self.viewport = viewport;
                self.gestures.reset(viewport);
            }
            HostEvent::Capture(capture) if *capture != self.capture => {
                self.keys.clear();
                self.tapped.retain(|s| !matches!(s, DigitalSource::Key(_)));
                if *capture == Capture::Rebind {
                    self.clear(viewport);
                }
                self.capture = *capture;
            }
            HostEvent::Text(text) if self.focused && self.capture == Capture::TextField => {
                self.text.push(text.clone());
            }
            HostEvent::Device(D::Focus(focused)) => {
                self.focused = *focused;
                if !focused {
                    self.clear(viewport);
                }
            }
            HostEvent::Device(D::PadConnected(id)) => self.connect(*id),
            HostEvent::Device(D::PadDisconnected(id)) => self.disconnect(*id),
            HostEvent::Device(device) if self.focused && self.capture != Capture::Rebind => {
                self.device(device)
            }
            _ => {}
        }
    }

    fn take_text(&mut self, out: &mut Vec<TextEvent>) {
        out.append(&mut self.text);
    }

    fn set_pointer_mode(&mut self, mode: Option<game::d3::PointerMode3d>, locked: bool) {
        self.pointer_3d = mode;
        self.raw_look_active = locked;
    }

    fn pad_for_player(&self, player: usize) -> Option<PadId> {
        self.pads.get(player).copied().flatten()
    }

    fn sample(
        &mut self,
        viewport: [u32; 2],
        camera: &Camera,
        space: Space,
        deadzone: f32,
    ) -> (Controls, Option<MouseInput>) {
        let touch = self.gestures.sample();
        let players = std::array::from_fn(|slot| {
            let mut sources = ControlSnapshot::default();
            sources.down.extend(
                self.keys
                    .iter()
                    .chain(&self.mouse_buttons)
                    .chain(&self.pad_buttons[slot])
                    .chain(&self.tapped)
                    .chain(&self.pad_tapped[slot])
                    .copied(),
            );
            if touch.tap {
                sources.down.insert(DigitalSource::Tap);
            }
            for (&axis, &raw) in &self.pad_axes[slot] {
                sources
                    .directions
                    .insert(AxisSource::Pad(axis), direction(raw, deadzone));
            }
            sources.directions.extend([
                (AxisSource::DragX, touch.drag[0]),
                (AxisSource::DragY, touch.drag[1]),
                (AxisSource::Pinch, touch.pinch),
            ]);
            for axes in [
                [PadAxis::LeftX, PadAxis::LeftY],
                [PadAxis::RightX, PadAxis::RightY],
            ] {
                let [x, y] = axes.map(|axis| self.pad_axes[slot].get(&axis).copied().unwrap_or(0.));
                if x.hypot(y) > deadzone {
                    sources.aim.insert(
                        AimSource::Pad(axes),
                        [x, y].map(|value| (value * f32::from(i16::MAX)).round() as i16),
                    );
                }
            }
            sources
        });
        self.tapped.clear();
        for tapped in &mut self.pad_tapped {
            tapped.clear();
        }
        let mouse = self
            .mouse
            .take_tick_inputs_3d(
                camera,
                viewport,
                space,
                self.pointer_3d,
                self.raw_look_active,
            )
            .mouse;
        (Controls::from_players(players), mouse)
    }
}

/// A descriptive alias for [`LiveState`].
pub type SharedState = LiveState;
