//! The screen a player adjusts the touch controls on (TC-5): every control as a disc to drag, and a panel of buttons.
//! It is plain code over virtual screen positions. A host gives it fingers, draws it over the game and takes the layout
//! when it is done; nothing in it reaches a tick.

use game::platform::TouchMode;
use game::touch_controls::{TouchControl, TouchControls, TouchLayout};
use game::{Screen, ScreenView};

use super::{ContactId, TouchPhase};

mod draw;

/// How far the panel reaches to each side, on a screen that is wide enough.
const PANEL_HALF: i32 = 300;
const ROWS: i32 = 4;
/// How much one press changes a size or the opacity, in percent.
const STEP: u16 = 10;
/// How far a finger moves before a control follows it, so a tap only selects.
const SLOP: i32 = 6;

/// The panel's buttons with their column (`None` for the whole width) and row. Row 0 is the title.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Button {
    Smaller,
    Bigger,
    Swap,
    Fainter,
    Clearer,
    Reset,
    Done,
}

const BUTTONS: [(Button, Option<i32>, i32); 7] = [
    (Button::Smaller, Some(0), 1),
    (Button::Bigger, Some(1), 1),
    (Button::Swap, Some(2), 1),
    (Button::Fainter, Some(0), 2),
    (Button::Clearer, Some(1), 2),
    (Button::Reset, Some(2), 2),
    (Button::Done, None, 3),
];

/// What the finger the screen follows is doing.
#[derive(Clone, Copy, Debug)]
enum Held {
    /// Dragging a control, from where the finger landed, with the centre this far from the finger.
    Control(TouchControl, [i32; 2], [i32; 2], bool),
    /// Dragging the panel by its title, with its centre this far from the finger.
    Panel([i32; 2]),
    /// On a button, and still over it.
    Button(Button, bool),
}

/// The adjusting screen.
#[derive(Clone, Debug)]
pub struct TouchEditor {
    mode: TouchMode,
    layout: TouchLayout,
    screen: Screen,
    view: ScreenView,
    selected: TouchControl,
    /// The panel's centre once it was dragged; before that it is in the middle of the view.
    panel: Option<[i32; 2]>,
    held: Option<(ContactId, Held)>,
    done: bool,
}

/// A box by its centre and reach.
type Area = ([i32; 2], [i32; 2]);

fn inside(at: [i32; 2], (center, half): Area) -> bool {
    (0..2).all(|i| (at[i] - center[i]).abs() <= half[i])
}

impl TouchEditor {
    /// The screen for `mode`'s controls as `layout` has them, on `screen` showing `view`.
    pub fn new(mode: TouchMode, layout: TouchLayout, screen: Screen, view: ScreenView) -> Self {
        let mut editor = Self {
            mode,
            layout,
            screen,
            view,
            selected: TouchControl::Stick,
            panel: None,
            held: None,
            done: false,
        };
        let controls = editor.controls();
        let mut all = TouchControl::ALL.into_iter();
        if let Some(first) = all.find(|c| controls.spot(*c).is_some()) {
            editor.selected = first;
        }
        editor
    }

    /// The view changed, for example because the phone turned.
    pub fn set_view(&mut self, view: ScreenView) {
        self.view = view;
    }

    pub(super) fn view(&self) -> ScreenView {
        self.view
    }

    pub fn layout(&self) -> &TouchLayout {
        &self.layout
    }

    /// The player pressed Done.
    pub fn is_done(&self) -> bool {
        self.done
    }

    fn controls(&self) -> TouchControls {
        TouchControls::resolve(self.mode, self.screen.size, self.view, &self.layout)
    }

    /// One touch at `at`, in virtual screen pixels. The screen follows one finger at a time.
    pub fn contact(&mut self, id: ContactId, phase: TouchPhase, at: [f32; 2]) {
        let at = at.map(|v| v.round() as i32);
        match (phase, self.held) {
            (TouchPhase::Start, None) => self.held = self.land(at).map(|held| (id, held)),
            (TouchPhase::Start | TouchPhase::Move, Some((by, held))) if by == id => {
                self.held = Some((id, self.drag(held, at)));
            }
            (TouchPhase::End, Some((by, held))) if by == id => {
                self.held = None;
                if let Held::Button(button, true) = self.drag(held, at) {
                    self.press(button);
                }
            }
            (TouchPhase::Cancel, Some((by, _))) if by == id => self.held = None,
            _ => {}
        }
    }

    fn land(&mut self, at: [i32; 2]) -> Option<Held> {
        let panel = self.panel_area();
        if inside(at, panel) {
            let on = |(button, column, row)| inside(at, self.cell(column, row)).then_some(button);
            return Some(match BUTTONS.into_iter().find_map(on) {
                Some(button) => Held::Button(button, true),
                None => Held::Panel([panel.0[0] - at[0], panel.0[1] - at[1]]),
            });
        }
        let controls = self.controls();
        let least = self.row() / 2;
        let near = |control: TouchControl| {
            let spot = controls.spot(control)?;
            let reach = spot.half.map(|v| v.max(least));
            let [dx, dy] = [spot.at[0] - at[0], spot.at[1] - at[1]];
            inside(at, (spot.at, reach)).then_some((dx * dx + dy * dy, control, [dx, dy]))
        };
        let (_, control, grab) = TouchControl::ALL.into_iter().filter_map(near).min()?;
        self.selected = control;
        Some(Held::Control(control, at, grab, false))
    }

    fn drag(&mut self, held: Held, at: [i32; 2]) -> Held {
        match held {
            Held::Control(control, from, grab, moving) => {
                let moving = moving || (0..2).any(|i| (at[i] - from[i]).abs() > SLOP);
                if moving {
                    let to = [at[0] + grab[0], at[1] + grab[1]];
                    let (mode, size) = (self.mode, self.screen.size);
                    self.layout.move_to(mode, size, self.view, control, to);
                }
                Held::Control(control, from, grab, moving)
            }
            Held::Panel(grab) => {
                self.panel = Some([at[0] + grab[0], at[1] + grab[1]]);
                Held::Panel(grab)
            }
            Held::Button(button, _) => {
                let area = BUTTONS.into_iter().find(|(b, ..)| *b == button);
                let over = area.is_some_and(|(_, col, row)| inside(at, self.cell(col, row)));
                Held::Button(button, over)
            }
        }
    }

    fn press(&mut self, button: Button) {
        let mut change = self.layout.change(self.selected);
        let opacity = self.layout.opacity();
        match button {
            Button::Smaller => change.size = change.size.saturating_sub(STEP),
            Button::Bigger => change.size += STEP,
            Button::Fainter => self.layout.set_opacity(opacity.saturating_sub(STEP as u8)),
            Button::Clearer => self.layout.set_opacity(opacity + STEP as u8),
            Button::Swap => self.layout.swapped = !self.layout.swapped,
            Button::Reset => self.layout = TouchLayout::default(),
            Button::Done => self.done = true,
        }
        if matches!(button, Button::Smaller | Button::Bigger) {
            self.layout.set_change(self.selected, change);
        }
    }

    /// The height of one of the panel's rows: 44 points on the smallest phone the screen supports, or less on a view
    /// too low for four of those.
    fn row(&self) -> i32 {
        let view_height = self.view.bottom - self.view.top;
        i32::from(self.screen.points(44)).min(view_height / ROWS)
    }

    /// The whole panel, kept inside the view.
    fn panel_area(&self) -> Area {
        let ScreenView {
            left,
            top,
            right,
            bottom,
        } = self.view;
        let half = [PANEL_HALF.min((right - left) / 2), self.row() * ROWS / 2];
        let middle = [(left + right) / 2, (top + bottom) / 2];
        let [x, y] = self.panel.unwrap_or(middle);
        let keep = |v: i32, low: i32, high: i32| v.min(high).max(low);
        let center = [
            keep(x, left + half[0], right - half[0]),
            keep(y, top + half[1], bottom - half[1]),
        ];
        (center, half)
    }

    /// One of the panel's three columns, or its whole width, in one of its rows.
    fn cell(&self, column: Option<i32>, row: i32) -> Area {
        let ([x, y], [half_width, half_height]) = self.panel_area();
        let height = self.row();
        let y = y - half_height + height * row + height / 2;
        match column {
            Some(column) => {
                let half = half_width / 3;
                ([x + (column - 1) * half * 2, y], [half, height / 2])
            }
            None => ([x, y], [half_width, height / 2]),
        }
    }
}
