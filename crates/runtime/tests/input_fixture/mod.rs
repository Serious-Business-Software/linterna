//! Common tick driver and reference held state for the input contract cases.

use std::collections::{HashMap, HashSet, VecDeque};

use game::{Inputs, MouseInput, Space, WorldPos};
use render::present::Camera;
use runtime::input::{
    ActionManifest, ActionMap, AimSource, AxisSource, BindingResolver, Capture, ControlSnapshot,
    Controls, DeviceEvent, DigitalSource, Gestures, HostEvent, InputBackend, LiveInput,
    LiveInputState, PadAxis, PadId, TextEvent,
};
use runtime::input_state::InputState;

use crate::input_resolver::{TestResolver, manifest};

pub const VIEWPORT: [u32; 2] = [1280, 720];

pub struct Fixture {
    pub live: LiveInput,
    pub camera: Camera,
    pub space: Space,
    resolver: Box<dyn BindingResolver>,
    pending: Vec<HostEvent>,
}

impl Fixture {
    pub fn new(manifest: ActionManifest, resolver: impl BindingResolver + 'static) -> Self {
        Self::with_gestures(manifest, resolver, Gestures::new(VIEWPORT))
    }

    pub fn with_gestures(
        manifest: ActionManifest,
        resolver: impl BindingResolver + 'static,
        gestures: Gestures,
    ) -> Self {
        let map = ActionMap::from_profile(&manifest, &Default::default()).unwrap();
        Self::with_live(
            LiveInput::with_state(map, VIEWPORT, State::new(gestures)),
            resolver,
        )
    }

    /// Inject a coordinator and resolver under test. Use `LiveInput::new` once shared state lands.
    pub fn with_live(live: LiveInput, resolver: impl BindingResolver + 'static) -> Self {
        Self {
            live,
            camera: Camera::follow(WorldPos::default(), 10., 16. / 9.),
            space: Space::Screen,
            resolver: Box::new(resolver),
            pending: Vec::new(),
        }
    }

    pub fn tick(&mut self, events: &[HostEvent]) -> Inputs {
        self.pending.extend_from_slice(events);
        self.live.ingest(&self.pending);
        self.pending.clear();
        self.live
            .sample(self.resolver.as_ref(), &self.camera, self.space)
    }

    pub fn frame(&mut self, source: &mut dyn InputBackend, ticks: usize) -> Vec<Inputs> {
        source.drain(&mut self.pending);
        (0..ticks).map(|_| self.tick(&[])).collect()
    }
}

pub fn fixture() -> Fixture {
    Fixture::new(manifest(), TestResolver)
}

struct State {
    pads: [Option<PadId>; 4],
    waiting: VecDeque<PadId>,
    pad_buttons: [HashSet<DigitalSource>; 4],
    pad_axes: [HashMap<PadAxis, f32>; 4],
    keys: HashSet<DigitalSource>,
    mouse_buttons: HashSet<DigitalSource>,
    mouse: InputState,
    gestures: Gestures,
    capture: Capture,
    focused: bool,
    text: Vec<TextEvent>,
}

impl State {
    fn new(gestures: Gestures) -> Self {
        Self {
            pads: [None; 4],
            waiting: VecDeque::new(),
            pad_buttons: Default::default(),
            pad_axes: Default::default(),
            keys: HashSet::new(),
            mouse_buttons: HashSet::new(),
            mouse: InputState::new(Default::default()),
            gestures,
            capture: Capture::Play,
            focused: true,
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
            self.pad_axes[slot].clear();
            self.pads[slot] = self.waiting.pop_front();
        } else {
            self.waiting.retain(|&pad| pad != id);
        }
    }

    fn clear(&mut self, viewport: [u32; 2]) {
        self.keys.clear();
        self.mouse_buttons.clear();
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
                level(&mut self.keys, DigitalSource::Key(key), down);
            }
            D::Pointer(px) => self.mouse.set_cursor_px(px),
            D::PointerLeft => {
                self.mouse.cursor_left();
                self.mouse_buttons.clear();
            }
            D::MouseButton(button, down) => {
                self.mouse.set_mouse_button(button, down);
                level(&mut self.mouse_buttons, DigitalSource::Mouse(button), down);
            }
            D::WheelLines(lines) => self.mouse.add_wheel_lines(lines),
            D::WheelPixels(pixels) => self.mouse.add_wheel_pixels(pixels),
            D::PadButton(id, button, down) => {
                if let Some(slot) = self.slot(id) {
                    level(
                        &mut self.pad_buttons[slot],
                        DigitalSource::Pad(button),
                        down,
                    );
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

fn level(held: &mut HashSet<DigitalSource>, source: DigitalSource, down: bool) {
    if down {
        held.insert(source);
    } else {
        held.remove(&source);
    }
}

fn direction(value: f32, deadzone: f32) -> i8 {
    i8::from(value > deadzone) - i8::from(value < -deadzone)
}

impl LiveInputState for State {
    fn ingest(&mut self, event: &HostEvent, viewport: [u32; 2]) {
        use DeviceEvent as D;
        match event {
            HostEvent::Viewport(_) => self.gestures.reset(viewport),
            HostEvent::Capture(capture) if *capture != self.capture => {
                self.keys.clear();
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
        let mouse = self
            .mouse
            .take_tick_inputs_in(camera, viewport, space)
            .mouse;
        (Controls::from_players(players), mouse)
    }
}
