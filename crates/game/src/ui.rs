//! Declare widgets in the game tick for interaction and in the draw call for presentation.
//! Use the same IDs and rectangles in both calls. The game's state supplies the previous
//! recorded inputs, starting with idle inputs, and owns each widget's value.

use crate::prelude::*;
use crate::text::{Align, FontId};
use crate::{
    Color, DrawItem, DrawList, Inputs, NineSlice, SCREEN_SIZE, Space, SpriteId, StateHasher,
    buttons, mouse_buttons,
};
use fixed::{Fx, Vec2Fx, WorldPos};
use serde::{Deserialize, Serialize};

/// A rectangle in virtual screen pixels, with a top-left origin and positive dimensions.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct UiRect {
    x: Fx,
    y: Fx,
    width: Fx,
    height: Fx,
}

impl UiRect {
    pub const fn new(x: Fx, y: Fx, width: Fx, height: Fx) -> Self {
        Self {
            x,
            y,
            width,
            height,
        }
    }

    fn contains(self, p: Vec2Fx) -> bool {
        let inside = |p: Fx, start: Fx, size: Fx| {
            (0..i64::from(size.raw())).contains(&(i64::from(p.raw()) - i64::from(start.raw())))
        };
        inside(p.x, self.x, self.width) && inside(p.y, self.y, self.height)
    }

    fn row(self, index: usize, len: usize) -> Self {
        let edge = |i| Fx((i128::from(self.height.raw()) * i as i128 / len as i128) as i32);
        let top = edge(index);
        Self {
            y: self.y.add(top),
            height: edge(index + 1).sub(top),
            ..self
        }
    }
}

/// The persistent widget IDs. Include this in the game's state and call [`Ui::hash_into`] from its hash
/// method when UI state is part of the replay hash.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Ui {
    focused: Option<u32>,
    pressed: Option<u32>,
    hovered: Option<u32>,
}

impl Ui {
    pub fn focused(&self) -> Option<u32> {
        self.focused
    }

    pub fn pressed(&self) -> Option<u32> {
        self.pressed
    }

    pub fn hovered(&self) -> Option<u32> {
        self.hovered
    }

    pub fn hash_into(&self, h: &mut StateHasher) {
        for id in [self.focused, self.pressed, self.hovered] {
            h.write_u32(u32::from(id.is_some()));
            h.write_u32(id.unwrap_or_default());
        }
    }

    /// Starts one tick. Supply the visible widget IDs in focus order and declare each once.
    /// Player 1 uses positive Y for up, negative Y for down, and [`buttons::START`] for confirm
    /// (Space or gamepad Start with the default bindings). A held direction or confirm fires once.
    /// Mouse positions in `inputs` use [`Space::Screen`]. Set [`crate::Game::mouse_space`] to
    /// that space for live play. Overlaps give the first widget the pointer.
    pub fn tick(&mut self, inputs: &Inputs, previous: &Inputs, order: &[u32]) -> UiTick<'_> {
        let player = inputs.players[0];
        let prior = previous.players[0];
        let edge = |axis: usize| match (player.axis[axis].signum(), prior.axis[axis].signum()) {
            (current, before) if current != before => current,
            _ => 0,
        };
        self.focused = order.first().map(|&first| {
            // An idle tick needs membership only. The order may change every tick.
            let direction = edge(1);
            if direction == 0 {
                return self
                    .focused
                    .filter(|&id| id == first || order.contains(&id))
                    .unwrap_or(first);
            }
            let index = order
                .iter()
                .position(|&id| Some(id) == self.focused)
                .unwrap_or(0);
            let next = match direction {
                1 => index.checked_sub(1).unwrap_or(order.len() - 1),
                -1 => (index + 1) % order.len(),
                _ => index,
            };
            order[next]
        });

        let mouse = inputs
            .mouse
            .map(|m| WorldPos::default().delta_to(m.pos.rebase()))
            .filter(|p| {
                (Fx::ZERO..Fx::from_int(SCREEN_SIZE[0])).contains(&p.x)
                    && (Fx::ZERO..Fx::from_int(SCREEN_SIZE[1])).contains(&p.y)
            });
        let left =
            |input: &Inputs| input.mouse.unwrap_or_default().buttons & mouse_buttons::LEFT != 0;
        let down = left(inputs);
        let was_down = left(previous);
        self.hovered = None;
        self.pressed = self
            .pressed
            .filter(|id| Some(*id) == self.focused || order.contains(id));
        let released = if down { None } else { self.pressed.take() };
        UiTick {
            ui: self,
            mouse,
            press: down && !was_down,
            released: released.filter(|_| was_down),
            confirm: !down && !was_down && player.buttons & !prior.buttons & buttons::START != 0,
            horizontal: edge(0),
        }
    }

    /// Starts drawing widgets. Reserve consecutive IDs beginning at `first_id` in the screen
    /// draw list. Append widgets in the same order each frame to keep their draw IDs stable.
    pub fn draw<'a>(&'a self, out: &'a mut DrawList, first_id: u32) -> UiDraw<'a> {
        UiDraw {
            ui: self,
            out,
            next_id: first_id,
        }
    }
}

/// The interactive widget declarations for one tick.
pub struct UiTick<'a> {
    ui: &'a mut Ui,
    mouse: Option<Vec2Fx>,
    press: bool,
    released: Option<u32>,
    confirm: bool,
    horizontal: i8,
}

impl UiTick<'_> {
    fn hover(&mut self, id: u32, rect: UiRect) -> bool {
        if self.ui.hovered.is_some() || !self.mouse.is_some_and(|p| rect.contains(p)) {
            return false;
        }
        self.ui.hovered = Some(id);
        if self.press {
            self.ui.focused = Some(id);
            self.ui.pressed = Some(id);
        }
        true
    }

    /// Activates once on confirm or when a left press on this button is released inside it.
    pub fn button(&mut self, id: u32, rect: UiRect, _label: &str) -> bool {
        let hovered = self.hover(id, rect);
        (self.confirm && self.ui.focused == Some(id)) || (hovered && self.released == Some(id))
    }

    /// Left/right move by one step. A left press or drag snaps to the nearest step from the
    /// minimum, with ties going up. Both endpoints are reachable. Reversed bounds or a
    /// nonpositive step disable adjustments.
    pub fn slider(&mut self, id: u32, rect: UiRect, value: Fx, min: Fx, max: Fx, step: Fx) -> Fx {
        self.hover(id, rect);
        if min > max || step <= Fx::ZERO {
            return value;
        }
        let [lo, hi, step] = [min, max, step].map(|n| i64::from(n.raw()));
        let value = i64::from(value.raw()).clamp(lo, hi);
        let width = i64::from(rect.width.raw());
        let dragging = self
            .mouse
            .filter(|_| self.ui.pressed == Some(id) && width > 0);
        let next = if let Some(mouse) = dragging {
            let x = i64::from(mouse.x.raw()) - i64::from(rect.x.raw());
            if x >= width {
                hi
            } else {
                let offset = x.max(0) * (hi - lo) / width;
                lo + (offset + step / 2) / step * step
            }
        } else if self.ui.focused == Some(id) {
            value + step * i64::from(self.horizontal)
        } else {
            value
        };
        Fx(next.clamp(lo, hi) as i32)
    }

    /// Chooses a row on click or moves the focused selection one row with left/right.
    /// An empty list returns zero.
    pub fn list(&mut self, id: u32, rect: UiRect, items: &[&str], selected: usize) -> usize {
        let last = items.len().saturating_sub(1);
        let selected = selected.min(last);
        if self.hover(id, rect) && self.released == Some(id) {
            let mouse = self.mouse.expect("mouse is over the list");
            return (0..items.len())
                .find(|&i| rect.row(i, items.len()).contains(mouse))
                .unwrap_or(selected);
        }
        if self.ui.focused == Some(id) {
            selected
                .saturating_add_signed(isize::from(self.horizontal))
                .min(last)
        } else {
            selected
        }
    }
}

/// The drawing widget declarations for one frame.
pub struct UiDraw<'a> {
    ui: &'a Ui,
    out: &'a mut DrawList,
    next_id: u32,
}

impl UiDraw<'_> {
    fn push(&mut self, item: DrawItem) {
        self.out.push_in(Space::Screen, self.next_id, true, item);
        self.next_id = self.next_id.wrapping_add(1);
    }

    fn rect(&mut self, rect: UiRect, color: Color) {
        let half = Vec2Fx::new(Fx(rect.width.raw() / 2), Fx(rect.height.raw() / 2));
        self.push(DrawItem::Rect {
            center: WorldPos::from_units(rect.x.add(half.x), rect.y.add(half.y)),
            half,
            color,
        });
    }

    fn style(&self, id: u32) -> Color {
        match Some(id) {
            id if self.ui.pressed == id => Color::Black,
            id if self.ui.hovered == id => Color::Purple,
            id if self.ui.focused == id => Color::Blue,
            _ => Color::Dim,
        }
    }

    pub fn label(&mut self, rect: UiRect, text: &str) {
        let font = FontId::DEFAULT;
        let px = 16;
        let size = font.font().size(px).expect("default UI font size");
        self.push(DrawItem::Text {
            pos: WorldPos::from_units(
                rect.x.add(Fx(rect.width.raw() / 2)),
                rect.y.add(Fx(rect.height.sub(size.line_height).raw() / 2)),
            ),
            text: text.to_owned(),
            font,
            px,
            color: Color::White,
            align: Align::Center,
            max_width: Some(rect.width),
            layer: 0,
        });
    }

    pub fn button(&mut self, id: u32, rect: UiRect, label: &str) {
        self.rect(rect, self.style(id));
        self.label(rect, label);
    }

    /// Draws a nine-slice `slice` of `sprite` filling `rect` in screen space. The panel is
    /// decoration: it takes no input and reserves one draw id per emitted piece.
    pub fn panel(
        &mut self,
        rect: UiRect,
        slice: NineSlice,
        sprite: SpriteId,
        frame: u16,
        tint: Color,
    ) {
        let top_left = Vec2Fx::new(rect.x, rect.y);
        let size = Vec2Fx::new(rect.width, rect.height);
        for item in slice.items(top_left, size, sprite, frame, tint, 0) {
            self.push(item);
        }
    }

    pub fn slider(&mut self, id: u32, rect: UiRect, value: Fx, min: Fx, max: Fx) {
        self.rect(rect, self.style(id));
        let range = (i64::from(max.raw()) - i64::from(min.raw())).max(0);
        let offset = (i64::from(value.raw()) - i64::from(min.raw())).clamp(0, range);
        let inset = Fx(rect.height.raw() / 4);
        let width = Fx((i64::from(rect.width.raw()) * offset / range.max(1)) as i32);
        let meter = UiRect::new(rect.x, rect.y.add(inset), width, inset.add(inset));
        self.rect(
            meter,
            if width == Fx::ZERO {
                Color::Clear
            } else {
                Color::Cyan
            },
        );
    }

    pub fn list(&mut self, id: u32, rect: UiRect, items: &[&str], selected: usize) {
        let colors = [Color::Black, self.style(id)];
        for (i, label) in items.iter().enumerate() {
            let row = rect.row(i, items.len());
            self.rect(row, colors[usize::from(i == selected)]);
            self.label(row, label);
        }
    }
}

#[test]
fn focus_matches_first_occurrence_after_order_changes() {
    let idle = Inputs::default();
    for order in [&[][..], &[4], &[4, 7, 8], &[7, 4, 7, 8]] {
        for focused in [None, Some(4), Some(7), Some(8), Some(9)] {
            for direction in [-1, 0, 1] {
                let mut ui = Ui {
                    focused,
                    ..Ui::default()
                };
                let mut input = Inputs::default();
                input.players[0].axis[1] = direction;
                ui.tick(&input, &idle, order);
                let expected = order.first().map(|_| {
                    let pos = order
                        .iter()
                        .position(|&id| Some(id) == focused)
                        .unwrap_or(0);
                    let len = order.len();
                    order[match direction {
                        1 => (pos + len - 1) % len,
                        -1 => (pos + 1) % len,
                        _ => pos,
                    }]
                });
                assert_eq!(ui.focused(), expected);
            }
        }
    }
}
