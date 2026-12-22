//! Video demo: one clip plays as an intro cutscene (Start or Back skips it), then loops on a television in the
//! room and in a corner preview. The game decides from recorded input and its own tick counter what plays; the
//! frame it draws is `ClipMeta::playhead` at that tick, so captures and replays show exactly what a player saw.

use crate::videos::{INTRO, VIDEOS};
use linterna::game::Rgba;
use linterna::prelude::*;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize, schemars::JsonSchema)]
pub struct VideoDemoConfig {
    /// The television's centre, in world units.
    pub television: [i32; 2],
}

impl Default for VideoDemoConfig {
    fn default() -> Self {
        VideoDemoConfig { television: [3, 0] }
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct VideoDemoState {
    pub television: [i32; 2],
    /// The state tick: what `Session::tick_index` says after the last step.
    pub tick: u32,
    /// The tick the clip last started from frame 0.
    pub start: u32,
    /// The intro is over and the clip loops.
    pub attract: bool,
    /// The buttons of the last tick, to act on a press only once.
    pub held: u16,
}

pub struct VideoDemo;

impl Game for VideoDemo {
    type Config = VideoDemoConfig;
    type State = VideoDemoState;
    const NAME: &'static str = "video_demo";
    const TICK_RATE: u32 = 60;

    fn init(config: &VideoDemoConfig, _seed: u32) -> Result<VideoDemoState, ConfigError> {
        for axis in config.television {
            ConfigError::range("television", axis, -16, 16)?;
        }
        Ok(VideoDemoState {
            television: config.television,
            tick: 0,
            start: 0,
            attract: false,
            held: 0,
        })
    }

    fn videos() -> &'static VideoSet {
        &VIDEOS
    }

    fn tick(state: &mut VideoDemoState, inputs: &Inputs, ctx: &mut TickCtx) {
        // Events emitted now apply at the state tick this step produces.
        let at = ctx.tick() + 1;
        state.tick = at;
        let pressed = inputs.players[0].buttons & !state.held;
        state.held = inputs.players[0].buttons;
        let play = |ctx: &mut TickCtx, looping| {
            ctx.video(VideoCmd::Play {
                video: INTRO,
                looping,
            });
        };
        if ctx.tick() == 0 {
            play(ctx, false);
            state.start = at;
        } else if !state.attract {
            let skip = pressed & (buttons::START | buttons::BACK) != 0;
            let length = VIDEOS
                .get(INTRO)
                .map_or(0, |clip| clip.ticks(Self::TICK_RATE));
            if skip || at >= state.start + length {
                // A skip stops the clip first, so it reports no end.
                if skip {
                    ctx.video(VideoCmd::Stop { video: INTRO });
                }
                play(ctx, true);
                (state.start, state.attract) = (at, true);
            }
        } else if pressed & buttons::ACTION != 0 {
            ctx.video(VideoCmd::Seek {
                video: INTRO,
                frame: 0,
            });
            state.start = at;
        }
    }

    fn hash(state: &VideoDemoState, h: &mut StateHasher) {
        h.write_u32(state.tick);
        h.write_u32(state.start);
        h.write_u32(u32::from(state.attract));
        h.write_u32(u32::from(state.held));
    }

    fn draw(state: &VideoDemoState, out: &mut DrawList) {
        let Some(clip) = VIDEOS.get(INTRO) else {
            return;
        };
        let head = clip.playhead(
            state.start,
            0,
            0,
            state.tick,
            Self::TICK_RATE,
            state.attract,
        );
        let video = |center, half: [i32; 2]| DrawItem::Video {
            center,
            half: Vec2Fx::new(Fx::from_int(half[0]), Fx::from_int(half[1])),
            video: INTRO,
            frame: head.frame,
            source: None,
            angle: Angle::ZERO,
            flip_x: false,
            flip_y: false,
            tint: Rgba::rgb(255, 255, 255),
            layer: 1,
        };
        let at = |x: i32, y: i32| WorldPos::from_units(Fx::from_int(x), Fx::from_int(y));
        if !state.attract {
            out.push_in(Space::Screen, 1, true, video(at(640, 360), [640, 360]));
            return;
        }
        let [x, y] = state.television;
        let set = DrawItem::Rect {
            center: at(x, y),
            half: Vec2Fx::new(Fx::from_int(9), Fx::from_int(5)),
            color: Color::Black,
        };
        out.push(1, false, set);
        out.push(2, false, video(at(x, y), [8, 4]));
        out.push_in(Space::Screen, 3, false, video(at(1120, 90), [128, 72]));
    }

    fn view(_: &VideoDemoState) -> View {
        View {
            center: WorldPos::from_units(Fx::ZERO, Fx::ZERO),
            half_height: Fx::from_int(9),
        }
    }
}
