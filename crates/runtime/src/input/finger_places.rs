//! The place each finger takes in `Inputs::fingers` (phone input contract). Plain code: the phone runner and the
//! browser player feed it touches and take the fingers for each tick.

use game::Finger;

use super::{ContactId, TouchPhase};

#[derive(Clone, Copy, Debug)]
struct Down {
    id: ContactId,
    px: [f32; 2],
    /// Whether a tick has had it.
    seen: bool,
    /// It lifted before any tick had it, so it stays for one.
    lifted: bool,
    /// For a finger that is also the pointer: which of the pointer's presses is its own, counted from 1.
    press: Option<u32>,
}

#[derive(Clone, Copy, Debug, Default)]
struct Place {
    finger: Option<Down>,
    /// A finger was here last tick, so the next tick finds the place empty, even if another finger is waiting.
    left: bool,
}

/// Up to five fingers, each in its own place from landing to lifting.
#[derive(Clone, Debug, Default)]
pub struct FingerPlaces {
    places: [Place; 5],
}

impl FingerPlaces {
    /// A finger touched, moved or lifted at `px` window pixels. One that lands while five others are down is ignored
    /// until it lands again.
    pub fn contact(&mut self, id: ContactId, phase: TouchPhase, px: [f32; 2]) {
        let real = px.iter().all(|v| v.is_finite());
        let known = self.places.iter_mut().find(|place| {
            let finger = place.finger.as_ref();
            finger.is_some_and(|f| f.id == id && !f.lifted)
        });
        if let Some(place) = known {
            if let Some(finger) = place.finger.as_mut().filter(|_| real)
                && phase != TouchPhase::Start
            {
                finger.px = px;
            }
            match phase {
                TouchPhase::Move => {}
                TouchPhase::Cancel => place.empty(),
                // A landing here means the host missed the lift.
                TouchPhase::End | TouchPhase::Start => place.lift(),
            }
        }
        if phase == TouchPhase::Start && real {
            let free = |place: &Place| place.finger.is_none();
            let at = self.places.iter().position(|p| free(p) && !p.left);
            if let Some(at) = at.or_else(|| self.places.iter().position(free)) {
                self.places[at].finger = Some(Down {
                    id,
                    px,
                    seen: false,
                    lifted: false,
                    press: None,
                });
            }
        }
    }

    /// Says that finger `id`, which has just landed, is the pointer too, with its press number `press`.
    pub(super) fn point(&mut self, id: ContactId, press: u32) {
        let fingers = self.places.iter_mut().filter_map(|p| p.finger.as_mut());
        for finger in fingers.filter(|f| f.id == id && !f.lifted) {
            finger.press = Some(press);
        }
    }

    /// Empties every place, for a sheet that opens, focus loss or the background. A finger still down stays out until
    /// it lifts and lands again.
    pub fn clear(&mut self) {
        self.places.iter_mut().for_each(Place::empty);
    }

    /// One tick's fingers. `to_screen` turns window pixels into screen space.
    pub fn take(&mut self, to_screen: impl Fn([f32; 2]) -> [i16; 2]) -> [Option<Finger>; 5] {
        self.take_after(0, false, to_screen)
    }

    /// As [`FingerPlaces::take`], when the pointer has reported `presses` presses. A finger whose own press is still to
    /// come waits for it, and the one whose press was the last is left out until it lifts if a `widget` has it.
    pub(super) fn take_after(
        &mut self,
        presses: u32,
        widget: bool,
        to_screen: impl Fn([f32; 2]) -> [i16; 2],
    ) -> [Option<Finger>; 5] {
        self.places.each_mut().map(|place| {
            let press = place.finger.as_ref().and_then(|finger| finger.press);
            if widget && press == Some(presses) {
                place.empty();
            }
            if std::mem::take(&mut place.left) {
                return None;
            }
            if press.is_some_and(|press| press > presses) {
                return None;
            }
            let finger = place.finger.as_mut()?;
            finger.seen = true;
            let pos = to_screen(finger.px);
            if finger.lifted {
                place.empty();
            }
            Some(Finger { pos })
        })
    }
}

impl Place {
    fn empty(&mut self) {
        self.left |= self.finger.take().is_some_and(|finger| finger.seen);
    }

    fn lift(&mut self) {
        match self.finger.as_mut() {
            Some(finger) if !finger.seen => finger.lifted = true,
            _ => self.empty(),
        }
    }
}
