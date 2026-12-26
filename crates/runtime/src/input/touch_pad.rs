//! On-screen touch controls for phones and tablets (F-141).
//!
//! A finger that lands on the left half of the virtual screen becomes a floating stick centred where it landed;
//! one that lands at the top middle holds Start (most HUDs keep that spot free), and one anywhere else on the right
//! half holds Action.
//! The controls press player one's default keys, so games, bindings and replays see ordinary key presses.
//!
//! Where each control is comes from [`TouchControls`], with the player's [`TouchLayout`] applied. Once a player has
//! changed anything, a finger on a control's own spot gets that control, wherever it is.

use fixed::{Fx, Vec2Fx, WorldPos};
use game::platform::TouchMode;
use game::touch_controls::{TouchControl, TouchControls, TouchLayout, TouchSpot, controls_view};
use game::{Color, DrawItem, DrawList, FillShape, Rgba, Screen, ScreenView, Space};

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
/// How near the anchored D-pad's centre a finger must land to press an arrow at once.
const DUAL_DPAD_TAP_INNER: f32 = 10.;
/// Secondary top-center Pause tap fallback on the HUD console bar.
const DUAL_HUD_PAUSE_ZONE: [f32; 2] = [140., 76.];
/// The drawn radii of the stick's base, its knob, Action and Start, at size 100.
const RADII: [i32; 4] = [80, 34, 60, 24];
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
    adjusted: TouchLayout,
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
            adjusted: TouchLayout::default(),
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
                let Some(role) = self.role_at(at) else {
                    return;
                };
                self.contacts.push((id, role));
            }
            (TouchPhase::Start | TouchPhase::Move, Some(i)) => {
                if self.layout == PadLayout::Pinball {
                    // A thumb slides across the flippers, so a finger takes the role of the zone it is in now, and
                    // letting a held Launch or Nudge slide away releases it.
                    self.contacts[i].1 = Role::Button(self.pinball_key(at));
                }
                let size = self.stick_scale();
                if let Role::Stick {
                    origin,
                    at: held,
                    anchored,
                    last_dir,
                } = &mut self.contacts[i].1
                {
                    *held = at;
                    if self.layout == PadLayout::Dual {
                        *last_dir = dual_cardinal_dir(*origin, at, *anchored, *last_dir, size);
                    }
                }
            }
            (TouchPhase::End | TouchPhase::Cancel, Some(i)) => {
                self.contacts.remove(i);
            }
            _ => {}
        }
    }

    /// The layout the player chose. Fingers that are down keep the control they landed on.
    pub fn adjust(&mut self, layout: TouchLayout) {
        self.adjusted = layout;
    }

    /// Where the controls are now.
    pub fn controls(&self) -> TouchControls {
        let size = self.screen.screen.size;
        TouchControls::resolve(self.mode(), size, self.view(), &self.adjusted)
    }

    fn mode(&self) -> TouchMode {
        match self.layout {
            PadLayout::Classic => TouchMode::Controls,
            PadLayout::Dual => TouchMode::DualControls,
            PadLayout::Pinball => TouchMode::Pinball,
        }
    }

    /// Drawable pixel `px` is on one of the controls.
    pub(super) fn is_on_control(&self, px: [f32; 2]) -> bool {
        let at = self.to_screen(px);
        let controls = self.controls();
        let mut spots = TouchControl::ALL.iter().filter_map(|c| controls.spot(*c));
        spots.any(|spot| covers(spot, at))
    }

    pub(super) fn screen(&self) -> Screen {
        self.screen.screen
    }

    /// What the drawable shows of the screen, as far down as the controls go.
    pub(super) fn view(&self) -> ScreenView {
        let window = self.screen.window(self.viewport, None);
        controls_view(self.mode(), self.screen.screen, &window)
    }

    /// Whether finger `id` holds the button that opens the adjusting screen: Start, or Pause where there is one.
    pub(super) fn opens_adjusting(&self, id: ContactId) -> bool {
        let key = match self.layout {
            PadLayout::Classic => START,
            PadLayout::Dual | PadLayout::Pinball => PAUSE,
        };
        let held = |(finger, role): &(ContactId, Role)| {
            *finger == id && matches!(role, Role::Button(k) if *k == key)
        };
        self.contacts.iter().any(held)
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
        let controls = self.controls();
        let spot = |control| controls.spot(control).unwrap_or(NOWHERE);
        let [stick, action, start] = [
            TouchControl::Stick,
            TouchControl::Action,
            TouchControl::Start,
        ]
        .map(spot);
        let (origin, knob) = match self.stick() {
            Some((origin, at)) => {
                let d = [at[0] - origin[0], at[1] - origin[1]];
                let reach = KNOB_REACH * self.stick_scale();
                let scale = reach / d[0].hypot(d[1]).max(reach);
                (origin, [origin[0] + d[0] * scale, origin[1] + d[1] * scale])
            }
            None => (float(stick.at), float(stick.at)),
        };
        let button = |on: bool| if on { Color::Gray } else { Color::Dim };
        let [base, knob_radius, action_radius, start_radius] = RADII;
        let items = [
            (origin, stick.scaled(base), Color::Dim),
            (knob, stick.scaled(knob_radius), Color::Gray),
            (
                float(action.at),
                action.scaled(action_radius),
                button(held[ACTION]),
            ),
            (
                self.start_at(start),
                start.scaled(start_radius),
                button(held[START]),
            ),
        ];
        for (n, (at, radius, color)) in (0..).zip(items) {
            let (center, radius) = (screen_pos(at), Fx::from_int(radius));
            let item = match controls.opacity {
                100 => DrawItem::Circle {
                    center,
                    radius,
                    color,
                },
                opacity => faded(center, radius, color, opacity),
            };
            out.push_in(Space::Screen, DRAW_ID + n, true, item);
        }
    }

    /// What a finger landing at `at` (virtual screen units) gets, or `None` for a second finger on the stick.
    fn role_at(&self, at: [f32; 2]) -> Option<Role> {
        if self.layout == PadLayout::Pinball {
            return Some(Role::Button(self.pinball_key(at)));
        }
        let controls = self.controls();
        let on = |control| controls.spot(control).is_some_and(|spot| covers(spot, at));
        let middle = self.size()[0] / 2.;
        let hud = self.layout == PadLayout::Dual
            && (at[0] - middle).abs() < DUAL_HUD_PAUSE_ZONE[0]
            && at[1] < DUAL_HUD_PAUSE_ZONE[1];
        let start = controls.spot(TouchControl::Start);
        if start.is_some_and(|spot| on_start(spot, self.start_at(spot), at)) {
            return Some(Role::Button(START));
        }
        if on(TouchControl::Pause) {
            return Some(Role::Button(PAUSE));
        }
        // A changed control may be anywhere, so its own spot comes before the halves. The default layout keeps to the
        // halves alone, which matter on screens so small that the spots cross the middle.
        let changed = !self.adjusted.is_default();
        if changed && on(TouchControl::Action) {
            return Some(Role::Button(ACTION));
        }
        if changed && on(TouchControl::Secondary) {
            return Some(Role::Button(SECONDARY));
        }
        let stick = controls.spot(TouchControl::Stick)?;
        let on_stick = changed && covers(stick, at);
        if hud && !on_stick {
            return Some(Role::Button(PAUSE));
        }
        let stick_is_left = (stick.at[0] as f32) < middle || !changed;
        if on_stick || (at[0] < middle) == stick_is_left {
            return self.stick().is_none().then(|| self.new_stick(stick, at));
        }
        let button = match on(TouchControl::Secondary) {
            true => SECONDARY,
            false => ACTION,
        };
        Some(Role::Button(button))
    }

    /// The stick a finger landing at `at` holds. In `DualControls`, tapping anywhere on or around the 4 D-pad arms
    /// anchors the origin at the D-pad centre so the arrow triggers immediately in crisp 90° cardinal wedges; touching
    /// elsewhere starts a floating stick.
    fn new_stick(&self, spot: TouchSpot, at: [f32; 2]) -> Role {
        let size = self.stick_scale();
        let [x, y] = float(spot.at);
        let away = (at[0] - x).hypot(at[1] - y);
        let ring = DUAL_DPAD_TAP_INNER * size..=spot.half[0] as f32;
        if self.layout == PadLayout::Dual && ring.contains(&away) {
            let origin = [x, y];
            return Role::Stick {
                origin,
                at,
                anchored: true,
                last_dir: dual_cardinal_dir(origin, at, true, None, size),
            };
        }
        Role::Stick {
            origin: at,
            at,
            anchored: false,
            last_dir: None,
        }
    }

    /// The key a `Pinball` touch at `at` (virtual screen units) presses: Pause, Launch and Nudge win over the flipper
    /// halves, which stay where they are in every layout.
    fn pinball_key(&self, at: [f32; 2]) -> usize {
        let controls = self.controls();
        let zones = [
            (TouchControl::Pause, PAUSE),
            (TouchControl::Launch, START),
            (TouchControl::Nudge, UP),
        ];
        let on = |control| controls.spot(control).is_some_and(|spot| covers(spot, at));
        match zones.into_iter().find(|(control, _)| on(*control)) {
            Some((_, key)) => key,
            None if at[0] < self.size()[0] / 2. => ACTION,
            None => SECONDARY,
        }
    }

    /// The centre of Start. While it has not moved it is the exact middle of the screen, which a [`TouchSpot`] rounds
    /// to a whole pixel on an odd width.
    fn start_at(&self, spot: TouchSpot) -> [f32; 2] {
        let [x, y] = float(spot.at);
        match self.adjusted.change(TouchControl::Start).shift {
            [0, 0] => [self.size()[0] / 2., y],
            _ => [x, y],
        }
    }

    /// The stick's size as a factor: its dead zones and reach grow with it.
    fn stick_scale(&self) -> f32 {
        f32::from(self.adjusted.change(TouchControl::Stick).size) / 100.
    }

    fn stick(&self) -> Option<([f32; 2], [f32; 2])> {
        self.contacts.iter().find_map(|(_, role)| match role {
            Role::Stick { origin, at, .. } => Some((*origin, *at)),
            Role::Button(_) => None,
        })
    }

    fn held(&self) -> [bool; KEYS.len()] {
        let mut held = [false; KEYS.len()];
        let size = self.stick_scale();
        let [dead_x, dead_y] = [DEAD_X * size, DEAD_Y * size];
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
                        held[LEFT] |= dx < -dead_x;
                        held[RIGHT] |= dx > dead_x;
                        held[UP] |= dy < -dead_y;
                        held[DOWN] |= dy > dead_y;
                    }
                    PadLayout::Dual => {
                        let dir = dual_cardinal_dir(*origin, *at, *anchored, *last_dir, size);
                        if let Some(dir) = dir {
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

    /// Maps touches through `setup`'s frame onto its screen from now on (E5 rule 7).
    pub fn set_screen(&mut self, setup: game::ScreenSetup) {
        self.screen = setup;
    }

    /// Drawable pixels to virtual screen units. Points in the bars land outside the screen.
    pub(super) fn to_screen(&self, px: [f32; 2]) -> [f32; 2] {
        let [left, top, width, height] = self.screen.place(self.viewport).rect.map(|n| n as f32);
        let [fw, fh] = self.screen.screen.size.map(f32::from);
        if width <= 0. || height <= 0. {
            return [0., 0.];
        }
        [(px[0] - left) * fw / width, (px[1] - top) * fh / height]
    }
}

/// What a control a mode does not have resolves to; the classic pad has all three it draws.
const NOWHERE: TouchSpot = TouchSpot {
    at: [0; 2],
    half: [0; 2],
    size: 0,
};

fn float(at: [i32; 2]) -> [f32; 2] {
    at.map(|v| v as f32)
}

/// `at` is on `spot`: in its circle, or in its box when its two reaches differ.
fn covers(spot: TouchSpot, at: [f32; 2]) -> bool {
    let ([x, y], [half_x, half_y]) = (float(spot.at), float(spot.half));
    let (dx, dy) = ((at[0] - x).abs(), (at[1] - y).abs());
    match spot.half[0] == spot.half[1] {
        true => dx.hypot(dy) <= half_x,
        false => dx <= half_x && dy <= half_y,
    }
}

/// `at` is in the Start zone at `[x, y]`. One that reaches the top of the screen goes on above it, into the bar there.
fn on_start(spot: TouchSpot, [x, y]: [f32; 2], at: [f32; 2]) -> bool {
    let [half_x, half_y] = float(spot.half);
    let above = y - half_y;
    (at[0] - x).abs() < half_x && at[1] < y + half_y && (above <= 0. || at[1] > above)
}

/// A circle in `color` at `opacity` percent.
fn faded(center: WorldPos, radius: Fx, color: Color, opacity: u8) -> DrawItem {
    let Rgba { r, g, b, a } = color.rgba();
    let a = (u16::from(a) * u16::from(opacity) / 100) as u8;
    DrawItem::Fill {
        center,
        half: Vec2Fx::new(radius, radius),
        shape: FillShape::Ellipse,
        color: Rgba { r, g, b, a },
        layer: 0,
    }
}

/// Snaps a `DualControls` stick vector to ONE crisp cardinal direction (`LEFT`/`RIGHT`/`UP`/`DOWN`)
/// with axis hysteresis so minor thumb drift never causes accidental diagonal or 90° turns. `size` scales the dead zone.
fn dual_cardinal_dir(
    origin: [f32; 2],
    at: [f32; 2],
    anchored: bool,
    prev: Option<usize>,
    size: f32,
) -> Option<usize> {
    let dx = at[0] - origin[0];
    let dy = at[1] - origin[1];
    let dead = if anchored { DUAL_DPAD_DEAD } else { DUAL_DEAD };
    if dx.hypot(dy) < dead * size {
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
