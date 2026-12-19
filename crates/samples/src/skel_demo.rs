//! A skeletal animation preview (skeletal animation contract, rule 28): one skeleton walking, aiming on an upper
//! layer, reaching with IK and firing `step` events. The x axis turns it to face left or right, Action plays the
//! hurt animation with walking queued after it, and Secondary toggles the aim layer. The skeleton is drawn as its
//! bones, since its fixture names no sprites in this crate's atlas.

use linterna::prelude::*;
use linterna::skel::{Blend, SkeletonData, register};
use serde::{Deserialize, Serialize};
use std::sync::OnceLock;

#[derive(Clone, Debug, Serialize, Deserialize, schemars::JsonSchema)]
pub struct SkelDemoConfig {
    /// Whether the arm reaches for a target that rises and falls (IK).
    pub reach: bool,
}

impl Default for SkelDemoConfig {
    fn default() -> Self {
        SkelDemoConfig { reach: true }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SkelDemoState {
    pub config: SkelDemoConfig,
    pub hero: Skeleton,
    /// Player one's buttons on the last tick.
    pub held: u16,
}

/// The demo's skeleton, read and registered once.
pub fn hero() -> SkeletonId {
    static HERO: OnceLock<SkeletonId> = OnceLock::new();
    *HERO.get_or_init(|| {
        let text = include_str!("../skel_demo.skel.json");
        let data = SkeletonData::from_json(text, &|_| true).expect("the demo skeleton is valid");
        let id = SkeletonId::leak(data);
        register(id);
        id
    })
}

pub struct SkelDemo;

fn looping(mix_ticks: u32) -> TrackPlay {
    TrackPlay {
        looping: true,
        mix_ticks,
        ..TrackPlay::default()
    }
}

/// The reach target's height: up and down by two units over 120 ticks.
fn reach_y(tick: u32) -> Fx {
    let phase = (tick % 120) as i32;
    let up = if phase < 60 { phase } else { 120 - phase };
    Fx(Fx::ONE.raw() / 2 + up * Fx::ONE.raw() / 30)
}

impl Game for SkelDemo {
    type Config = SkelDemoConfig;
    type State = SkelDemoState;
    const NAME: &'static str = "skel_demo";
    const TICK_RATE: u32 = 60;

    fn init(config: &SkelDemoConfig, _seed: u32) -> Result<SkelDemoState, ConfigError> {
        let id = hero();
        let mut hero = Skeleton::new(id, 0, Self::TICK_RATE, 0);
        if let Some(walk) = id.data().animation("walk") {
            hero.set(0, walk, looping(0));
        }
        let config = config.clone();
        Ok(SkelDemoState {
            config,
            hero,
            held: 0,
        })
    }

    fn tick(state: &mut SkelDemoState, inputs: &Inputs, ctx: &mut TickCtx) {
        let input = inputs.players[0];
        let pressed = input.buttons & !state.held;
        state.held = input.buttons;
        let hero = &mut state.hero;
        let data = hero.data().data();
        if input.axis[0] != 0 {
            hero.set_flip(input.axis[0] < 0, false);
        }
        if let (true, Some(hurt), Some(walk)) = (
            pressed & buttons::ACTION != 0,
            data.animation("hurt"),
            data.animation("walk"),
        ) {
            hero.set(
                0,
                hurt,
                TrackPlay {
                    mix_ticks: 6,
                    ..TrackPlay::default()
                },
            );
            hero.queue(0, walk, looping(8));
        }
        if let (true, Some(aim)) = (pressed & buttons::SECONDARY != 0, data.animation("aim")) {
            if hero
                .anim()
                .tracks
                .get(1)
                .is_some_and(|t| t.current.is_some())
            {
                hero.clear(1, 8);
            } else {
                hero.set(
                    1,
                    aim,
                    TrackPlay {
                        blend: Blend::Add,
                        ..looping(8)
                    },
                );
            }
        }
        if let Some(reach) = data.ik_constraint("reach") {
            let target = state
                .config
                .reach
                .then(|| Vec2Fx::new(Fx(98304), reach_y(ctx.tick())));
            hero.set_ik_target(reach, target);
        }
        hero.update(ctx);
    }

    fn hash(state: &SkelDemoState, h: &mut StateHasher) {
        h.write_u32(u32::from(state.config.reach));
        h.write_u32(u32::from(state.held));
        state.hero.hash(h);
    }

    fn draw(state: &SkelDemoState, out: &mut DrawList) {
        let at = WorldPos::from_units(Fx::ZERO, Fx(-Fx::ONE.raw()));
        state.hero.draw_bones(&state.hero.pose(), at, 1, out);
    }

    fn view(_state: &SkelDemoState) -> View {
        View {
            center: WorldPos::from_units(Fx::ZERO, Fx::ONE),
            half_height: Fx(3 * Fx::ONE.raw()),
        }
    }
}
