//! Touches as the pointer (M-31), for games that set `Game::TOUCH` to `TouchMode::Pointer` or
//! `TouchMode::PointerAndPinch` or `TouchMode::Fingers`.
//!
//! The first finger down moves the pointer and holds the left mouse button until it lifts, so a game that reads the
//! mouse plays the same with a finger, and recordings and replays see ordinary mouse input. Other fingers are
//! ignored while it is down, unless pinching is on: then a second finger ends the first one's press and the two turn
//! the mouse wheel by moving apart or together. Cancellation and focus loss report `PointerLeft` before the button
//! release so screen-space games can cancel the gesture. A finger that lands and lifts between two frames still
//! presses: its release waits for the next frame, because the button is sampled once a frame.
//!
//! With `TouchMode::Fingers` the pointer also keeps every finger's place, and each press and release waits for a tick
//! to have had the one before, so that a tick can tell whether a press was a widget's or the game's.

use super::{ContactId, DeviceEvent, FingerPlaces, MouseButton, TouchPhase};
use game::Finger;

/// How much further apart (or closer) two fingers move for each wheel notch: three notches are about a doubling.
const PINCH_STEP: f32 = 1.25;
/// Fingers closer than this many points count as this far apart, so a small slip between them turns no wheel.
const PINCH_NEAREST: f32 = 40.0;

/// Two fingers turning the wheel, and the distance in pixels the next notch is measured from.
#[derive(Clone, Copy, Debug)]
struct Pinch {
    fingers: [ContactId; 2],
    from: f32,
}

/// Fingers turned into pointer moves, left button presses and, with [`TouchPointer::with_pinch`], wheel notches.
#[derive(Debug, Default)]
pub struct TouchPointer {
    /// The finger holding the button.
    finger: Option<ContactId>,
    pinching: bool,
    pinch: Option<Pinch>,
    /// Every finger on the screen, kept only while pinching is on.
    down: Vec<(ContactId, [f32; 2])>,
    /// Window pixels to a point; 0 until it is set, read as 1.
    scale: f32,
    /// Events not yet reported, in order.
    queue: Vec<DeviceEvent>,
    /// Every finger's place, only for `TouchMode::Fingers`.
    fingers: Option<FingerPlaces>,
    /// Presses queued and presses reported, so far.
    presses: u32,
    reported: u32,
    /// Whether the button is held in what was reported, and whether it changed since the last tick.
    held: bool,
    changed: bool,
}

impl TouchPointer {
    /// A pointer whose second finger starts a pinch that turns the wheel (`TouchMode::PointerAndPinch`).
    pub fn with_pinch() -> TouchPointer {
        TouchPointer {
            pinching: true,
            ..TouchPointer::default()
        }
    }

    /// A pointer that keeps every finger's place too (`TouchMode::Fingers`).
    pub fn with_fingers() -> TouchPointer {
        TouchPointer {
            fingers: Some(FingerPlaces::default()),
            ..TouchPointer::default()
        }
    }

    /// The fingers for one tick, once the UI has had its press: `widget` says a widget holds the pointer. None in any
    /// other touch mode. `to_screen` turns window pixels into screen space.
    pub fn take_fingers(
        &mut self,
        widget: bool,
        to_screen: impl Fn([f32; 2]) -> [i16; 2],
    ) -> [Option<Finger>; 5] {
        self.changed = false;
        let reported = self.reported;
        self.fingers.as_mut().map_or([None; 5], |places| {
            places.take_after(reported, widget, to_screen)
        })
    }

    /// As [`TouchPointer::take_fingers`] for a tick whose input the game does not get: every finger that is down stays
    /// out until it lifts.
    pub fn drop_fingers(&mut self) {
        self.changed = false;
        if let Some(places) = self.fingers.as_mut() {
            places.clear();
        }
    }

    /// Sets how many window pixels a point is, so a pinch feels the same on every screen.
    pub fn set_scale(&mut self, scale: f32) {
        if scale.is_finite() && scale > 0.0 {
            self.scale = scale;
        }
    }

    /// Whether a finger holds the button.
    pub fn is_down(&self) -> bool {
        self.finger.is_some()
    }

    /// Whether something a finger did has not been reported yet.
    pub fn is_waiting(&self) -> bool {
        !self.queue.is_empty()
    }

    /// A finger touched, moved or lifted at `px` window pixels.
    pub fn contact(&mut self, id: ContactId, phase: TouchPhase, px: [f32; 2]) {
        if self.pinching && self.pinch_contact(id, phase, px) {
            return;
        }
        match phase {
            TouchPhase::Start if self.finger.is_none() => {
                self.finger = Some(id);
                self.presses += 1;
                self.queue.push(DeviceEvent::Pointer(px));
                self.queue
                    .push(DeviceEvent::MouseButton(MouseButton::Left, true));
            }
            TouchPhase::Move if self.finger == Some(id) => {
                self.queue.push(DeviceEvent::Pointer(px));
            }
            TouchPhase::End if self.finger == Some(id) => {
                self.queue.push(DeviceEvent::Pointer(px));
                self.lift();
            }
            TouchPhase::Cancel if self.finger == Some(id) => self.cancel(),
            _ => {}
        }
        if self.fingers.is_some() && phase == TouchPhase::Cancel {
            // The device took the touches away, so none of them is the game's any more.
            self.release_all();
        } else if let Some(places) = self.fingers.as_mut() {
            places.contact(id, phase, px);
            if phase == TouchPhase::Start && self.finger == Some(id) {
                places.point(id, self.presses);
            }
        }
    }

    /// Follows every finger for a pinch. True when `id` is not the one finger that moves the pointer. A finger left
    /// over from a pinch does nothing, and no new finger presses, until every finger has lifted.
    fn pinch_contact(&mut self, id: ContactId, phase: TouchPhase, px: [f32; 2]) -> bool {
        let known = self.down.iter().position(|(finger, _)| *finger == id);
        match (phase, known) {
            (TouchPhase::Start, None) => {
                self.down.push((id, px));
                if let Some(first) = self.finger {
                    self.drop_press();
                    let fingers = [first, id];
                    self.pinch = self
                        .spread(fingers)
                        .map(|(_, from)| Pinch { fingers, from });
                }
                self.down.len() > 1
            }
            (TouchPhase::Start | TouchPhase::Move, Some(at)) => {
                self.down[at].1 = px;
                self.turn_wheel();
                self.finger != Some(id)
            }
            (TouchPhase::End | TouchPhase::Cancel, Some(at)) => {
                self.down.remove(at);
                if self.pinch.is_some_and(|p| p.fingers.contains(&id)) {
                    self.pinch = None;
                }
                self.finger != Some(id)
            }
            (_, None) => true,
        }
    }

    /// The point midway between two fingers and how far apart they are.
    fn spread(&self, fingers: [ContactId; 2]) -> Option<([f32; 2], f32)> {
        let [a, b] = fingers.map(|id| {
            let found = self.down.iter().find(|(finger, _)| *finger == id);
            found.map(|(_, px)| *px)
        });
        let ([ax, ay], [bx, by]) = (a?, b?);
        let nearest = PINCH_NEAREST * if self.scale > 0.0 { self.scale } else { 1.0 };
        let apart = (ax - bx).hypot(ay - by).max(nearest);
        apart
            .is_finite()
            .then_some(([(ax + bx) / 2.0, (ay + by) / 2.0], apart))
    }

    /// Reports a wheel notch at the midpoint for each step the pinching fingers have moved apart (up) or together
    /// (down).
    fn turn_wheel(&mut self) {
        let Some(mut pinch) = self.pinch else {
            return;
        };
        let Some((middle, apart)) = self.spread(pinch.fingers) else {
            return;
        };
        let mut notches = 0.0;
        while apart >= pinch.from * PINCH_STEP {
            pinch.from *= PINCH_STEP;
            notches += 1.0;
        }
        while apart <= pinch.from / PINCH_STEP {
            pinch.from /= PINCH_STEP;
            notches -= 1.0;
        }
        self.pinch = Some(pinch);
        if notches != 0.0 {
            self.queue.push(DeviceEvent::Pointer(middle));
            self.queue.push(DeviceEvent::WheelLines(notches));
        }
    }

    /// Ends the first finger's press for a pinch: forgotten if the game has not seen it yet, canceled if it has.
    fn drop_press(&mut self) {
        let is = |e: &DeviceEvent, down| *e == DeviceEvent::MouseButton(MouseButton::Left, down);
        let press = self.queue.iter().rposition(|e| is(e, true));
        let release = self.queue.iter().rposition(|e| is(e, false));
        match press {
            Some(press) if release.is_none_or(|release| release < press) => {
                // The pointer move just before the press goes with it.
                self.queue.truncate(press.saturating_sub(1));
                self.finger = None;
            }
            _ => self.cancel(),
        }
    }

    /// Cancels a held finger and any pinch (the app lost focus or went to the background).
    pub fn release_all(&mut self) {
        self.down.clear();
        self.pinch = None;
        if self.finger.is_some() {
            self.cancel();
        }
        if let Some(places) = self.fingers.as_mut() {
            places.clear();
            // Presses that no frame has reported are forgotten.
            self.queue.clear();
            self.reported = self.presses;
            self.changed = false;
            if self.held {
                self.cancel();
            }
        }
    }

    /// Lets go of every finger because the window changed under them: `queue` holds pixels of the old one, so what no
    /// frame has reported is forgotten, a whole tap too, and a press that was reported is canceled. A finger still on
    /// the glass does nothing until it lands again.
    pub fn let_go(&mut self) {
        self.queue.clear();
        self.down.clear();
        self.pinch = None;
        self.finger = None;
        self.reported = self.presses;
        self.changed = false;
        if let Some(places) = self.fingers.as_mut() {
            places.clear();
        }
        if self.held {
            self.cancel();
        }
    }

    fn cancel(&mut self) {
        self.queue.push(DeviceEvent::PointerLeft);
        self.lift();
    }

    fn lift(&mut self) {
        self.finger = None;
        self.queue
            .push(DeviceEvent::MouseButton(MouseButton::Left, false));
    }

    /// Moves this frame's events to `out`. A release that follows a press reported in the same call, and everything
    /// after it, waits for the next call. With [`TouchPointer::with_fingers`] it waits for the next tick, and so does a
    /// press that follows a release.
    pub fn drain(&mut self, out: &mut Vec<DeviceEvent>) {
        let by_tick = self.fingers.is_some();
        let mut changed = by_tick && self.changed;
        let mut split = self.queue.len();
        for (i, event) in self.queue.iter().enumerate() {
            match event {
                DeviceEvent::MouseButton(MouseButton::Left, down)
                    if changed && (by_tick || !down) =>
                {
                    // The pointer move or cancellation just before it goes with it.
                    split = if i > 0
                        && matches!(
                            self.queue[i - 1],
                            DeviceEvent::Pointer(_) | DeviceEvent::PointerLeft
                        ) {
                        i - 1
                    } else {
                        i
                    };
                    break;
                }
                DeviceEvent::MouseButton(MouseButton::Left, down) => {
                    changed = by_tick || *down;
                    self.reported += u32::from(*down);
                    self.held = *down;
                }
                _ => {}
            }
        }
        self.changed = changed;
        out.extend(self.queue.drain(..split));
    }
}
