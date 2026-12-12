//! On-screen touch controls for phones and tablets (F-141).
//!
//! A finger that lands on the left half of the virtual screen becomes a floating stick centred where it landed;
//! one that lands at the top middle holds Start (most HUDs keep that spot free), and one anywhere else on the right
//! half holds Action.
//! The controls press player one's default keys, so games, bindings and replays see ordinary key presses.

use fixed::{Fx, WorldPos};
use game::{Color, DrawItem, DrawList, Space};

use super::{ContactId, DeviceEvent, KeyCode, TouchPhase};

/// The keys the pad can hold, in the order their changes are reported.
const KEYS: [KeyCode; 6] = [
    KeyCode::KeyA,
    KeyCode::KeyD,
    KeyCode::KeyW,
    KeyCode::KeyS,
    KeyCode::KeyJ,
    KeyCode::Space,
];
const LEFT: usize = 0;
const RIGHT: usize = 1;
const UP: usize = 2;
const DOWN: usize = 3;
const ACTION: usize = 4;
const START: usize = 5;

/// Virtual screen units the stick must move sideways, or up or down, before it presses a key.
const DEAD_X: f32 = 24.;
const DEAD_Y: f32 = 48.;
/// How far the drawn knob may move from the stick's centre.
const KNOB_REACH: f32 = 70.;
/// Where the stick is drawn while no finger holds it, and the buttons, from the screen's left and bottom edges, its
/// right and bottom edges, and its top middle (E5 rule 13; 180, 560 and 1160, 600 and 640, 40 on 1280 by 720).
const STICK_REST: [f32; 2] = [180., 160.];
const ACTION_AT: [f32; 2] = [120., 120.];
const START_Y: f32 = 40.;
/// The Start zone at the top middle: within this many units of the centre line, and above this y.
const START_ZONE: [f32; 2] = [90., 110.];
/// Draw ids, far above any a game uses.
const DRAW_ID: u32 = 0x7f00_0000;

#[derive(Clone, Copy, Debug)]
enum Role {
    Stick { origin: [f32; 2], at: [f32; 2] },
    Button(usize),
}

/// Touch contacts turned into held keys, and drawn as a stick and two buttons.
#[derive(Clone, Debug)]
pub struct TouchPad {
    viewport: [u32; 2],
    screen: game::ScreenSetup,
    contacts: Vec<(ContactId, Role)>,
    sent: [bool; KEYS.len()],
    shown: bool,
}

impl TouchPad {
    /// A hidden pad for a drawable of `viewport` pixels. The first touch shows it.
    pub fn new(viewport: [u32; 2]) -> Self {
        Self {
            viewport,
            screen: game::ScreenSetup::default(),
            contacts: Vec::new(),
            sent: [false; KEYS.len()],
            shown: false,
        }
    }

    pub fn set_viewport(&mut self, viewport: [u32; 2]) {
        self.viewport = viewport;
    }

    pub fn show(&mut self) {
        self.shown = true;
    }

    /// Hides the controls, for example when a controller is used. Held keys stay held until their fingers lift.
    pub fn hide(&mut self) {
        self.shown = false;
    }

    pub fn is_shown(&self) -> bool {
        self.shown
    }

    /// One touch report in drawable pixels.
    pub fn contact(&mut self, id: ContactId, phase: TouchPhase, px: [f32; 2]) {
        let at = self.to_screen(px);
        let index = self.contacts.iter().position(|(c, _)| *c == id);
        match (phase, index) {
            (TouchPhase::Start, None) => {
                self.shown = true;
                let has_stick = self.stick().is_some();
                let middle = self.size()[0] / 2.;
                let role = if (at[0] - middle).abs() < START_ZONE[0] && at[1] < START_ZONE[1] {
                    Role::Button(START)
                } else if at[0] < middle {
                    if has_stick {
                        return;
                    }
                    Role::Stick { origin: at, at }
                } else {
                    Role::Button(ACTION)
                };
                self.contacts.push((id, role));
            }
            (TouchPhase::Start | TouchPhase::Move, Some(i)) => {
                if let Role::Stick { at: held, .. } = &mut self.contacts[i].1 {
                    *held = at;
                }
            }
            (TouchPhase::End | TouchPhase::Cancel, Some(i)) => {
                self.contacts.remove(i);
            }
            _ => {}
        }
    }

    /// Lifts every finger, for example when the app is sent to the background.
    pub fn release_all(&mut self) {
        self.contacts.clear();
    }

    /// Appends a key report for every key whose held state changed since the last drain.
    pub fn drain(&mut self, out: &mut Vec<DeviceEvent>) {
        let held = self.held();
        for (i, code) in KEYS.into_iter().enumerate() {
            if held[i] != self.sent[i] {
                out.push(DeviceEvent::Key(code, held[i]));
            }
        }
        self.sent = held;
    }

    /// Draws the controls in screen space while they are shown.
    pub fn draw(&self, out: &mut DrawList) {
        if !self.shown {
            return;
        }
        let held = self.held();
        let (origin, knob) = match self.stick() {
            Some((origin, at)) => {
                let d = [at[0] - origin[0], at[1] - origin[1]];
                let scale = KNOB_REACH / d[0].hypot(d[1]).max(KNOB_REACH);
                (origin, [origin[0] + d[0] * scale, origin[1] + d[1] * scale])
            }
            None => (self.stick_rest(), self.stick_rest()),
        };
        let [w, h] = self.size();
        let button = |on: bool| if on { Color::Gray } else { Color::Dim };
        let items = [
            (origin, 80, Color::Dim),
            (knob, 34, Color::Gray),
            (
                [w - ACTION_AT[0], h - ACTION_AT[1]],
                60,
                button(held[ACTION]),
            ),
            ([w / 2., START_Y], 24, button(held[START])),
        ];
        for (n, (at, radius, color)) in (0..).zip(items) {
            let item = DrawItem::Circle {
                center: screen_pos(at),
                radius: Fx::from_int(radius),
                color,
            };
            out.push_in(Space::Screen, DRAW_ID + n, true, item);
        }
    }

    fn stick(&self) -> Option<([f32; 2], [f32; 2])> {
        self.contacts.iter().find_map(|(_, role)| match role {
            Role::Stick { origin, at } => Some((*origin, *at)),
            Role::Button(_) => None,
        })
    }

    fn held(&self) -> [bool; KEYS.len()] {
        let mut held = [false; KEYS.len()];
        for (_, role) in &self.contacts {
            match role {
                Role::Button(key) => held[*key] = true,
                Role::Stick { origin, at } => {
                    let [dx, dy] = [at[0] - origin[0], at[1] - origin[1]];
                    held[LEFT] |= dx < -DEAD_X;
                    held[RIGHT] |= dx > DEAD_X;
                    held[UP] |= dy < -DEAD_Y;
                    held[DOWN] |= dy > DEAD_Y;
                }
            }
        }
        held
    }

    /// The game screen's size in virtual pixels.
    fn size(&self) -> [f32; 2] {
        self.screen.screen.size.map(f32::from)
    }

    fn stick_rest(&self) -> [f32; 2] {
        [STICK_REST[0], self.size()[1] - STICK_REST[1]]
    }

    /// Maps touches through `setup`'s frame onto its screen from now on (E5 rule 7).
    pub fn set_screen(&mut self, setup: game::ScreenSetup) {
        self.screen = setup;
    }

    /// Drawable pixels to virtual screen units. Points in the bars land outside the screen.
    fn to_screen(&self, px: [f32; 2]) -> [f32; 2] {
        let [left, top, width, height] = self.screen.place(self.viewport).rect.map(|n| n as f32);
        let [fw, fh] = self.screen.screen.size.map(f32::from);
        if width <= 0. || height <= 0. {
            return [0., 0.];
        }
        [(px[0] - left) * fw / width, (px[1] - top) * fh / height]
    }
}

fn screen_pos(at: [f32; 2]) -> WorldPos {
    let [x, y] = at.map(|v| Fx::from_int(v.round() as i32));
    WorldPos::from_units(x, y)
}
