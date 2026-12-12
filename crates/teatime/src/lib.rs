//! Teatime: a two-room cutscene that shows off Linterna's dialogue, sound captions, scene transitions and replay
//! clips. Uncle Bram's lines type out in a dialogue box, Ivy walks through the door to the parlour (an iris closes
//! on the door) to fetch the biscuit tin, and walks home again (a fade). Built only on the `linterna` facade.
//!
//! The world is one unit per art pixel, with the origin at the middle of the 160 by 90 room and y up.

#![forbid(unsafe_code)]

pub mod script;
pub mod sounds;
pub mod sprites;
pub mod tour;

use linterna::game::dialogue::dialogue_box;
use linterna::game::serde_fx;
use linterna::prelude::*;
use script::{HOME, KETTLE_LINE, LINES, NUDGE, OPENING, TIN};
use serde::{Deserialize, Serialize};

/// How fast lines type, how fast Ivy walks and how long each half of a transition takes.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct TeatimeConfig {
    /// Characters a second; 0 shows each line at once.
    pub chars_per_second: u16,
    /// Art pixels a tick, as raw Q16.16 (`65536` is one pixel); more than 0 and at most 8.
    #[serde(with = "serde_fx")]
    #[schemars(with = "i32")]
    pub walk_speed: Fx,
    /// Ticks for the cover to close, and again to open; at most 600.
    pub transition_half: u32,
}

impl Default for TeatimeConfig {
    fn default() -> Self {
        TeatimeConfig {
            chars_per_second: 30,
            walk_speed: Fx::ONE,
            transition_half: 24,
        }
    }
}

/// The two rooms.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub enum Room {
    Kitchen,
    Parlour,
}

/// A transition under way: the cover, and the room it opens on.
#[derive(Clone, Copy, Debug, Serialize)]
pub struct Swap {
    pub cover: ScreenTransition,
    pub to: Room,
}

#[derive(Clone, Debug, Serialize)]
pub struct TeatimeState {
    pub config: TeatimeConfig,
    /// Ticks run, the clock every transition is timed by.
    pub now: u32,
    pub room: Room,
    /// Ivy's centre, left to right.
    #[serde(with = "serde_fx")]
    pub x: Fx,
    pub facing_left: bool,
    /// Ticks spent walking, for the walk frames and footsteps.
    pub walked: u32,
    /// The lines still to show, the first on screen; empty when no box is open.
    pub talk: Vec<u8>,
    pub writer: Typewriter,
    pub transition: Option<Swap>,
    pub has_tin: bool,
    pub kettle_on: bool,
    pub ended: bool,
    pub edges: ButtonEdges,
    pub ui: UiState,
}

impl TeatimeState {
    /// The line on screen, if a box is open.
    pub fn line(&self) -> Option<&'static script::Line> {
        self.talk.first().map(|&i| &LINES[usize::from(i)])
    }
}

/// How far Ivy may walk from the middle of a room.
pub const WALL_X: Fx = Fx::from_int(70);
/// Walking right past this in the kitchen, or left past its negative in the parlour, goes through the door.
pub const DOOR_X: Fx = Fx::from_int(66);
/// Where the tin sits on the parlour's shelf, and how close Ivy must be to take it.
pub const TIN_X: Fx = Fx::from_int(59);
pub const TIN_REACH: Fx = Fx::from_int(16);
/// Where things are, in world units.
pub const KETTLE: (i32, i32) = (38, 21);
pub const CLOCK: (i32, i32) = (-41, 20);
pub const KITCHEN_DOOR: (i32, i32) = (69, 5);
pub const PARLOUR_DOOR: (i32, i32) = (-69, 6);
const BRAM_X: i32 = 16;
const FEET_Y: i32 = -19;
/// The width of the space the dialogue box takes 90% of, in virtual pixels.
pub const BOX_WIDTH: u16 = 760;
/// Footsteps every this many ticks of walking.
pub const STEP_EVERY: u32 = 16;

fn pos(x: Fx, y: i32) -> WorldPos {
    WorldPos::from_units(x, Fx::from_int(y))
}

fn at((x, y): (i32, i32)) -> WorldPos {
    pos(Fx::from_int(x), y)
}

/// A world point on the 1280 by 720 virtual screen (8 virtual pixels to an art pixel).
pub fn screen((x, y): (i32, i32)) -> [i16; 2] {
    [(640 + 8 * x) as i16, (360 - 8 * y) as i16]
}

pub struct Teatime;

impl Teatime {
    fn fresh(config: &TeatimeConfig) -> TeatimeState {
        TeatimeState {
            config: config.clone(),
            now: 0,
            room: Room::Kitchen,
            x: Fx::from_int(-50),
            facing_left: false,
            walked: 0,
            talk: OPENING.to_vec(),
            writer: Typewriter::new(config.chars_per_second),
            transition: None,
            has_tin: false,
            kettle_on: false,
            ended: false,
            edges: ButtonEdges::default(),
            ui: UiState::default(),
        }
    }

    fn talk(state: &mut TeatimeState, lines: &[u8]) {
        state.talk = lines.to_vec();
        state.writer.restart();
    }

    /// Action on an open box: show the rest of a typing line, or go on to the next.
    fn press_on_line(state: &mut TeatimeState, ctx: &mut TickCtx) {
        let text = state.line().map_or("", |l| l.text);
        if !state.writer.done(text, Self::TICK_RATE) {
            state.writer.skip();
            return;
        }
        let finished = state.talk.remove(0);
        state.writer.restart();
        match state.talk.first() {
            Some(&KETTLE_LINE) => {
                state.kettle_on = true;
                ctx.emit_at("kettle", 0, 0, at(KETTLE));
            }
            Some(_) => {}
            None if HOME.last() == Some(&finished) => state.ended = true,
            None => {}
        }
    }

    fn walk(state: &mut TeatimeState, axis: i8, ctx: &mut TickCtx) {
        if axis == 0 {
            state.walked = 0;
            return;
        }
        let step = state.config.walk_speed * Fx::from_int(i32::from(axis));
        state.x = (state.x + step).clamp(-WALL_X, WALL_X);
        state.facing_left = axis < 0;
        if state.walked.is_multiple_of(STEP_EVERY) {
            ctx.emit_at("step", 0, 0, pos(state.x, FEET_Y - 12));
        }
        state.walked = state.walked.saturating_add(1);
        let half = state.config.transition_half;
        let black = Rgba::rgb(12, 10, 16);
        let swap = match state.room {
            Room::Kitchen if axis > 0 && state.x >= DOOR_X => Swap {
                cover: ScreenTransition::new(TransitionShape::Iris, black, state.now, half)
                    .center(screen(KITCHEN_DOOR)),
                to: Room::Parlour,
            },
            Room::Parlour if axis < 0 && state.x <= -DOOR_X => Swap {
                cover: ScreenTransition::new(TransitionShape::Fade, black, state.now, half),
                to: Room::Kitchen,
            },
            _ => return,
        };
        state.transition = Some(swap);
    }

    /// The cover is whole: change rooms behind it.
    fn arrive(state: &mut TeatimeState, room: Room, ctx: &mut TickCtx) {
        state.room = room;
        state.walked = 0;
        match room {
            Room::Parlour => {
                (state.x, state.facing_left) = (Fx::from_int(-56), false);
                ctx.emit_at("door", 0, 0, at(PARLOUR_DOOR));
                ctx.emit_at("clock", 0, 0, at(CLOCK));
            }
            Room::Kitchen => {
                (state.x, state.facing_left) = (Fx::from_int(58), true);
                ctx.emit_at("door", 0, 0, at(KITCHEN_DOOR));
                Self::talk(state, if state.has_tin { HOME } else { NUDGE });
            }
        }
    }
}

fn sprite(
    center: WorldPos,
    half: (i32, i32),
    sprite: SpriteId,
    frame: u16,
    flip_x: bool,
    layer: i8,
) -> DrawItem {
    DrawItem::Sprite {
        center,
        half: Vec2Fx::new(Fx::from_int(half.0), Fx::from_int(half.1)),
        sprite,
        frame,
        flip_x,
        tint: Color::White,
        layer,
    }
}

impl Game for Teatime {
    type Config = TeatimeConfig;
    type State = TeatimeState;
    const NAME: &'static str = "teatime";
    const TICK_RATE: u32 = 60;

    fn init(config: &TeatimeConfig, _seed: u32) -> Result<TeatimeState, ConfigError> {
        let bad = |field: &str, problem: &str| ConfigError::Invalid {
            field: field.into(),
            problem: problem.into(),
        };
        if config.walk_speed <= Fx::ZERO || config.walk_speed > Fx::from_int(8) {
            return Err(bad(
                "walk_speed",
                "must be more than 0 and at most 8 pixels a tick",
            ));
        }
        if config.transition_half > 600 {
            return Err(bad("transition_half", "must be at most 600 ticks"));
        }
        Ok(Teatime::fresh(config))
    }

    fn tick(state: &mut TeatimeState, inputs: &Inputs, ctx: &mut TickCtx) {
        state.edges.update(inputs);
        // Player one's Action or Start, or player two's Start, so J, Shift, Space and Enter all move the scene on.
        let e = &state.edges;
        let action = e.pressed(0, buttons::ACTION)
            || e.pressed(0, buttons::START)
            || e.pressed(1, buttons::START);
        if state.ended {
            if action {
                // The edges carry over, so an Action still held does not also skip the first line.
                let edges = state.edges;
                *state = Teatime::fresh(&state.config);
                state.edges = edges;
            }
            return;
        }
        if let Some(swap) = state.transition {
            if swap.cover.swap_due(state.now) {
                Teatime::arrive(state, swap.to, ctx);
            }
            if swap.cover.done(state.now) {
                state.transition = None;
            }
        }
        if !state.talk.is_empty() {
            state.writer.advance();
            if action && state.transition.is_none() {
                Teatime::press_on_line(state, ctx);
            }
        } else if state.transition.is_none() {
            let near_tin = (state.x - TIN_X).abs() <= TIN_REACH;
            if action && state.room == Room::Parlour && !state.has_tin && near_tin {
                state.has_tin = true;
                ctx.emit_at("tin", 0, 0, pos(TIN_X, 1));
                Teatime::talk(state, TIN);
            } else {
                // Player one's A and D, or player two's arrows.
                let [one, two] = [0, 1].map(|p| inputs.players[p].axis[0]);
                Teatime::walk(state, if one != 0 { one } else { two }, ctx);
            }
        }
        state.now = state.now.saturating_add(1);
    }

    fn hash(state: &TeatimeState, h: &mut StateHasher) {
        h.write_u32(state.now);
        h.write_u32(state.room as u32);
        h.write_fx(state.x);
        h.write_u32(u32::from(state.facing_left));
        h.write_u32(state.walked);
        h.write_u32(state.talk.len() as u32);
        for &line in &state.talk {
            h.write_u32(u32::from(line));
        }
        state.writer.hash(h);
        h.write_u32(u32::from(state.transition.is_some()));
        if let Some(swap) = &state.transition {
            swap.cover.hash(h);
            h.write_u32(swap.to as u32);
        }
        for flag in [state.has_tin, state.kettle_on, state.ended] {
            h.write_u32(u32::from(flag));
        }
        state.edges.hash_into(h);
        state.ui.hash_into(h);
    }

    fn draw(state: &TeatimeState, out: &mut DrawList) {
        let room = match state.room {
            Room::Kitchen => sprites::KITCHEN,
            Room::Parlour => sprites::PARLOUR,
        };
        out.push(1, true, sprite(at((0, 0)), (80, 45), room, 0, false, -10));
        match state.room {
            Room::Kitchen => {
                let talking = state.line().is_some_and(|l| {
                    l.speaker == script::Speaker::Bram
                        && !state.writer.done(l.text, Self::TICK_RATE)
                });
                let mouth = if talking {
                    (state.now / 6 % 2) as u16
                } else {
                    0
                };
                out.push(
                    2,
                    true,
                    sprite(
                        at((BRAM_X, FEET_Y)),
                        (8, 12),
                        sprites::BRAM,
                        mouth,
                        false,
                        1,
                    ),
                );
                if state.kettle_on {
                    let puff = (state.now / 8 % 3) as u16;
                    out.push(
                        3,
                        true,
                        sprite(at((47, 31)), (5, 6), sprites::STEAM, puff, false, 2),
                    );
                }
            }
            Room::Parlour if !state.has_tin => {
                out.push(
                    4,
                    true,
                    sprite(pos(TIN_X, 1), (6, 5), sprites::TIN, 0, false, 0),
                );
            }
            Room::Parlour => {}
        }
        let frame = if state.walked == 0 {
            0
        } else {
            (1 + state.walked / 8 % 4) as u16
        };
        out.push(
            5,
            false,
            sprite(
                pos(state.x, FEET_Y),
                (8, 12),
                sprites::IVY,
                frame,
                state.facing_left,
                1,
            ),
        );
    }

    fn view(_state: &TeatimeState) -> View {
        View {
            center: at((0, 0)),
            half_height: Fx::from_int(45),
        }
    }

    fn render(state: &TeatimeState, plan: &mut RenderPlan) {
        if let Some(post) = state.transition.and_then(|s| s.cover.post(state.now)) {
            plan.post(PostStage::Final, post);
        }
    }

    fn ui(state: &TeatimeState, ui: &mut UiTree) {
        ui.begin(&state.ui);
        if let Some(line) = state.line() {
            // The box sits in a top corner clear of what the room is about: the kettle in the kitchen, the clock and
            // the tin in the parlour.
            let corner = match state.room {
                Room::Kitchen => Anchor::TopLeft,
                Room::Parlour => Anchor::TopRight,
            };
            ui.screen(WidgetId::of("line", 0), Place::safe(corner), |n| {
                n.column(|c| {
                    let shown = state.writer.visible(line.text, Self::TICK_RATE);
                    let done = state.writer.done(line.text, Self::TICK_RATE);
                    dialogue_box(c, Some(line.speaker.name()), shown, done);
                })
                .width(Size::Px(BOX_WIDTH));
            });
        } else if state.ended {
            ui.screen(WidgetId::of("end", 0), Place::safe(Anchor::Center), |n| {
                n.column(|c| {
                    c.label("The end").class("heading");
                    c.label("Press Action to watch it again").class("small");
                })
                .class("dialog")
                .padding([16, 24, 16, 24])
                .gap(8);
            });
        }
    }
}
