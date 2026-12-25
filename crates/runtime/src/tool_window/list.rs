//! The list F7 opens when the window has opened no tool yet (rule 23): up, down and Enter, or a click.

use crate::console::fit_end;
use crate::input::{DeviceEvent as D, HostEvent, KeyCode, MouseButton, TextEvent};
use crate::overlay::TEXT_PX;
use crate::tool_panel::{DRAW_ID, LAYER};
use crate::ui_feed::UiFeed;
use fixed::{Fx, Vec2Fx, WorldPos};
use game::text::{Align, FontId};
use game::{Color, DrawItem, DrawList, FillShape, Rgba, Space};
use tools::Listed;

const ROW: i32 = 28;
const WIDTH: i32 = 560;
const MARGIN: i32 = 24;
const PAD: i32 = 8;
const BACKING: Rgba = Rgba::new(16, 18, 24, 240);
const CHOSEN: Rgba = Rgba::new(60, 90, 150, 255);

/// What the user did with the list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Pick {
    Open(String),
    Close,
}

/// The open list. It has the pointer over it and the keys it uses; everything else is the game's.
pub struct ToolList {
    tools: Vec<Listed>,
    at: usize,
    /// The first row shown.
    first: usize,
    feed: UiFeed,
    size: [u16; 2],
    over: bool,
    /// The row under the pointer, and the one pressed, once a button is down on the list.
    row: Option<usize>,
    pressed: Option<Option<usize>>,
    buttons: Vec<MouseButton>,
}

impl ToolList {
    /// A list of `tools` on `setup`'s screen, with the pointer where it is now.
    pub fn new(
        tools: Vec<Listed>,
        setup: game::ScreenSetup,
        viewport: [u32; 2],
        pointer: Option<[f32; 2]>,
    ) -> ToolList {
        let mut list = ToolList {
            tools,
            at: 0,
            first: 0,
            feed: UiFeed::new(viewport),
            size: setup.screen.size,
            over: false,
            row: None,
            pressed: None,
            buttons: Vec::new(),
        };
        list.feed.set_screen(setup);
        if let Some(px) = pointer {
            list.point(px);
        }
        list
    }

    pub fn set_screen(&mut self, setup: game::ScreenSetup) {
        self.feed.set_screen(setup);
        self.size = setup.screen.size;
    }

    /// The tool chosen, by its place in the list.
    pub fn at(&self) -> usize {
        self.at
    }

    /// `[left, top, right, bottom]` of the list, in virtual pixels.
    pub fn area(&self) -> [i32; 4] {
        let width = WIDTH.min(i32::from(self.size[0]) - 2 * PAD);
        let left = (i32::from(self.size[0]) - width) / 2;
        let height = 2 * PAD + ROW * (1 + self.rows() as i32);
        let top = MARGIN.min((i32::from(self.size[1]) - height).max(0));
        [left, top, left + width, top + height]
    }

    /// How many tools show at once.
    fn rows(&self) -> usize {
        let room = (i32::from(self.size[1]) - 2 * (MARGIN + PAD)) / ROW - 1;
        self.tools.len().min(room.max(1) as usize)
    }

    fn point(&mut self, px: [f32; 2]) {
        let at = self
            .feed
            .project(px)
            .map(|p| [p.x, p.y].map(|v| v.raw() >> 16));
        let [left, top, right, bottom] = self.area();
        let inside = |[x, y]: &[i32; 2]| (left..right).contains(x) && (top..bottom).contains(y);
        let at = at.filter(inside);
        self.over = at.is_some();
        let row = at.map(|[_, y]| (y - top - PAD).div_euclid(ROW) - 1);
        self.row = row
            .filter(|row| (0..self.rows() as i32).contains(row))
            .map(|row| self.first + row as usize);
        self.at = self.row.unwrap_or(self.at);
    }

    fn step(&mut self, by: isize) {
        let last = self.tools.len().saturating_sub(1);
        self.at = self.at.saturating_add_signed(by).min(last);
        let rows = self.rows().max(1);
        self.first = self
            .first
            .clamp((self.at + 1).saturating_sub(rows), self.at);
        self.row = None;
    }

    /// Takes a frame's events and gives those the game may see, and what was picked.
    pub fn route(
        &mut self,
        events: Vec<HostEvent>,
        viewport: [u32; 2],
    ) -> (Vec<HostEvent>, Option<Pick>) {
        self.feed.set_viewport(viewport);
        let (mut game, mut pick) = (Vec::new(), None);
        for event in events {
            let mine = match &event {
                HostEvent::Text(TextEvent::Commit(text)) => text.chars().all(char::is_control),
                HostEvent::Device(device) => match *device {
                    D::Pointer(px) => {
                        self.point(px);
                        self.over || !self.buttons.is_empty()
                    }
                    D::WheelLines(by) | D::WheelPixels(by) if self.over => {
                        self.step(if by > 0.0 { -1 } else { 1 });
                        true
                    }
                    D::MouseButton(button, true) if self.over => {
                        self.buttons.push(button);
                        self.pressed = (button == MouseButton::Left).then_some(self.row);
                        true
                    }
                    D::MouseButton(button, false) => {
                        let held = self.buttons.len();
                        self.buttons.retain(|b| *b != button);
                        let pressed = self.pressed.take_if(|_| button == MouseButton::Left);
                        if let Some(row) = pressed.flatten().filter(|row| self.row == Some(*row)) {
                            pick = Some(Pick::Open(self.tools[row].name.clone()));
                        }
                        self.buttons.len() < held
                    }
                    D::Focus(false) => {
                        self.buttons.clear();
                        self.pressed = None;
                        false
                    }
                    D::Key(key, down) => {
                        let pressed = down.then_some(key);
                        match pressed {
                            Some(KeyCode::ArrowUp) => self.step(-1),
                            Some(KeyCode::ArrowDown) => self.step(1),
                            Some(KeyCode::Escape) => pick = Some(Pick::Close),
                            Some(KeyCode::Enter | KeyCode::NumpadEnter) => {
                                let tool = self.tools.get(self.at);
                                pick = tool.map(|tool| Pick::Open(tool.name.clone()));
                            }
                            _ => {}
                        }
                        pressed.is_some_and(|key| {
                            use KeyCode::*;
                            [ArrowUp, ArrowDown, Escape, Enter, NumpadEnter].contains(&key)
                        })
                    }
                    _ => false,
                },
                _ => false,
            };
            if !mine {
                game.push(event);
            }
        }
        (game, pick)
    }

    /// Appends the list to `out`, after everything else.
    pub fn draw(&self, out: &mut DrawList) {
        let [left, top, right, bottom] = self.area();
        let mut id = DRAW_ID..;
        let mut push = |item| out.push_in(Space::Screen, id.next().unwrap_or(DRAW_ID), true, item);
        let rect = |[l, t, r, b]: [i32; 4], color| {
            let half = Vec2Fx::new(Fx::ratio(r - l, 2), Fx::ratio(b - t, 2));
            DrawItem::Fill {
                center: WorldPos::from_units(Fx::from_int(l), Fx::from_int(t)).offset(half),
                half,
                shape: FillShape::Rect,
                color,
                layer: LAYER,
            }
        };
        let line = |row: i32, text: &str| {
            let font = FontId::DEFAULT.font().size(TEXT_PX);
            let room = right - left - 4 * PAD;
            let y = top + PAD + row * ROW + (ROW - i32::from(TEXT_PX)) / 2;
            DrawItem::Text {
                pos: WorldPos::from_units(Fx::from_int(left + 2 * PAD), Fx::from_int(y)),
                text: font.map_or(text.into(), |font| fit_end(font, text, room)),
                font: FontId::DEFAULT,
                px: TEXT_PX,
                color: Color::White,
                align: Align::Left,
                max_width: None,
                layer: LAYER,
            }
        };
        push(rect([left, top, right, bottom], BACKING));
        push(line(0, "Tools. Up, Down and Enter, or click. Esc closes."));
        for row in 0..self.rows() {
            let (i, y) = (self.first + row, top + PAD + ROW * (1 + row as i32));
            if i == self.at {
                push(rect([left + PAD, y, right - PAD, y + ROW], CHOSEN));
            }
            let Listed { name, title } = &self.tools[i];
            push(line(1 + row as i32, &format!("{title} ({name})")));
        }
    }
}
