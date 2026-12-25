//! The panel's widgets: the title, the tool's blocks and the actions in one scroll area, and what the game is doing.

use super::ToolPanel;
use crate::launch::{HostClock, LiveSession, ProfileStore};
use fixed::Fx;
use game::widget::{Anchor, Axis, Node, Place, Size, SliderRange};
use game::{Game, UiTree, WidgetId};
use serde_json::Value;
use tools::{Block, NumberStyle, Side};

pub const PANEL: WidgetId = WidgetId::of("tool", 0);
pub const SCROLL: WidgetId = WidgetId::of("tool.scroll", 0);
pub const UNDO: WidgetId = WidgetId::of("tool.undo", 0);
pub const REDO: WidgetId = WidgetId::of("tool.redo", 0);
pub const REVERT: WidgetId = WidgetId::of("tool.revert", 0);
pub const RESTART: WidgetId = WidgetId::of("tool.restart", 0);
pub const PAUSE: WidgetId = WidgetId::of("tool.pause", 0);

/// The most bytes a number may be typed with: 36 digits, a sign, a point and some room.
const TYPED_BYTES: u8 = 48;
/// The narrowest panel a slider fits in: 256 pixels, and the padding of the panel and the scroll area.
const SLIDER_WIDTH: u16 = 256 + 2 * (8 + 4);
const FILL: Size = Size::Fill(1);

/// The control of block `i`: its slider, number or toggle.
pub fn control(i: usize) -> WidgetId {
    WidgetId::of("tool.control", i as u32)
}

/// The buttons that step block `i` down and up.
pub fn stepper(i: usize) -> [WidgetId; 2] {
    [0, 1].map(|k| WidgetId::of("tool.step", i as u32 * 2 + k))
}

/// The button of option `k` of block `i`.
pub fn option(i: usize, k: usize) -> WidgetId {
    WidgetId::of("tool.option", (i * 64 + k) as u32)
}

fn button(n: &mut Node, id: WidgetId, text: &str, enabled: bool) {
    let mut button = n.button(id, text);
    button.class("small").width(FILL).enabled(enabled);
}

fn text(n: &mut Node, text: &str) {
    n.label(text).class("small").width(FILL);
}

impl<G: Game> ToolPanel<G> {
    /// The panel's width in the game's virtual pixels.
    pub(super) fn width(&self) -> u16 {
        self.prefs.prefs().width.min(self.host.env.screen.size[0])
    }

    /// Whether slider blocks are sliders: a slider does not fit in the narrowest panels, which show steppers.
    fn sliders(&self) -> bool {
        self.prefs.prefs().number_style == NumberStyle::Slider && self.width() >= SLIDER_WIDTH
    }

    pub(super) fn declare<S: ProfileStore, C: HostClock>(
        &self,
        live: &LiveSession<G, S, C>,
    ) -> UiTree {
        let mut tree = UiTree::default();
        tree.begin(&self.state);
        let anchor = match self.prefs.prefs().side {
            Side::Left => Anchor::TopLeft,
            Side::Right => Anchor::TopRight,
        };
        // Virtual pixels as they would be at 100 percent text.
        let plain = |px: u16| u32::from(px) * 100 / self.host.env.text_scale.percent();
        let columns = 1 + u16::from(plain(self.width()) >= 300);
        let height = self.host.env.screen.size[1];
        // On a small screen all of it scrolls, or the parts that stay would leave the blocks no room.
        let small = plain(height) < 360;
        tree.screen(PANEL, Place::screen(anchor), |n| {
            n.column(|n| {
                if !small {
                    self.title(n);
                }
                n.scroll(SCROLL, Axis::Vertical, |n| {
                    if small {
                        self.title(n);
                    }
                    for i in 0..self.tool.blocks.len() {
                        self.block(n, i, columns);
                    }
                    self.actions(n, columns);
                    if small {
                        self.status(n, live);
                    }
                })
                .padding([4; 4])
                .gap(16)
                .width(FILL)
                .height(FILL);
                if !small {
                    self.status(n, live);
                }
            })
            .class("panel")
            .padding([8; 4])
            .gap(8)
            .width(Size::Px(self.width()))
            .height(Size::Px(height));
        });
        tree
    }

    fn title(&self, n: &mut Node) {
        n.label(self.tool.title.as_str()).max_lines(2).width(FILL);
    }

    fn block(&self, n: &mut Node, i: usize, columns: u16) {
        let (block, value) = (&self.tool.blocks[i], &self.values[i]);
        let label = match block {
            Block::Slider { label, .. }
            | Block::Number { label, .. }
            | Block::Toggle { label, .. }
            | Block::Choice { label, .. } => label.as_deref().unwrap_or(block.pointer()),
        };
        n.column(|n| {
            match (block, &self.steps[i]) {
                (Block::Toggle { .. }, _) => {
                    let mut toggle = n.toggle(control(i), label, *value == Value::Bool(true));
                    toggle.class("small").width(FILL);
                }
                (Block::Choice { options, .. }, _) => {
                    text(n, label);
                    n.grid(columns, |n| {
                        for (k, choice) in options.iter().enumerate() {
                            let name = choice.as_str().map(str::to_string);
                            let name = name.unwrap_or_else(|| choice.to_string());
                            let mut button = n.button(option(i, k), name);
                            button.class("small").width(FILL).selected(choice == value);
                        }
                    })
                    .gap(8)
                    .width(FILL);
                }
                (Block::Slider { unit, .. }, Some(steps)) if self.sliders() => {
                    let shown = steps.show(value).unwrap_or_default();
                    let unit = unit
                        .as_ref()
                        .map_or(String::new(), |unit| format!(" {unit}"));
                    let whole = |k: u32| Fx::from_int(k as i32);
                    let range = SliderRange {
                        min: Fx::ZERO,
                        max: whole(steps.last()),
                        step: Fx::ONE,
                    };
                    let at = whole(steps.position(value));
                    let label = format!("{label}: {shown}{unit}");
                    let mut slider = n.slider(control(i), label, at, range);
                    slider.class("small").width(FILL);
                }
                (Block::Slider { unit, .. } | Block::Number { unit, .. }, steps) => {
                    let unit = unit
                        .as_ref()
                        .map_or(String::new(), |unit| format!(" ({unit})"));
                    text(n, &format!("{label}{unit}"));
                    let shown = match steps {
                        Some(steps) => steps.show(value),
                        None => block.units().map_or(Ok(String::new()), |u| u.show(value)),
                    };
                    let shown = shown.unwrap_or_default();
                    let mut field = n.text_field(control(i), &shown, TYPED_BYTES);
                    field.class("small").width(FILL).a11y_name(label);
                    let has_step = !matches!(block, Block::Number { step: None, .. });
                    n.row(|n| {
                        for (id, sign) in stepper(i).into_iter().zip(["-", "+"]) {
                            button(n, id, sign, has_step);
                        }
                    })
                    .gap(8)
                    .width(FILL);
                }
            }
            if let Some(why) = &self.refused[i] {
                n.column(|n| text(n, why))
                    .class("danger")
                    .padding([8; 4])
                    .width(FILL);
            }
        })
        .gap(4)
        .width(FILL);
    }

    fn actions(&self, n: &mut Node, columns: u16) {
        n.grid(columns, |n| {
            button(n, UNDO, "Undo", self.history.can_undo());
            button(n, REDO, "Redo", self.history.can_redo());
            button(n, REVERT, "Revert", !self.history.since_open().is_empty());
            let mut pause = n.toggle(PAUSE, "Pause", self.paused);
            pause.class("small").width(FILL);
        })
        .gap(8)
        .width(FILL);
    }

    /// What is wrong and what the running game is doing, below the scroll area so that it moves no control.
    fn status<S: ProfileStore, C: HostClock>(&self, n: &mut Node, live: &LiveSession<G, S, C>) {
        if self.input.keys {
            text(n, "Keys are here. Esc: back to the game");
        }
        for says in self.wrong.iter().chain([&self.says]).flatten() {
            text(n, says);
        }
        if let Some([done, all]) = live.rerun() {
            text(n, &format!("Running again: {done} of {all} ticks"));
            let share = i64::from(done) * 65536 / i64::from(all.max(1));
            n.progress(Fx(share as i32)).width(FILL);
            button(n, RESTART, "Restart instead", true);
        } else if live.before_edits().is_some() && live.session().is_resumed() {
            text(n, "Live edit");
            button(n, RESTART, "Restart", true);
        }
    }
}
