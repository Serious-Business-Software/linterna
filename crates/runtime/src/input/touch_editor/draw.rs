//! What the adjusting screen looks like (TC-6): a shade over the game, a disc on every control and the panel.

use fixed::{Fx, Vec2Fx, WorldPos};
use game::text::{Align, FontId};
use game::touch_controls::{TouchControl, TouchSpot};
use game::{Color, DrawItem, DrawList, FillShape, Rgba, ScreenView, Space};

use super::{Area, BUTTONS, Button, Held, TouchEditor};

/// The first draw id of its items, after the touch pad's own.
const DRAW_ID: u32 = 0x7f00_0100;
/// Pixels between a button's box and what is drawn of it.
const GAP: i32 = 5;
/// The largest and smallest text.
const TEXT_PX: [u16; 2] = [36, 8];

const SHADE: Rgba = Rgba::new(0, 0, 0, 120);
const PANEL: Rgba = Rgba::new(28, 32, 40, 240);
const BUTTON: Rgba = Rgba::new(74, 82, 98, 255);
const PRESSED: Rgba = Rgba::new(120, 132, 156, 255);
const DISC: Rgba = Rgba::new(150, 190, 255, 90);
const SELECTED: Rgba = Rgba::new(255, 210, 90, 130);

impl TouchEditor {
    /// Draws the screen over everything in `out`. `word` gives the text for a key under `linterna.touch.`, or `None`
    /// for the English one.
    pub fn draw(&self, word: &dyn Fn(&str) -> Option<String>, out: &mut DrawList) {
        let say = |key: &str, english: &str| {
            word(&format!("linterna.touch.{key}")).unwrap_or_else(|| english.to_owned())
        };
        let mut pen = Pen { out, id: DRAW_ID };
        let ScreenView {
            left,
            top,
            right,
            bottom,
        } = self.view;
        // Twice as high as the view, which can end above the window's bottom edge.
        let half = [(right - left) / 2 + 1, bottom - top];
        let middle = [(left + right) / 2, (top + bottom) / 2];
        pen.fill((middle, half), FillShape::Rect, SHADE);
        let controls = self.controls();
        for control in TouchControl::ALL {
            let Some(TouchSpot { at, half, size }) = controls.spot(control) else {
                continue;
            };
            let selected = control == self.selected;
            let color = if selected { SELECTED } else { DISC };
            pen.fill((at, half), FillShape::Ellipse, color);
            let mut name = say(control.key(), control_name(control));
            if selected {
                name = format!("{name} {size}%");
            }
            // A control may reach past the edge of the screen; its name does not.
            let to_edge = (at[0] - left).min(right - at[0]);
            let wide = half[0].max(self.row() / 2).min(to_edge);
            pen.text((at, [wide, self.row() / 4]), name);
        }
        pen.fill(self.panel_area(), FillShape::Rect, PANEL);
        pen.text(self.cell(None, 0), say("title", "Touch controls"));
        for (button, column, row) in BUTTONS {
            let (center, half) = self.cell(column, row);
            let pressed = matches!(self.held, Some((_, Held::Button(b, true))) if b == button);
            let color = if pressed { PRESSED } else { BUTTON };
            let area = (center, half.map(|v| (v - GAP).max(1)));
            pen.fill(area, FillShape::Rect, color);
            let (key, english) = button_name(button);
            pen.text(area, say(key, english));
        }
    }
}

fn control_name(control: TouchControl) -> &'static str {
    match control {
        TouchControl::Stick => "Move",
        TouchControl::Action => "Action",
        TouchControl::Secondary => "Second",
        TouchControl::Start => "Start",
        TouchControl::Pause => "Pause",
        TouchControl::Launch => "Launch",
        TouchControl::Nudge => "Nudge",
    }
}

/// A button's key and its English text.
fn button_name(button: Button) -> (&'static str, &'static str) {
    match button {
        Button::Smaller => ("smaller", "Smaller"),
        Button::Bigger => ("bigger", "Bigger"),
        Button::Swap => ("swap", "Swap sides"),
        Button::Fainter => ("fainter", "Fainter"),
        Button::Clearer => ("clearer", "Clearer"),
        Button::Reset => ("reset", "Reset"),
        Button::Done => ("done", "Done"),
    }
}

/// Appends items on the top layer, which draws them in this order, with ids of their own.
struct Pen<'a> {
    out: &'a mut DrawList,
    id: u32,
}

impl Pen<'_> {
    fn push(&mut self, item: DrawItem) {
        self.out.push_in(Space::Screen, self.id, true, item);
        self.id += 1;
    }

    fn fill(&mut self, (center, half): Area, shape: FillShape, color: Rgba) {
        self.push(DrawItem::Fill {
            center: position(center),
            half: Vec2Fx::new(Fx::from_int(half[0]), Fx::from_int(half[1])),
            shape,
            color,
            layer: i8::MAX,
        });
    }

    /// `text` in the middle of an area, as large as fits it.
    fn text(&mut self, (center, half): Area, text: String) {
        let [most, least] = TEXT_PX;
        let room = [half[0] * 2 - GAP * 2, half[1] * 2].map(Fx::from_int);
        let size = |px: u16| FontId::DEFAULT.measure_scaled(px, &text);
        let fits = |px: &u16| size(*px).is_some_and(|[w, h]| w <= room[0] && h <= room[1]);
        let px = (least..=most).rev().find(fits).unwrap_or(least);
        let height = size(px).map_or(Fx::from_int(px.into()), |[_, h]| h);
        let up = Vec2Fx::new(Fx::ZERO, Fx(-height.raw() / 2));
        self.push(DrawItem::Text {
            pos: position(center).offset(up),
            text,
            font: FontId::DEFAULT,
            px,
            color: Color::White,
            align: Align::Center,
            max_width: None,
            layer: i8::MAX,
        });
    }
}

fn position([x, y]: [i32; 2]) -> WorldPos {
    WorldPos::from_units(Fx::from_int(x), Fx::from_int(y))
}
