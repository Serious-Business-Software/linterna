//! Pads read by polling, such as Apple's GameController framework on iOS (F-144). Each poll gives every connected
//! pad's whole state; the difference from the last poll becomes the same `PadInput` reports gilrs produces, so the
//! bindings and games see no difference.

use std::cell::Cell;
use std::collections::{BTreeMap, VecDeque};
use std::rc::Rc;

use super::{PadInput, PadReports, axis_value};
use crate::input::{PadAxis, PadButton, PadId};

const BUTTONS: [PadButton; 16] = [
    PadButton::South,
    PadButton::East,
    PadButton::West,
    PadButton::North,
    PadButton::DPadUp,
    PadButton::DPadDown,
    PadButton::DPadLeft,
    PadButton::DPadRight,
    PadButton::LeftBumper,
    PadButton::RightBumper,
    PadButton::LeftTrigger,
    PadButton::RightTrigger,
    PadButton::Start,
    PadButton::Select,
    PadButton::LeftThumb,
    PadButton::RightThumb,
];
const AXES: [PadAxis; 6] = [
    PadAxis::LeftX,
    PadAxis::LeftY,
    PadAxis::RightX,
    PadAxis::RightY,
    PadAxis::LeftTrigger,
    PadAxis::RightTrigger,
];
/// A trigger counts as its button past half way.
const TRIGGER_PRESS: f32 = 0.5;

/// One pad's whole state: every standard button and axis.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PadSnapshot {
    buttons: [bool; BUTTONS.len()],
    axes: [f32; AXES.len()],
}

impl PadSnapshot {
    pub fn set_button(&mut self, button: PadButton, down: bool) {
        self.buttons[button_index(button)] = down;
    }

    /// Sets an axis, clamped to `-1..=1` (a non-finite value becomes zero).
    pub fn set_axis(&mut self, axis: PadAxis, value: f32) {
        self.axes[axis_index(axis)] = axis_value(value);
    }

    pub fn button(&self, button: PadButton) -> bool {
        self.buttons[button_index(button)]
    }

    pub fn axis(&self, axis: PadAxis) -> f32 {
        self.axes[axis_index(axis)]
    }
}

fn button_index(button: PadButton) -> usize {
    BUTTONS.iter().position(|b| *b == button).unwrap_or(0)
}

fn axis_index(axis: PadAxis) -> usize {
    AXES.iter().position(|a| *a == axis).unwrap_or(0)
}

/// The elements of Apple's extended gamepad profile (`GCExtendedGamepad`), as read on one poll. Sticks point up
/// for positive y, triggers run from 0 to 1, and `dpad` is up, down, left, right.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct AppleGamepad {
    pub a: bool,
    pub b: bool,
    pub x: bool,
    pub y: bool,
    pub dpad: [bool; 4],
    pub left_shoulder: bool,
    pub right_shoulder: bool,
    pub left_trigger: f32,
    pub right_trigger: f32,
    pub menu: bool,
    pub options: bool,
    pub left_thumb: bool,
    pub right_thumb: bool,
    pub left_stick: [f32; 2],
    pub right_stick: [f32; 2],
}

impl AppleGamepad {
    /// The standard layout: A is South, B East, X West, Y North, Menu Start and Options Select.
    pub fn snapshot(&self) -> PadSnapshot {
        let mut snap = PadSnapshot::default();
        let [up, down, left, right] = self.dpad;
        for (button, held) in [
            (PadButton::South, self.a),
            (PadButton::East, self.b),
            (PadButton::West, self.x),
            (PadButton::North, self.y),
            (PadButton::DPadUp, up),
            (PadButton::DPadDown, down),
            (PadButton::DPadLeft, left),
            (PadButton::DPadRight, right),
            (PadButton::LeftBumper, self.left_shoulder),
            (PadButton::RightBumper, self.right_shoulder),
            (PadButton::LeftTrigger, self.left_trigger > TRIGGER_PRESS),
            (PadButton::RightTrigger, self.right_trigger > TRIGGER_PRESS),
            (PadButton::Start, self.menu),
            (PadButton::Select, self.options),
            (PadButton::LeftThumb, self.left_thumb),
            (PadButton::RightThumb, self.right_thumb),
        ] {
            snap.set_button(button, held);
        }
        for (axis, value) in [
            (PadAxis::LeftX, self.left_stick[0]),
            (PadAxis::LeftY, self.left_stick[1]),
            (PadAxis::RightX, self.right_stick[0]),
            (PadAxis::RightY, self.right_stick[1]),
            (PadAxis::LeftTrigger, self.left_trigger),
            (PadAxis::RightTrigger, self.right_trigger),
        ] {
            snap.set_axis(axis, value);
        }
        snap
    }
}

type Poll = Box<dyn FnMut(&mut Vec<(PadId, PadSnapshot)>)>;

/// A `PadReports` source fed by a poll of every connected pad's snapshot.
pub struct SnapshotPads {
    poll: Poll,
    last: BTreeMap<PadId, PadSnapshot>,
    queue: VecDeque<PadInput>,
    polled: bool,
    used: Rc<Cell<bool>>,
    scratch: Vec<(PadId, PadSnapshot)>,
}

impl SnapshotPads {
    pub fn new(poll: impl FnMut(&mut Vec<(PadId, PadSnapshot)>) + 'static) -> Self {
        Self {
            poll: Box::new(poll),
            last: BTreeMap::new(),
            queue: VecDeque::new(),
            polled: false,
            used: Rc::default(),
            scratch: Vec::new(),
        }
    }

    /// Set to true whenever a button goes down, so a runner can hide its touch controls. The runner clears it.
    pub fn used(&self) -> Rc<Cell<bool>> {
        self.used.clone()
    }

    /// Queues the reports that turn the last snapshot into `pads`.
    pub fn update(&mut self, pads: &[(PadId, PadSnapshot)]) {
        let now: BTreeMap<PadId, PadSnapshot> = pads.iter().copied().collect();
        let gone: Vec<PadId> = self
            .last
            .keys()
            .filter(|id| !now.contains_key(id))
            .copied()
            .collect();
        self.queue
            .extend(gone.into_iter().map(PadInput::Disconnected));
        for (&id, snap) in &now {
            let before = match self.last.get(&id) {
                Some(before) => *before,
                None => {
                    self.queue.push_back(PadInput::Connected(id));
                    PadSnapshot::default()
                }
            };
            for (i, button) in BUTTONS.into_iter().enumerate() {
                if snap.buttons[i] != before.buttons[i] {
                    self.queue
                        .push_back(PadInput::Button(id, button, snap.buttons[i]));
                    if snap.buttons[i] {
                        self.used.set(true);
                    }
                }
            }
            for (i, axis) in AXES.into_iter().enumerate() {
                if snap.axes[i] != before.axes[i] {
                    self.queue.push_back(PadInput::Axis(id, axis, snap.axes[i]));
                }
            }
        }
        self.last = now;
    }
}

impl PadReports for SnapshotPads {
    /// Polls once per drain: when the queue runs dry it polls, and the next time it runs dry it ends the drain.
    fn next_report(&mut self) -> Option<PadInput> {
        if let Some(report) = self.queue.pop_front() {
            return Some(report);
        }
        if self.polled {
            self.polled = false;
            return None;
        }
        self.polled = true;
        let mut pads = std::mem::take(&mut self.scratch);
        pads.clear();
        (self.poll)(&mut pads);
        self.update(&pads);
        self.scratch = pads;
        self.next_report()
    }

    fn connected(&self) -> Vec<PadId> {
        self.last.keys().copied().collect()
    }

    fn axes(&self) -> Vec<(PadId, PadAxis, f32)> {
        let mut axes = Vec::new();
        for (&id, snap) in &self.last {
            axes.extend(AXES.into_iter().map(|axis| (id, axis, snap.axis(axis))));
        }
        axes
    }
}
