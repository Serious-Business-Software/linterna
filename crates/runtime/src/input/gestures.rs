use super::{ContactId, TouchPhase};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct GestureSample {
    pub tap: bool,
    pub drag: [i8; 2],
    pub pinch: i8,
}

/// The contact tracking seam used by the gate's fixture recognizer.
pub trait GestureRecognizer {
    fn reset(&mut self, viewport: [u32; 2]);
    fn contact(&mut self, id: ContactId, phase: TouchPhase, px: [f32; 2]);
    fn sample(&mut self) -> GestureSample;
    /// Projects contacts through `setup`'s frame onto its screen from now on (E5 rule 7); recognizers that do not
    /// project ignore it.
    fn set_screen(&mut self, _setup: game::ScreenSetup) {}
}

/// One Q16 virtual-screen pixel, the space drag and pinch distances are measured in.
type Q16 = f64;
const PIXEL: Q16 = 65536.;
/// A drag latches and a drag component or pinch pulse needs strictly more than this many pixels.
const THRESHOLD: Q16 = 8. * PIXEL;
/// Only a contact lifted at most this many sampled ticks after its start can tap.
const TAP_TICKS: u8 = 12;

struct Contact {
    id: ContactId,
    origin: [Q16; 2],
    pos: [Q16; 2],
    age: u8,
    drag: bool,
}

/// The production recognizer: ordered contacts projected to Q16 virtual screen pixels.
pub struct ContactGestures {
    viewport: [u32; 2],
    screen: game::ScreenSetup,
    contacts: [Option<Contact>; 2],
    paired: bool,
    pinch_from: Option<Q16>,
    tap: bool,
}

impl ContactGestures {
    pub fn new() -> Self {
        Self {
            viewport: [0; 2],
            screen: game::ScreenSetup::default(),
            contacts: [None, None],
            paired: false,
            pinch_from: None,
            tap: false,
        }
    }

    /// Projects a drawable pixel through the placed frame into the virtual screen's Q16 space.
    fn project(&self, px: [f32; 2]) -> Option<([Q16; 2], bool)> {
        let [left, top, width, height] = self.screen.place(self.viewport).rect;
        let screen = self.screen.screen.size;
        if width == 0 || height == 0 || !px.iter().all(|v| v.is_finite()) {
            return None;
        }
        let offsets = [left, top];
        let sizes = [width, height];
        let q16: [Q16; 2] = std::array::from_fn(|i| {
            (f64::from(px[i]) * PIXEL).floor() - f64::from(offsets[i]) * PIXEL
        });
        let inside = (0..2).all(|i| (0. ..f64::from(sizes[i]) * PIXEL).contains(&q16[i]));
        let projected =
            std::array::from_fn(|i| (q16[i] * f64::from(screen[i]) / f64::from(sizes[i])).trunc());
        Some((projected, inside))
    }

    fn separation(&self) -> Option<Q16> {
        let [a, b] = &self.contacts;
        Some(distance(a.as_ref()?.pos, b.as_ref()?.pos))
    }
}

impl Default for ContactGestures {
    fn default() -> Self {
        Self::new()
    }
}

fn distance(a: [Q16; 2], b: [Q16; 2]) -> Q16 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

fn sign(displacement: Q16) -> i8 {
    i8::from(displacement > 0.) - i8::from(displacement < 0.)
}

impl GestureRecognizer for ContactGestures {
    fn set_screen(&mut self, setup: game::ScreenSetup) {
        self.screen = setup;
    }

    fn reset(&mut self, viewport: [u32; 2]) {
        *self = Self {
            viewport,
            screen: self.screen,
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
            self.tap |= !self.paired && !contact.drag && contact.age <= TAP_TICKS;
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

/// Shared recognizer. Reset cancels all contacts and updates the projection.
pub struct Gestures {
    recognizer: Box<dyn GestureRecognizer>,
}

impl Gestures {
    /// Projects contacts through `setup`'s frame from now on (E5 rule 7).
    pub fn set_screen(&mut self, setup: game::ScreenSetup) {
        self.recognizer.set_screen(setup);
    }

    pub fn new(viewport: [u32; 2]) -> Self {
        Self::with_recognizer(viewport, ContactGestures::new())
    }

    pub fn with_recognizer(
        viewport: [u32; 2],
        mut recognizer: impl GestureRecognizer + 'static,
    ) -> Self {
        recognizer.reset(viewport);
        Self {
            recognizer: Box::new(recognizer),
        }
    }

    pub fn reset(&mut self, viewport: [u32; 2]) {
        self.recognizer.reset(viewport);
    }

    pub fn contact(&mut self, id: ContactId, phase: TouchPhase, px: [f32; 2]) {
        self.recognizer.contact(id, phase, px);
    }

    pub fn sample(&mut self) -> GestureSample {
        self.recognizer.sample()
    }
}
