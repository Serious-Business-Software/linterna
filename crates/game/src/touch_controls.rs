//! Where the on-screen touch controls are, and how a player moved, resized, faded and swapped them (TC-1). Each mode's
//! default spots are kept here, and hosts, the adjusting screen and games that draw their own buttons all work the
//! adjusted ones out with [`TouchControls::resolve`]. None of it is state: a touch becomes an ordinary key press, so a
//! layout never reaches a tick, a recording or a hash.

use crate::platform::TouchMode;
use crate::{Screen, ScreenView, TickCtx, WindowView};

/// The event kind a request for the adjusting screen travels as ([`TickCtx::adjust_touch_controls`]).
pub const ADJUST_TOUCH: &str = "adjust_touch";

/// A control a finger can press. Which ones a game has depends on its [`TouchMode`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum TouchControl {
    /// The stick (`Controls`) or the 4-way pad (`DualControls`): A, D, W and S.
    Stick,
    /// J.
    Action,
    /// K, in `DualControls`.
    Secondary,
    /// Space, in `Controls`.
    Start,
    /// P, in `DualControls` and `Pinball`.
    Pause,
    /// Space, in `Pinball`: the plunger.
    Launch,
    /// W, in `Pinball`.
    Nudge,
}

impl TouchControl {
    pub const ALL: [TouchControl; 7] = [
        TouchControl::Stick,
        TouchControl::Action,
        TouchControl::Secondary,
        TouchControl::Start,
        TouchControl::Pause,
        TouchControl::Launch,
        TouchControl::Nudge,
    ];

    /// The name a saved layout keeps it under.
    pub const fn key(self) -> &'static str {
        match self {
            TouchControl::Stick => "stick",
            TouchControl::Action => "action",
            TouchControl::Secondary => "secondary",
            TouchControl::Start => "start",
            TouchControl::Pause => "pause",
            TouchControl::Launch => "launch",
            TouchControl::Nudge => "nudge",
        }
    }
}

/// How a player changed one control: how far it moved from its default spot in virtual pixels (before any swap), and
/// its size in percent.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TouchChange {
    pub shift: [i16; 2],
    pub size: u16,
}

impl Default for TouchChange {
    fn default() -> TouchChange {
        TouchChange {
            shift: [0; 2],
            size: 100,
        }
    }
}

/// What a player changed about the touch controls. The default changes nothing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TouchLayout {
    changes: [TouchChange; TouchControl::ALL.len()],
    opacity: u8,
    /// The controls are mirrored left to right, for left-handed play.
    pub swapped: bool,
}

impl Default for TouchLayout {
    fn default() -> TouchLayout {
        TouchLayout {
            changes: [TouchChange::default(); TouchControl::ALL.len()],
            opacity: 100,
            swapped: false,
        }
    }
}

impl TouchLayout {
    /// The smallest and largest size of a control, in percent.
    pub const SIZES: [u16; 2] = [50, 200];
    /// The faintest and strongest the controls are drawn, in percent.
    pub const OPACITIES: [u8; 2] = [20, 100];

    pub fn is_default(&self) -> bool {
        *self == TouchLayout::default()
    }

    pub fn change(&self, control: TouchControl) -> TouchChange {
        self.changes[control as usize]
    }

    /// Sets how `control` differs from its default, its size kept within [`TouchLayout::SIZES`].
    pub fn set_change(&mut self, control: TouchControl, change: TouchChange) {
        let [least, most] = Self::SIZES;
        self.changes[control as usize] = TouchChange {
            size: change.size.clamp(least, most),
            ..change
        };
    }

    /// How strongly the controls are drawn, in percent.
    pub fn opacity(&self) -> u8 {
        self.opacity
    }

    /// Sets the opacity, kept within [`TouchLayout::OPACITIES`].
    pub fn set_opacity(&mut self, percent: u8) {
        let [least, most] = Self::OPACITIES;
        self.opacity = percent.clamp(least, most);
    }
}

/// One control on the screen, in [`Space::Screen`](crate::Space::Screen) pixels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TouchSpot {
    /// Its centre.
    pub at: [i32; 2],
    /// How far its touch area reaches from the centre on each axis: a circle when both are the same (a button), else
    /// a box.
    pub half: [i32; 2],
    /// Its size in percent, to scale the game's art by.
    pub size: u16,
}

impl TouchSpot {
    /// `length` at this control's size.
    pub fn scaled(&self, length: i32) -> i32 {
        length * i32::from(self.size) / 100
    }
}

/// The touch controls of a game as they are now: what [`DrawCtx::touch_controls`](crate::progress::DrawCtx) gives.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TouchControls {
    spots: [Option<TouchSpot>; TouchControl::ALL.len()],
    /// How strongly to draw them, in percent.
    pub opacity: u8,
    /// They are mirrored for left-handed play.
    pub swapped: bool,
}

/// The least distance, in virtual pixels, from a moved control's centre to the edge of what the screen shows.
const MARGIN: i32 = 40;

/// The view that `mode`'s controls are placed in, for [`TouchControls::resolve`]: what the window shows. The stick and
/// Action of `Controls` follow the bottom of the window's safe part where that is lower than `screen`'s frame, as with
/// a landscape game in an upright window, so for that mode the view ends there and at the frame's edge elsewhere. A
/// side of the frame that the device covers, as the camera strip of a closed iPhone Duo does, is left out too.
pub fn controls_view(mode: TouchMode, screen: Screen, window: &WindowView) -> ScreenView {
    match mode {
        TouchMode::Controls => ScreenView {
            left: match window.safe.left {
                covered @ 1.. => covered,
                _ => window.shown.left,
            },
            right: match window.safe.right {
                end if end < i32::from(screen.size[0]) => end,
                _ => window.shown.right,
            },
            bottom: window.safe.bottom.max(i32::from(screen.size[1])),
            ..window.shown
        },
        _ => window.shown,
    }
}

/// The left and right ends of the part of a frame `width` wide that `view` has.
fn sides(width: i32, view: ScreenView) -> [i32; 2] {
    [view.left.max(0), view.right.min(width)]
}

/// `control`'s centre and reach before any change, for a mode that has it on a screen of `size` showing `view`.
fn default_spot(
    mode: TouchMode,
    control: TouchControl,
    [w, h]: [i32; 2],
    view: ScreenView,
) -> Option<([i32; 2], [i32; 2])> {
    use TouchControl as C;
    let low = h.max(view.bottom);
    let [left, right] = sides(w, view);
    let spot = match (mode, control) {
        (TouchMode::Controls, C::Stick) => ([left + 180, low - 160], [80; 2]),
        (TouchMode::Controls, C::Action) => ([right - 120, low - 120], [60; 2]),
        (TouchMode::Controls, C::Start) => ([w / 2, 40], [90, 70]),
        (TouchMode::DualControls, C::Stick) => ([view.left + 90, 544], [148; 2]),
        (TouchMode::DualControls, C::Action) => ([view.right - 88, 610], [82; 2]),
        (TouchMode::DualControls, C::Secondary) => ([view.right - 88, 446], [82; 2]),
        (TouchMode::DualControls, C::Pause) => ([view.right - 88, 124], [82; 2]),
        (TouchMode::Pinball, C::Pause) => ([668, 146], [50; 2]),
        (TouchMode::Pinball, C::Launch) => ([646, 1212], [56; 2]),
        (TouchMode::Pinball, C::Nudge) => ([324, 1238], [60, 42]),
        _ => return None,
    };
    Some(spot)
}

/// The sum of a point's x and its mirror image's: what a swap mirrors the controls about.
fn mirror(mode: TouchMode, control: TouchControl, size: [i32; 2], view: ScreenView) -> i32 {
    match mode {
        // These sit at the edges of what the screen shows, not of the frame.
        TouchMode::DualControls => view.left + view.right,
        TouchMode::Controls if control != TouchControl::Start => {
            let [left, right] = sides(size[0], view);
            left + right
        }
        _ => size[0],
    }
}

/// `at` kept [`MARGIN`] inside `view`.
fn kept_inside(at: [i32; 2], view: ScreenView) -> [i32; 2] {
    let keep = |v: i32, low: i32, high: i32| match low + MARGIN <= high - MARGIN {
        true => v.clamp(low + MARGIN, high - MARGIN),
        false => low + (high - low) / 2,
    };
    [
        keep(at[0], view.left, view.right),
        keep(at[1], view.top, view.bottom),
    ]
}

impl TouchControls {
    /// The controls of `mode` with `layout`, on a screen of `size` (`Game::SCREEN.size`) that shows `view`
    /// ([`Screen::frame_view`](crate::Screen::frame_view) when it shows the frame exactly, [`controls_view`] in a
    /// window). A control the player moved
    /// stays inside the view, so a layout saved on another screen leaves none out of reach.
    pub fn resolve(
        mode: TouchMode,
        size: [u16; 2],
        view: ScreenView,
        layout: &TouchLayout,
    ) -> TouchControls {
        let size = size.map(i32::from);
        let spots = TouchControl::ALL.map(|control| {
            let (home, half) = default_spot(mode, control, size, view)?;
            let change = layout.change(control);
            let [dx, dy] = change.shift.map(i32::from);
            let mut at = [home[0] + dx, home[1] + dy];
            if layout.swapped {
                at[0] = mirror(mode, control, size, view) - at[0];
            }
            if change.shift != [0; 2] {
                at = kept_inside(at, view);
            }
            let spot = TouchSpot {
                at,
                half,
                size: change.size,
            };
            Some(TouchSpot {
                half: half.map(|v| spot.scaled(v)),
                ..spot
            })
        });
        TouchControls {
            spots,
            opacity: layout.opacity,
            swapped: layout.swapped,
        }
    }

    /// Where `control` is, or `None` when the game's touch mode does not have it.
    pub fn spot(&self, control: TouchControl) -> Option<TouchSpot> {
        self.spots[control as usize]
    }
}

impl TouchLayout {
    /// Moves `control` so that [`TouchControls::resolve`] with the same screen puts it at `to`, or as near as it can
    /// be. Nothing for a control `mode` does not have.
    pub fn move_to(
        &mut self,
        mode: TouchMode,
        size: [u16; 2],
        view: ScreenView,
        control: TouchControl,
        to: [i32; 2],
    ) {
        let size = size.map(i32::from);
        let Some((home, _)) = default_spot(mode, control, size, view) else {
            return;
        };
        let mut to = kept_inside(to, view);
        if self.swapped {
            to[0] = mirror(mode, control, size, view) - to[0];
        }
        let shift = |axis: usize| {
            let by = to[axis] - home[axis];
            by.clamp(i32::from(i16::MIN), i32::from(i16::MAX)) as i16
        };
        let change = TouchChange {
            shift: [shift(0), shift(1)],
            ..self.change(control)
        };
        self.set_change(control, change);
    }
}

impl TickCtx {
    /// Asks the host to open the screen where the player adjusts the touch controls, for a button in the game's own
    /// settings. It is output, like a rumble, and never state. Nothing opens without touch controls on the screen, in a
    /// replay, headless, or when [`Game::TOUCH_ADJUST`](crate::Game::TOUCH_ADJUST) is false.
    pub fn adjust_touch_controls(&mut self) {
        self.emit(ADJUST_TOUCH, 0, 0);
    }
}
