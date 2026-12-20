//! Dodge: a top-down game of staying alive. Chasers spawn at the arena's edge and home in on the player; the score
//! is the number of ticks survived. A content pack may retune it (`dodge/tuning.json`) and carry mods, which see
//! the facts of [`DODGE_MODS`] and may ask for more chasers (`crates/samples/packs/dodge-tougher` is an example).

use crate::sprites::{DODGE_CHASER, DODGE_FLOOR, DODGE_PLAYER};
use linterna::game::content::ContentSet;
use linterna::game::launch::LaunchContext;
use linterna::game::serde_fx;
use linterna::mods::{ModApi, ModHost, ModView};
use linterna::prelude::*;
use serde::{Deserialize, Serialize};
use std::sync::LazyLock;

/// What Dodge offers its mods.
pub static DODGE_MODS: LazyLock<ModApi> = LazyLock::new(|| {
    ModApi::new(1)
        .hook("on_tick", &[], false, "Every tick while the player is alive, before the chasers move.")
        .fact("survived", "Ticks survived so far.")
        .fact("player_x", "The player's x, in whole units from the arena's center.")
        .fact("player_y", "The player's y, in whole units from the arena's center.")
        .fact("chasers", "How many chasers are in the arena.")
        .command(
            "spawn",
            &["side", "along"],
            "One more chaser: side 0 top, 1 bottom, 2 right, 3 left; along is its place on that edge in whole \
             units from the middle (clamped to the arena). Ignored past 64 chasers.",
        )
});

/// The most chasers mods may bring into the arena.
const MOD_CHASER_CAP: usize = 64;

/// A pack's retuning (`dodge/tuning.json`): each field replaces the config's.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Tuning {
    #[serde(default, with = "serde_fx::option")]
    chaser_speed: Option<Fx>,
    #[serde(default, with = "serde_fx::option")]
    player_speed: Option<Fx>,
    spawn_every: Option<u32>,
}

#[derive(Clone, Debug, Serialize, Deserialize, schemars::JsonSchema)]
pub struct DodgeConfig {
    /// Half the arena's width and height, in world units.
    pub half_width: i32,
    pub half_height: i32,
    /// Player and chaser speeds in units per tick, as raw Q16.16 (`65536` is one unit).
    #[serde(with = "serde_fx")]
    #[schemars(with = "i32")]
    pub player_speed: Fx,
    #[serde(with = "serde_fx")]
    #[schemars(with = "i32")]
    pub chaser_speed: Fx,
    /// A new chaser appears every this many ticks.
    pub spawn_every: u32,
}

impl Default for DodgeConfig {
    fn default() -> Self {
        DodgeConfig {
            half_width: 16,
            half_height: 10,
            player_speed: Fx(Fx::ONE.raw() / 6),
            chaser_speed: Fx(Fx::ONE.raw() / 14),
            spawn_every: 45,
        }
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct DodgeState {
    pub config: DodgeConfig,
    #[serde(with = "linterna::game::serde_pos")]
    pub player: WorldPos,
    pub chasers: Vec<Chaser>,
    pub alive: bool,
    pub survived: u32,
    pub spawned: u32,
    /// The mods of the session's content packs (none without packs, when it is not serialized at all).
    #[serde(skip_serializing_if = "ModHost::is_empty")]
    pub mods: ModHost,
}

#[derive(Clone, Debug, Serialize)]
pub struct Chaser {
    #[serde(with = "linterna::game::serde_pos")]
    pub pos: WorldPos,
}

const HALF: Fx = Fx(Fx::ONE.raw() / 2);
/// Squared raw distance at which a chaser catches the player (0.9 units).
const CATCH_SQ: u64 = (Fx::ONE.raw() as u64 * 9 / 10).pow(2);

fn origin() -> WorldPos {
    WorldPos::from_units(Fx::ZERO, Fx::ZERO)
}

pub struct Dodge;

impl Dodge {
    fn fresh(config: &DodgeConfig) -> DodgeState {
        DodgeState {
            config: config.clone(),
            player: origin(),
            chasers: Vec::new(),
            alive: true,
            survived: 0,
            spawned: 0,
            mods: ModHost::none(),
        }
    }

    fn spawn_at(state: &mut DodgeState, side: i64, along: i64) {
        let (w, h) = (state.config.half_width, state.config.half_height);
        let along = |half: i32| Fx::from_int(along.clamp(i64::from(-half), i64::from(half)) as i32);
        let spot = match side {
            0 => Vec2Fx::new(along(w), Fx::from_int(h)),
            1 => Vec2Fx::new(along(w), Fx::from_int(-h)),
            2 => Vec2Fx::new(Fx::from_int(w), along(h)),
            3 => Vec2Fx::new(Fx::from_int(-w), along(h)),
            _ => return,
        };
        if state.chasers.len() < MOD_CHASER_CAP {
            state.chasers.push(Chaser {
                pos: origin() + spot,
            });
        }
    }

    /// Lets the mods act, then applies their commands with Dodge's own checks.
    fn run_mods(state: &mut DodgeState, ctx: &mut TickCtx) {
        if state.mods.is_empty() {
            return;
        }
        let api = &*DODGE_MODS;
        let mut view = ModView::new(api);
        let offset = state.player - origin();
        let whole = |v: Fx| i64::from(v.raw() >> 16);
        let facts = [i64::from(state.survived), whole(offset.x), whole(offset.y)];
        for (i, value) in facts
            .into_iter()
            .chain([state.chasers.len() as i64])
            .enumerate()
        {
            view.set_fact(i, value);
        }
        for command in state.mods.call(api, ctx, "on_tick", &[], &view).commands {
            Dodge::spawn_at(state, command.args[0], command.args[1]);
        }
    }

    fn spawn(state: &mut DodgeState, ctx: &TickCtx) {
        let (w, h) = (state.config.half_width, state.config.half_height);
        let along = |r: u32, half: i32| Fx::from_int((r % (2 * half as u32 + 1)) as i32 - half);
        let r = ctx.rand(1, state.spawned);
        let spot = match r % 4 {
            0 => Vec2Fx::new(along(r >> 2, w), Fx::from_int(h)),
            1 => Vec2Fx::new(along(r >> 2, w), Fx::from_int(-h)),
            2 => Vec2Fx::new(Fx::from_int(w), along(r >> 2, h)),
            _ => Vec2Fx::new(Fx::from_int(-w), along(r >> 2, h)),
        };
        state.chasers.push(Chaser {
            pos: origin() + spot,
        });
        state.spawned += 1;
    }
}

impl Game for Dodge {
    type Config = DodgeConfig;
    type State = DodgeState;
    const NAME: &'static str = "dodge";
    const VERSION: &'static str = env!("CARGO_PKG_VERSION");
    const TICK_RATE: u32 = 60;

    fn init(config: &DodgeConfig, _seed: u32) -> Result<DodgeState, ConfigError> {
        let bad = |field: &str, problem: &str| ConfigError::Invalid {
            field: field.into(),
            problem: problem.into(),
        };
        if !(2..=200).contains(&config.half_width) || !(2..=200).contains(&config.half_height) {
            return Err(bad("half_width", "the arena's half sizes must be 2 to 200"));
        }
        if config.player_speed <= Fx::ZERO || config.chaser_speed <= Fx::ZERO {
            return Err(bad("player_speed", "speeds must be positive"));
        }
        if config.spawn_every == 0 {
            return Err(bad("spawn_every", "must be at least 1"));
        }
        Ok(Dodge::fresh(config))
    }

    /// Applies a pack's `dodge/tuning.json` to the config and loads its mods.
    fn init_content(
        config: &DodgeConfig,
        seed: u32,
        _: Option<&LaunchContext>,
        content: &ContentSet,
    ) -> Result<DodgeState, ConfigError> {
        let bad = |problem: String| ConfigError::Invalid {
            field: "dodge/tuning.json".into(),
            problem,
        };
        let mut config = config.clone();
        if let Some(t) = content
            .json::<Tuning>("dodge/tuning.json")
            .map_err(|e| bad(e.to_string()))?
        {
            config.chaser_speed = t.chaser_speed.unwrap_or(config.chaser_speed);
            config.player_speed = t.player_speed.unwrap_or(config.player_speed);
            config.spawn_every = t.spawn_every.unwrap_or(config.spawn_every);
        }
        let mut state = Dodge::init(&config, seed)?;
        state.mods = ModHost::new(&DODGE_MODS, content);
        Ok(state)
    }

    fn tick(state: &mut DodgeState, inputs: &Inputs, ctx: &mut TickCtx) {
        let input = inputs.players[0];
        if !state.alive {
            if input.buttons & buttons::ACTION != 0 {
                let mods = std::mem::take(&mut state.mods);
                *state = Dodge::fresh(&state.config);
                state.mods = mods;
            }
            return;
        }
        let axis = Vec2Fx::new(
            Fx::from_int(i32::from(input.axis[0])),
            Fx::from_int(i32::from(input.axis[1])),
        );
        let moved =
            (state.player - origin()) + axis.normalize_or_zero() * state.config.player_speed;
        let limit = |half: i32| Fx::from_int(half) - HALF;
        let (w, h) = (
            limit(state.config.half_width),
            limit(state.config.half_height),
        );
        state.player = origin() + Vec2Fx::new(moved.x.clamp(-w, w), moved.y.clamp(-h, h));

        if state.survived.is_multiple_of(state.config.spawn_every) {
            Dodge::spawn(state, ctx);
        }
        Dodge::run_mods(state, ctx);
        for chaser in &mut state.chasers {
            let toward = (state.player - chaser.pos).normalize_or_zero();
            chaser.pos += toward * state.config.chaser_speed;
            if (state.player - chaser.pos).length_sq_raw() < CATCH_SQ {
                state.alive = false;
            }
        }
        state.survived += 1;
    }

    fn hash(state: &DodgeState, h: &mut StateHasher) {
        h.write_pos(state.player);
        h.write_u32(state.chasers.len() as u32);
        for chaser in &state.chasers {
            h.write_pos(chaser.pos);
        }
        h.write_u32(u32::from(state.alive));
        h.write_u32(state.survived);
        h.write_u32(state.spawned);
        HashState::hash(&state.mods, h);
    }

    fn draw(state: &DodgeState, out: &mut DrawList) {
        let (w, h) = (state.config.half_width, state.config.half_height);
        let half = Vec2Fx::new(HALF, HALF);
        let mut id = 1000;
        for y in -h..h {
            for x in -w..w {
                let center = origin() + Vec2Fx::new(Fx::from_int(x) + HALF, Fx::from_int(y) + HALF);
                out.push(
                    id,
                    true,
                    crate::sprite(center, half, DODGE_FLOOR, 0, false, -1),
                );
                id += 1;
            }
        }
        let step = (state.survived / 8 % 2) as u16;
        let mut player = crate::sprite(state.player, half, DODGE_PLAYER, step, false, 1);
        if let (false, DrawItem::Sprite { tint, frame, .. }) = (state.alive, &mut player) {
            (*tint, *frame) = (Color::Gray, 0);
        }
        out.push(1, false, player);
        for (i, chaser) in state.chasers.iter().enumerate() {
            let wobble = ((state.survived / 6 + i as u32) % 2) as u16;
            let item = crate::sprite(chaser.pos, half, DODGE_CHASER, wobble, false, 2);
            out.push(2 + i as u32, false, item);
        }
        let top = origin() + Vec2Fx::new(Fx::ZERO, Fx::from_int(h + 2));
        let score = DrawItem::Number {
            pos: top,
            value: state.survived / Dodge::TICK_RATE,
            digit_height: Fx::ONE,
            color: Color::Yellow,
        };
        out.push(u32::MAX, false, score);
    }

    fn view(state: &DodgeState) -> View {
        View {
            center: origin(),
            half_height: Fx::from_int(state.config.half_height + 4),
        }
    }
}
