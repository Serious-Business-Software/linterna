//! Juice lab: a tiny brawler for feeling what each game-feel effect adds. One boxer, three sparring bots, punches
//! with knockback; the effects start off and switch on one at a time with the number keys.
//!
//! Where each effect lives, and why:
//!
//! - Hit stop and slow motion change which ticks the fight runs on, so they are simulation. Switching one takes
//!   effect at the next round, whose [`Rules`] are fixed when it starts and are hashed and recorded with it.
//! - Screen shake, the hit flash, sparks, the CRT finish and bloom only change what is drawn. The fight always
//!   keeps their bookkeeping (camera trauma, a flash timer, a spark emitter), and `draw`, `view` and `render` use it
//!   or not. Their switches are in the state, because the session's state is the only thing drawing reads, but
//!   no part of the fight reads them, so a round plays and hashes the same with any of them on or off.
//!
//! Every round records its pads. R replays the last finished round from that recording on a fresh arena, live,
//! and shows whether it reached the recorded round hash.

pub mod arena;
pub mod hud;
mod look;

use arena::{Arena, Pad, Rules};
use linterna::fixed::rand;
use linterna::prelude::*;
use serde::{Deserialize, Serialize};

pub use look::{FLASH, SHADERS};

/// The keys: player one moves with WASD or the arrows, punches with Space or J, starts a new round with Enter and
/// replays with R; keys 1 to 7 are player two's seven buttons, which switch the effects, and 0 is player three's
/// action button, which switches them all. Parse it with `linterna::bindings::ActionMap::from_json`.
pub const BINDINGS: &str = r#"{"deadzone":0.25,"players":[
  {"move_up":["key:KeyW","key:ArrowUp","pad:DPadUp"],"move_down":["key:KeyS","key:ArrowDown","pad:DPadDown"],
   "move_left":["key:KeyA","key:ArrowLeft","pad:DPadLeft"],"move_right":["key:KeyD","key:ArrowRight","pad:DPadRight"],
   "action":["key:Space","key:KeyJ","pad:South"],"start":["key:Enter","key:NumpadEnter","pad:Start"],
   "interact":["key:KeyR","pad:North"]},
  {"action":["key:Digit1"],"secondary":["key:Digit2"],"start":["key:Digit3"],"back":["key:Digit4"],
   "run":["key:Digit5"],"interact":["key:Digit6"],"sleep":["key:Digit7"]},
  {"action":["key:Digit0"]}
]}"#;

/// The switchable effects; also the config, so a run can start with some on (`--set /crt=true`).
#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema,
)]
#[serde(default)]
pub struct Effects {
    pub hit_stop: bool,
    pub shake: bool,
    pub flash: bool,
    pub slow_motion: bool,
    pub particles: bool,
    pub crt: bool,
    pub bloom: bool,
}

/// Each effect's name, in key order: key 1 switches the first.
pub const EFFECT_NAMES: [&str; 7] = [
    "Hit stop",
    "Screen shake",
    "Hit flash",
    "Slow motion",
    "Particles",
    "CRT",
    "Bloom",
];

/// The buttons that switch the effects, in key order: player two's seven buttons, which the bindings put on keys
/// 1 to 7. Player three's action button (key 0) switches them all.
pub const SWITCHES: [u16; 7] = [
    buttons::ACTION,
    buttons::SECONDARY,
    buttons::START,
    buttons::BACK,
    buttons::RUN,
    buttons::INTERACT,
    buttons::SLEEP,
];

impl Effects {
    /// Every effect on.
    pub const ALL: Effects = Effects {
        hit_stop: true,
        shake: true,
        flash: true,
        slow_motion: true,
        particles: true,
        crt: true,
        bloom: true,
    };

    fn slot(&mut self, n: usize) -> &mut bool {
        match n {
            0 => &mut self.hit_stop,
            1 => &mut self.shake,
            2 => &mut self.flash,
            3 => &mut self.slow_motion,
            4 => &mut self.particles,
            5 => &mut self.crt,
            _ => &mut self.bloom,
        }
    }

    /// Whether the `n`th effect, in key order, is on.
    pub fn get(mut self, n: usize) -> bool {
        *self.slot(n)
    }

    /// Switches the `n`th effect, in key order.
    pub fn toggle(&mut self, n: usize) {
        let on = self.slot(n);
        *on = !*on;
    }

    /// Whether the `n`th effect is a round rule, taking effect at the next round.
    pub fn is_rule(n: usize) -> bool {
        n == 0 || n == 3
    }

    /// The rules a round started now plays with.
    pub fn rules(self) -> Rules {
        Rules {
            hit_stop: self.hit_stop,
            slow_motion: self.slow_motion,
        }
    }
}

/// A finished round: everything needed to play it again, and the hash it ended on.
#[derive(Clone, Debug, Serialize)]
pub struct Recording {
    pub round: u32,
    pub rules: Rules,
    pub seed: u32,
    /// One packed [`Pad`] per tick.
    pub pads: Vec<u8>,
    pub hash: String,
}

/// The last round playing again from its recording.
#[derive(Clone, Copy, Debug, Serialize)]
pub struct Replay {
    /// Recorded ticks played so far.
    pub at: usize,
    /// Once every tick has played: whether the replay reached the recorded hash.
    pub matched: Option<bool>,
}

#[derive(Clone, Debug, Serialize)]
pub struct JuiceState {
    pub effects: Effects,
    pub seed: u32,
    pub round: u32,
    /// The round shown: the live one, or the replay while one runs.
    pub arena: Arena,
    /// The live round's pads so far.
    pub pads: Vec<u8>,
    pub last: Option<Recording>,
    pub replay: Option<Replay>,
    pub edges: ButtonEdges,
}

impl JuiceState {
    fn new_round(&mut self) {
        self.round += 1;
        let seed = rand(self.seed, self.round, 0, 0);
        self.arena = Arena::new(self.effects.rules(), seed);
        self.pads.clear();
        self.replay = None;
    }

    fn start_replay(&mut self) {
        if let Some(last) = &self.last {
            self.arena = Arena::new(last.rules, last.seed);
            self.replay = Some(Replay {
                at: 0,
                matched: None,
            });
        }
    }

    /// One tick of the replay: the next recorded pad, and the verdict after the last.
    fn replay_tick(&mut self) {
        let (Some(last), Some(replay)) = (&self.last, &mut self.replay) else {
            return;
        };
        if let Some(&pad) = last.pads.get(replay.at) {
            self.arena.step(Pad::unpack(pad));
            replay.at += 1;
        }
        if replay.at == last.pads.len() && replay.matched.is_none() {
            replay.matched = Some(self.arena.round_hash().to_hex() == last.hash);
        }
    }
}

pub struct JuiceLab;

impl Game for JuiceLab {
    type Config = Effects;
    type State = JuiceState;
    const NAME: &'static str = "juice";
    const TICK_RATE: u32 = 60;

    fn init(config: &Effects, seed: u32) -> Result<JuiceState, ConfigError> {
        let mut state = JuiceState {
            effects: *config,
            seed,
            round: 0,
            arena: Arena::new(config.rules(), seed),
            pads: Vec::new(),
            last: None,
            replay: None,
            edges: ButtonEdges::default(),
        };
        state.new_round();
        Ok(state)
    }

    fn tick(state: &mut JuiceState, inputs: &Inputs, _ctx: &mut TickCtx) {
        state.edges.update(inputs);
        for (n, button) in SWITCHES.into_iter().enumerate() {
            if state.edges.pressed(1, button) {
                state.effects.toggle(n);
            }
        }
        if state.edges.pressed(2, buttons::ACTION) {
            let all = state.effects == Effects::ALL;
            state.effects = if all {
                Effects::default()
            } else {
                Effects::ALL
            };
        }
        if state.edges.pressed(0, buttons::START) {
            state.new_round();
        } else if state.edges.pressed(0, buttons::INTERACT) {
            state.start_replay();
        }
        if state.replay.is_some() {
            state.replay_tick();
        } else if !state.arena.over {
            let pad = Pad::from_input(inputs.players[0]);
            state.pads.push(pad.pack());
            state.arena.step(pad);
            if state.arena.over {
                state.last = Some(Recording {
                    round: state.round,
                    rules: state.arena.rules,
                    seed: state.arena.seed,
                    pads: std::mem::take(&mut state.pads),
                    hash: state.arena.round_hash().to_hex(),
                });
            }
        }
    }

    /// Everything, the effect switches included: they are state like the rest, though the fight never reads them.
    fn hash(state: &JuiceState, h: &mut StateHasher) {
        let effects = state.effects;
        for n in 0..EFFECT_NAMES.len() {
            h.write(&effects.get(n));
        }
        h.write_u32(state.seed);
        h.write_u32(state.round);
        state.arena.hash(h);
        h.write(&state.pads);
        if let Some(last) = &state.last {
            h.write(&(last.round, last.rules.hit_stop, last.rules.slow_motion));
            h.write(&(last.seed, &last.pads, &last.hash));
        }
        h.write(&state.replay.map(|r| (r.at, r.matched)));
        state.edges.hash_into(h);
    }

    fn draw(state: &JuiceState, out: &mut DrawList) {
        look::draw(state, out);
    }

    fn view(state: &JuiceState) -> View {
        look::view(state)
    }

    fn render(state: &JuiceState, plan: &mut RenderPlan) {
        look::render(state, plan);
    }

    fn shaders() -> &'static [ShaderSource] {
        SHADERS
    }
}
