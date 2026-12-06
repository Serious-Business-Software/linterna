//! Browser test source and reference gesture state.

use crate::input_fixture::{Fixture, VIEWPORT};
use crate::input_resolver::{TestResolver, manifest};
use crate::input_script::Script;
use game::SCREEN_SIZE;
use render::frame::letterbox;
use runtime::input::{
    ContactId, DeviceEvent as D, GestureRecognizer, GestureSample, Gestures, HostEvent as H,
    InputBackend, MouseButton, PadId, Rumble, RumbleError, TouchPhase,
};

pub trait TouchDriver: InputBackend {
    fn contact(&mut self, id: ContactId, phase: TouchPhase, css: [f32; 2]);
    fn pointer(&mut self, css: [f32; 2], compatibility: bool);
    fn enqueue(&mut self, events: Vec<H>);
}

pub struct TouchSource {
    script: Script,
    css: [u32; 2],
    drawable: [u32; 2],
}

impl TouchSource {
    pub fn new(css: [u32; 2], drawable: [u32; 2]) -> Self {
        Self {
            script: Script::new(),
            css,
            drawable,
        }
    }

    fn pixels(&self, css: [f32; 2]) -> [f32; 2] {
        std::array::from_fn(|i| css[i] * self.drawable[i] as f32 / self.css[i] as f32)
    }
}

impl TouchDriver for TouchSource {
    fn contact(&mut self, id: ContactId, phase: TouchPhase, css: [f32; 2]) {
        self.enqueue(vec![H::Device(D::Touch {
            id,
            phase,
            px: self.pixels(css),
        })]);
    }

    fn pointer(&mut self, css: [f32; 2], compatibility: bool) {
        if !compatibility {
            self.enqueue(vec![
                H::Device(D::Pointer(self.pixels(css))),
                H::Device(D::MouseButton(MouseButton::Left, true)),
            ]);
        }
    }

    fn enqueue(&mut self, events: Vec<H>) {
        self.script.push(events);
    }
}

impl InputBackend for TouchSource {
    fn drain(&mut self, out: &mut Vec<H>) {
        self.script.drain(out);
    }

    fn rumble(&mut self, pad: PadId, effect: Rumble) -> Result<(), RumbleError> {
        self.script.rumble(pad, effect)
    }
}

pub fn touch_fixture() -> Fixture {
    Fixture::with_gestures(
        manifest(),
        TestResolver,
        Gestures::with_recognizer(VIEWPORT, ContactState::new()),
    )
}

const THRESHOLD: f64 = 8. * 65536.;

struct Contact {
    id: ContactId,
    origin: [f64; 2],
    pos: [f64; 2],
    age: u8,
    drag: bool,
}

struct ContactState {
    viewport: [u32; 2],
    contacts: [Option<Contact>; 2],
    paired: bool,
    pinch_from: Option<f64>,
    tap: bool,
}

fn distance(a: [f64; 2], b: [f64; 2]) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

fn sign(displacement: f64) -> i8 {
    i8::from(displacement > 0.) - i8::from(displacement < 0.)
}

impl ContactState {
    fn new() -> Self {
        Self {
            viewport: [0; 2],
            contacts: [None, None],
            paired: false,
            pinch_from: None,
            tap: false,
        }
    }

    fn project(&self, px: [f32; 2]) -> Option<([f64; 2], bool)> {
        let [left, top, width, height] = letterbox(self.viewport);
        if width == 0 || height == 0 || !px.iter().all(|v| v.is_finite()) {
            return None;
        }
        let offsets = [left, top];
        let sizes = [width, height];
        let q16: [f64; 2] = std::array::from_fn(|i| {
            (f64::from(px[i]) * 65536.).floor() - f64::from(offsets[i]) * 65536.
        });
        let inside = (0..2).all(|i| (0. ..f64::from(sizes[i]) * 65536.).contains(&q16[i]));
        let projected = std::array::from_fn(|i| {
            (q16[i] * f64::from(SCREEN_SIZE[i]) / f64::from(sizes[i])).trunc()
        });
        Some((projected, inside))
    }

    fn separation(&self) -> Option<f64> {
        let [a, b] = &self.contacts;
        Some(distance(a.as_ref()?.pos, b.as_ref()?.pos))
    }
}

impl GestureRecognizer for ContactState {
    fn reset(&mut self, viewport: [u32; 2]) {
        *self = Self {
            viewport,
            ..Self::new()
        };
    }

    fn contact(&mut self, id: ContactId, phase: TouchPhase, px: [f32; 2]) {
        if phase == TouchPhase::Cancel {
            self.reset(self.viewport);
            return;
        }
        let Some((pos, inside)) = self.project(px) else {
            return;
        };
        let found = self
            .contacts
            .iter()
            .position(|contact| contact.as_ref().is_some_and(|c| c.id == id));
        if phase == TouchPhase::Start {
            if inside
                && found.is_none()
                && !self.paired
                && let Some(slot) = self.contacts.iter_mut().find(|contact| contact.is_none())
            {
                *slot = Some(Contact {
                    id,
                    origin: pos,
                    pos,
                    age: 0,
                    drag: false,
                });
                if let Some(separation) = self.separation() {
                    self.paired = true;
                    self.pinch_from = Some(separation);
                    self.tap = false;
                }
            }
            return;
        }
        let Some(index) = found else {
            return;
        };
        let contact = self.contacts[index].as_mut().unwrap();
        contact.pos = pos;
        contact.drag |= distance(contact.origin, pos) > THRESHOLD;
        if phase == TouchPhase::End {
            self.tap |= !self.paired && !contact.drag && contact.age <= 12;
            self.contacts[index] = None;
            self.pinch_from = None;
            self.paired &= self.contacts.iter().any(Option::is_some);
        }
    }

    fn sample(&mut self) -> GestureSample {
        let mut sample = GestureSample {
            tap: std::mem::take(&mut self.tap),
            ..GestureSample::default()
        };
        for contact in self.contacts.iter_mut().flatten() {
            contact.age = contact.age.saturating_add(1);
            if !self.paired && contact.drag {
                let [x, y] = contact.pos;
                let [start_x, start_y] = contact.origin;
                sample.drag = [x - start_x, start_y - y].map(|delta| {
                    if delta.abs() > THRESHOLD {
                        sign(delta)
                    } else {
                        0
                    }
                });
            }
        }
        if let Some((from, now)) = self.pinch_from.zip(self.separation())
            && (now - from).abs() >= THRESHOLD
        {
            sample.pinch = sign(now - from);
            self.pinch_from = Some(now);
        }
        sample
    }
}
