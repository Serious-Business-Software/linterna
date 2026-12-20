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
const KEYS: [KeyCode; 8] = [
    KeyCode::KeyA,
    KeyCode::KeyD,
    KeyCode::KeyW,
    KeyCode::KeyS,
    KeyCode::KeyJ,
    KeyCode::Space,
    KeyCode::KeyK,
    KeyCode::KeyP,
];
const LEFT: usize = 0;
const RIGHT: usize = 1;
const UP: usize = 2;
const DOWN: usize = 3;
const ACTION: usize = 4;
const START: usize = 5;
const SECONDARY: usize = 6;
const PAUSE: usize = 7;

/// Virtual screen units the stick must move sideways, or up or down, before it presses a key.
const DEAD_X: f32 = 24.;
const DEAD_Y: f32 = 48.;
/// Floating-stick deadzone for `DualControls` top-down/grid arcade games (calm, non-twitchy).
const DUAL_DEAD: f32 = 28.;
/// Active deadzone when directly tapping/sliding on the anchored D-pad visual.
const DUAL_DPAD_DEAD: f32 = 14.;
/// Hysteresis multiplier favoring the active cardinal axis near 45° diagonals (prevents accidental 90° turns).
const DUAL_AXIS_HYSTERESIS: f32 = 1.30;
/// How far the drawn knob may move from the stick's centre.
const KNOB_REACH: f32 = 70.;
/// Where the stick is drawn while no finger holds it, and the buttons, from the screen's left and bottom edges, its
/// right and bottom edges, and its top middle (E5 rule 13; 180, 560 and 1160, 600 and 640, 40 on 1280 by 720).
const STICK_REST: [f32; 2] = [180., 160.];
const ACTION_AT: [f32; 2] = [120., 120.];
const START_Y: f32 = 40.;
/// The Start zone at the top middle: within this many units of the centre line, and above this y.
const START_ZONE: [f32; 2] = [90., 110.];
/// `DualControls` right-hand wing layout (relative to the full visible `ScreenView` edges so buttons
/// sit cleanly in the wide iPhone side wings off the playable world, matching `draw_touch_controls` 1:1).
const DUAL_DPAD_OFFSET_X: f32 = 90.;
const DUAL_DPAD_Y: f32 = 544.;
const DUAL_DPAD_TAP_INNER: f32 = 10.;
const DUAL_DPAD_TAP_OUTER: f32 = 148.;
const DUAL_RIGHT_OFFSET_X: f32 = 88.;
const DUAL_PAUSE_Y: f32 = 124.;
const DUAL_PAUSE_RADIUS: f32 = 82.;
const DUAL_CHARGE_Y: f32 = 446.;
const DUAL_CHARGE_RADIUS: f32 = 82.;
/// Secondary top-center Pause tap fallback on the HUD console bar.
const DUAL_HUD_PAUSE_ZONE: [f32; 2] = [140., 76.];
/// `Pinball` layout hit zones, in the virtual units of a 720 by 1280 portrait screen, which is the screen a `Pinball`
/// game must use: the zones are fixed positions, not derived from the screen, so a game draws its Pause, Launch and
/// Nudge art at these spots.
const PINBALL_PAUSE_AT: [f32; 2] = [668., 146.];
const PINBALL_PAUSE_RADIUS: f32 = 50.;
const PINBALL_LAUNCH_AT: [f32; 2] = [646., 1212.];
const PINBALL_LAUNCH_RADIUS: f32 = 56.;
const PINBALL_NUDGE_AT: [f32; 2] = [324., 1238.];
const PINBALL_NUDGE_HALF: [f32; 2] = [60., 42.];
/// Draw ids, far above any a game uses.
const DRAW_ID: u32 = 0x7f00_0000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PadLayout {
    /// Default single-action pad with engine-drawn circles (F-141).
    Classic,
    /// Two-button arcade pad (`J` Action, `K` Secondary, `P` Pause) rendered by the game itself.
    Dual,
    /// Multi-touch portrait pinball pad (Left/Right Flippers, Plunger Launch, Nudge, Pause).
    Pinball,
}

#[derive(Clone, Copy, Debug)]
enum Role {
    Stick {
        origin: [f32; 2],
        at: [f32; 2],
        anchored: bool,
        last_dir: Option<usize>,
    },
    Button(usize),
}

/// Touch contacts turned into held keys, and drawn as a stick and two buttons.
#[derive(Clone, Debug)]
pub struct TouchPad {
    viewport: [u32; 2],
    screen: game::ScreenSetup,
    layout: PadLayout,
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
            layout: PadLayout::Classic,
            contacts: Vec::new(),
            sent: [false; KEYS.len()],
            shown: false,
        }
    }

    /// A two-button arcade touch pad (left 4-way stick, right Action `J` + Secondary `K`, top Pause `P`)
    /// whose visuals are drawn by the game via `Game::draw_on`.
    pub fn dual(viewport: [u32; 2]) -> Self {
        Self {
            layout: PadLayout::Dual,
            ..Self::new(viewport)
        }
    }

    /// A multi-touch portrait pinball touch pad (Left/Right Flippers, Plunger Launch, Nudge, Pause)
    /// whose visuals are drawn by the game via `Game::draw_on`.
    pub fn pinball(viewport: [u32; 2]) -> Self {
        Self {
            layout: PadLayout::Pinball,
            ..Self::new(viewport)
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
                let [w, _h] = self.size();
                let middle = w / 2.;
                let role = match self.layout {
                    PadLayout::Classic => {
                        if (at[0] - middle).abs() < START_ZONE[0] && at[1] < START_ZONE[1] {
                            Role::Button(START)
                        } else if at[0] < middle {
                            if has_stick {
                                return;
                            }
                            Role::Stick {
                                origin: at,
                                at,
                                anchored: false,
                                last_dir: None,
                            }
                        } else {
                            Role::Button(ACTION)
                        }
                    }
                    PadLayout::Dual => {
                        let view = self.screen.place(self.viewport).view;
                        let right_x = view.right as f32 - DUAL_RIGHT_OFFSET_X;
                        let pause_dist = (at[0] - right_x).hypot(at[1] - DUAL_PAUSE_Y);
                        let charge_dist = (at[0] - right_x).hypot(at[1] - DUAL_CHARGE_Y);
                        let on_hud_pause = (at[0] - middle).abs() < DUAL_HUD_PAUSE_ZONE[0]
                            && at[1] < DUAL_HUD_PAUSE_ZONE[1];
                        if pause_dist <= DUAL_PAUSE_RADIUS || on_hud_pause {
                            Role::Button(PAUSE)
                        } else if at[0] < middle {
                            if has_stick {
                                return;
                            }
                            // Hybrid forgiving D-Pad: tapping anywhere on or around the 4 D-pad arms
                            // anchors the origin at the D-pad center so the arrow triggers immediately
                            // in crisp 90° cardinal wedges; touching elsewhere starts a floating stick.
                            let dpad_cx = view.left as f32 + DUAL_DPAD_OFFSET_X;
                            let dpad_cy = DUAL_DPAD_Y;
                            let dpad_dist = (at[0] - dpad_cx).hypot(at[1] - dpad_cy);
                            let anchored =
                                (DUAL_DPAD_TAP_INNER..=DUAL_DPAD_TAP_OUTER).contains(&dpad_dist);
                            let origin = if anchored { [dpad_cx, dpad_cy] } else { at };
                            let last_dir = if anchored {
                                dual_cardinal_dir(origin, at, true, None)
                            } else {
                                None
                            };
                            Role::Stick {
                                origin,
                                at,
                                anchored,
                                last_dir,
                            }
                        } else if charge_dist <= DUAL_CHARGE_RADIUS {
                            Role::Button(SECONDARY)
                        } else {
                            Role::Button(ACTION)
                        }
                    }
                    PadLayout::Pinball => Role::Button(pinball_key(at, middle)),
                };
                self.contacts.push((id, role));
            }
            (TouchPhase::Start | TouchPhase::Move, Some(i)) => {
                if self.layout == PadLayout::Pinball {
                    // A thumb slides across the flippers, so a finger takes the role of the zone it is in now, and
                    // letting a held Launch or Nudge slide away releases it.
                    let middle = self.size()[0] / 2.;
                    self.contacts[i].1 = Role::Button(pinball_key(at, middle));
                }
                if let Role::Stick {
                    origin,
                    at: held,
                    anchored,
                    last_dir,
                } = &mut self.contacts[i].1
                {
                    *held = at;
                    if self.layout == PadLayout::Dual {
                        *last_dir = dual_cardinal_dir(*origin, at, *anchored, *last_dir);
                    }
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
    /// `Dual` and `Pinball` pads leave rendering to the game's own `Game::draw_on` so custom art
    /// isn't covered by gray circles.
    pub fn draw(&self, out: &mut DrawList) {
        if !self.shown || self.layout != PadLayout::Classic {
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
            Role::Stick { origin, at, .. } => Some((*origin, *at)),
            Role::Button(_) => None,
        })
    }

    fn held(&self) -> [bool; KEYS.len()] {
        let mut held = [false; KEYS.len()];
        for (_, role) in &self.contacts {
            match role {
                Role::Button(key) => held[*key] = true,
                Role::Stick {
                    origin,
                    at,
                    anchored,
                    last_dir,
                } => match self.layout {
                    PadLayout::Classic => {
                        let [dx, dy] = [at[0] - origin[0], at[1] - origin[1]];
                        held[LEFT] |= dx < -DEAD_X;
                        held[RIGHT] |= dx > DEAD_X;
                        held[UP] |= dy < -DEAD_Y;
                        held[DOWN] |= dy > DEAD_Y;
                    }
                    PadLayout::Dual => {
                        if let Some(dir) = dual_cardinal_dir(*origin, *at, *anchored, *last_dir) {
                            held[dir] = true;
                        }
                    }
                    PadLayout::Pinball => {}
                },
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

/// Snaps a `DualControls` stick vector to ONE crisp cardinal direction (`LEFT`/`RIGHT`/`UP`/`DOWN`)
/// with axis hysteresis so minor thumb drift never causes accidental diagonal or 90° turns.
/// The key a `Pinball` touch at `at` (virtual screen units) presses: Pause, Launch and Nudge win over the flipper halves.
fn pinball_key(at: [f32; 2], middle: f32) -> usize {
    if (at[0] - PINBALL_PAUSE_AT[0]).hypot(at[1] - PINBALL_PAUSE_AT[1]) <= PINBALL_PAUSE_RADIUS {
        PAUSE
    } else if (at[0] - PINBALL_LAUNCH_AT[0]).hypot(at[1] - PINBALL_LAUNCH_AT[1])
        <= PINBALL_LAUNCH_RADIUS
    {
        START
    } else if (at[0] - PINBALL_NUDGE_AT[0]).abs() <= PINBALL_NUDGE_HALF[0]
        && (at[1] - PINBALL_NUDGE_AT[1]).abs() <= PINBALL_NUDGE_HALF[1]
    {
        UP
    } else if at[0] < middle {
        ACTION
    } else {
        SECONDARY
    }
}

fn dual_cardinal_dir(
    origin: [f32; 2],
    at: [f32; 2],
    anchored: bool,
    prev: Option<usize>,
) -> Option<usize> {
    let dx = at[0] - origin[0];
    let dy = at[1] - origin[1];
    let dead = if anchored { DUAL_DPAD_DEAD } else { DUAL_DEAD };
    if dx.hypot(dy) < dead {
        return None;
    }
    let ax = dx.abs();
    let ay = dy.abs();
    let horiz = match prev {
        Some(LEFT | RIGHT) => ax * DUAL_AXIS_HYSTERESIS >= ay,
        Some(UP | DOWN) => ax > ay * DUAL_AXIS_HYSTERESIS,
        _ => ax >= ay,
    };
    if horiz {
        Some(if dx < 0. { LEFT } else { RIGHT })
    } else {
        Some(if dy < 0. { UP } else { DOWN })
    }
}

fn screen_pos(at: [f32; 2]) -> WorldPos {
    let [x, y] = at.map(|v| Fx::from_int(v.round() as i32));
    WorldPos::from_units(x, y)
}
