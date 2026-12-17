//! `Puppet`, the smallest game that keeps a skeleton in its state (contract, rule 28): the `layered` fixture as
//! `hero`, walking from the first tick and scripted by player one's buttons, so `skel`'s own tests reach saves,
//! replay queries and the netplay sync test without a game crate.

use super::layered;
use crate::registry::register;
use crate::skeleton::{Skeleton, SkeletonId};
use crate::state::{Blend, TrackPlay};
use fixed::{Fx, WorldPos};
use game::save::SaveGame;
use game::{ConfigError, DrawList, Game, HashState, Inputs, StateHasher, TickCtx, View};
use serde::{Deserialize, Serialize};
use std::sync::OnceLock;

/// Player one's buttons: each acts on the tick it is pressed (and `AIM` also when released).
pub const WALK: u16 = 1;
pub const IDLE: u16 = 2;
pub const HURT: u16 = 4;
pub const AIM: u16 = 8;
pub const FLIP: u16 = 16;

/// The `layered` fixture, leaked once. Only [`SaveGame::prepare`] registers it, as a game's should.
pub fn hero() -> SkeletonId {
    static HERO: OnceLock<SkeletonId> = OnceLock::new();
    *HERO.get_or_init(|| SkeletonId::leak(layered()))
}

/// A puppet's state: the skeleton and the buttons held on the last tick.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PuppetState {
    pub hero: Skeleton,
    pub held: u16,
}

/// The game; its config is `()`.
pub struct Puppet;

fn play(looping: bool, mix_ticks: u32) -> TrackPlay {
    TrackPlay {
        looping,
        mix_ticks,
        ..TrackPlay::default()
    }
}

impl Game for Puppet {
    type Config = ();
    type State = PuppetState;
    const NAME: &'static str = "skel_puppet";
    const TICK_RATE: u32 = 60;

    fn init(_config: &(), _seed: u32) -> Result<PuppetState, ConfigError> {
        let id = hero();
        let mut hero = Skeleton::new(id, 0, Self::TICK_RATE, 0);
        if let Some(walk) = id.data().animation("walk") {
            hero.set(0, walk, play(true, 0));
        }
        Ok(PuppetState { hero, held: 0 })
    }

    fn tick(state: &mut PuppetState, inputs: &Inputs, ctx: &mut TickCtx) {
        let buttons = inputs.players[0].buttons;
        let (pressed, released) = (buttons & !state.held, state.held & !buttons);
        state.held = buttons;
        let data = state.hero.data().data();
        let hero = &mut state.hero;
        for (bit, name, looping) in [
            (WALK, "walk", true),
            (IDLE, "idle", true),
            (HURT, "hurt", false),
        ] {
            if let (true, Some(a)) = (pressed & bit != 0, data.animation(name)) {
                hero.set(0, a, play(looping, 8));
            }
        }
        if let (true, Some(walk)) = (pressed & HURT != 0, data.animation("walk")) {
            hero.queue(0, walk, play(true, 8));
        }
        if let (true, Some(aim)) = (pressed & AIM != 0, data.animation("aim")) {
            let blend = Blend::Add;
            hero.set(
                1,
                aim,
                TrackPlay {
                    blend,
                    weight: Fx(32768),
                    ..play(true, 6)
                },
            );
        }
        if released & AIM != 0 {
            hero.clear(1, 6);
        }
        if pressed & FLIP != 0 {
            hero.set_flip(!hero.flip_x, hero.flip_y);
        }
        hero.update(ctx);
    }

    fn hash(state: &PuppetState, h: &mut StateHasher) {
        h.write_u32(u32::from(state.held));
        state.hero.hash(h);
    }

    fn draw(state: &PuppetState, out: &mut DrawList) {
        state
            .hero
            .draw_bones(&state.hero.pose(), WorldPos::default(), 1, out);
    }

    fn view(_state: &PuppetState) -> View {
        View {
            center: WorldPos::default(),
            half_height: Fx(4 * 65536),
        }
    }
}

impl SaveGame for Puppet {
    fn prepare() {
        register(hero());
    }
}
