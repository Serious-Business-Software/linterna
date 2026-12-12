//! Knockabout: a 2.5D arena brawler built on the Juice lab's fight. Four brawlers, two stages, an announcer, music
//! and sound; see `assets/brawl/DESIGN.md`.
//!
//! The game keeps Juice lab's effect switches on keys 1 to 7 (0 for all), with hit stop, screen shake, sparks and
//! slow motion on the deciding knockout on from the start. Hit stop and slow motion are round rules; the rest only
//! change what is drawn. After a match, R replays its last round from the recorded pads and shows whether it reached
//! the recorded hash.

pub mod cpu;
pub mod effects;
pub mod fight;
pub mod flow;
pub mod hud;
pub mod look;
pub mod roster;
pub mod rules;
pub mod sounds;

pub use effects::{EFFECT_NAMES, Effects, FLASH, SHADERS, SWITCHES};
use flow::BrawlState;
use linterna::prelude::*;

/// The keys: player one moves with WASD, jabs with F or Space and throws a heavy with G; player two moves with
/// the arrows, jabs with K and throws a heavy with L. Alone against the CPU either set plays. Enter confirms,
/// Backspace goes back, R replays the last round, keys 1 to 7 switch the effects and 0 switches them all.
pub const BINDINGS: &str = r#"{"deadzone":0.25,"players":[
  {"move_up":["key:KeyW","pad:DPadUp"],"move_down":["key:KeyS","pad:DPadDown"],
   "move_left":["key:KeyA","pad:DPadLeft"],"move_right":["key:KeyD","pad:DPadRight"],
   "action":["key:KeyF","key:Space","pad:South"],"secondary":["key:KeyG","pad:West"],
   "start":["key:Enter","key:NumpadEnter","pad:Start"],"back":["key:Backspace","pad:East"],
   "interact":["key:KeyR","pad:North"]},
  {"move_up":["key:ArrowUp","pad:DPadUp"],"move_down":["key:ArrowDown","pad:DPadDown"],
   "move_left":["key:ArrowLeft","pad:DPadLeft"],"move_right":["key:ArrowRight","pad:DPadRight"],
   "action":["key:KeyK","pad:South"],"secondary":["key:KeyL","pad:West"],
   "start":["pad:Start"],"back":["pad:East"]},
  {"action":["key:Digit1"],"secondary":["key:Digit2"],"start":["key:Digit3"],"back":["key:Digit4"],
   "run":["key:Digit5"],"interact":["key:Digit6"],"sleep":["key:Digit7"]},
  {"action":["key:Digit0"]}
]}"#;

/// The effects a match starts with, as a polished game would have them: hit stop, screen shake, sparks, and slow
/// motion on the knockout that decides a match.
pub const DEFAULT: Effects = Effects {
    hit_stop: true,
    shake: true,
    flash: false,
    slow_motion: true,
    particles: true,
    crt: false,
    bloom: false,
};

/// The view of the stage: 240 art pixels high, three screen pixels to one, showing the deck and the sky above it.
pub fn stage_view(cam_x: Fx) -> View {
    View {
        center: WorldPos::from_units(cam_x, Fx::from_int(-15)),
        half_height: Fx::from_int(120),
    }
}

pub struct Knockabout;

impl Game for Knockabout {
    type Config = Effects;
    type State = BrawlState;
    const NAME: &'static str = "knockabout";
    const TICK_RATE: u32 = roster::TICK_RATE;

    fn init(config: &Effects, seed: u32) -> Result<BrawlState, ConfigError> {
        Ok(BrawlState::new(*config, seed))
    }

    fn tick(state: &mut BrawlState, inputs: &Inputs, ctx: &mut TickCtx) {
        state.tick(inputs, ctx);
    }

    fn hash(state: &BrawlState, h: &mut StateHasher) {
        state.hash(h);
    }

    fn draw(state: &BrawlState, out: &mut DrawList) {
        look::draw(state, out);
        hud::draw(state, out);
    }

    fn view(state: &BrawlState) -> View {
        look::view(state)
    }

    fn render(state: &BrawlState, plan: &mut RenderPlan) {
        look::render(state, plan);
    }

    fn shaders() -> &'static [ShaderSource] {
        SHADERS
    }

    fn background(_state: &BrawlState) -> Option<Color> {
        Some(Color::Black)
    }
}
