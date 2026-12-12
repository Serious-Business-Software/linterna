#![forbid(unsafe_code)]
//! A small physics playground running the fixed-point solver: each scene showcases one knob.

pub mod draw;
pub mod scenes;

use fixed::Fx;
use game::{Color, ConfigError, DrawList, Game, Inputs, StateHasher, TickCtx, View, WorldPos};
use physics::PhysicsWorld;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Fixed ticks per second.
pub const TICK_RATE: u32 = 60;

/// How many recent positions each ball's trail keeps, sampled every [`TRAIL_EVERY`] ticks.
pub const TRAIL_LEN: usize = 45;
/// Ticks between trail samples.
pub const TRAIL_EVERY: u32 = 2;

/// The scene shown by the page.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum Scene {
    #[default]
    Drop,
    Bounce,
    Slide,
    Stack,
    Bullet,
    Walker,
}

impl Scene {
    /// Every scene, in the order the page shows them.
    pub const PLAYABLE: [Scene; 6] = [
        Scene::Drop,
        Scene::Bounce,
        Scene::Slide,
        Scene::Stack,
        Scene::Bullet,
        Scene::Walker,
    ];

    pub const fn name(self) -> &'static str {
        match self {
            Scene::Drop => "drop",
            Scene::Bounce => "bounce",
            Scene::Slide => "slide",
            Scene::Stack => "stack",
            Scene::Bullet => "bullet",
            Scene::Walker => "walker",
        }
    }

    pub const fn code(self) -> u32 {
        match self {
            Scene::Drop => 1,
            Scene::Bounce => 2,
            Scene::Slide => 3,
            Scene::Stack => 4,
            Scene::Bullet => 5,
            Scene::Walker => 6,
        }
    }
}

/// The playground config. Times are seconds, distances world units, percentages 0 to 100.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, default)]
pub struct PlaygroundConfig {
    pub scene: Scene,
    pub gravity: i32,
    pub bounciness: i32,
    pub friction: i32,
    pub ball_speed: i32,
    pub step_height: i32,
    /// The `fixed` physics revision the scenes run on. New configs use the latest; a config without
    /// this field, as every replay recorded before PF-6 is, keeps revision 1, the behavior it was
    /// recorded with.
    #[serde(default = "recorded_physics_revision")]
    pub physics_revision: u32,
}

fn recorded_physics_revision() -> u32 {
    1
}

impl Default for PlaygroundConfig {
    fn default() -> PlaygroundConfig {
        PlaygroundConfig {
            scene: Scene::Drop,
            gravity: 10,
            bounciness: 60,
            friction: 40,
            ball_speed: 40,
            step_height: 10,
            physics_revision: physics::FIXED_REVISION_LATEST,
        }
    }
}

pub(crate) fn invalid(field: &str, problem: impl ToString) -> ConfigError {
    ConfigError::Invalid {
        field: field.into(),
        problem: problem.to_string(),
    }
}

fn check_range(field: &str, value: i32, min: i32, max: i32) -> Result<(), ConfigError> {
    if (min..=max).contains(&value) {
        Ok(())
    } else {
        Err(invalid(field, format!("must be from {min} to {max}")))
    }
}

fn validate(config: &PlaygroundConfig) -> Result<(), ConfigError> {
    check_range("gravity", config.gravity, 0, 30)?;
    check_range("bounciness", config.bounciness, 0, 100)?;
    check_range("friction", config.friction, 0, 100)?;
    check_range("ball_speed", config.ball_speed, 0, 200)?;
    check_range("step_height", config.step_height, 0, 20)?;
    let latest = physics::FIXED_REVISION_LATEST;
    if !(1..=latest).contains(&config.physics_revision) {
        return Err(invalid(
            "physics_revision",
            format!("must be from 1 to {latest}"),
        ));
    }
    Ok(())
}

/// The playground state, including the committed physics checkpoint.
#[derive(Clone, Serialize)]
pub struct PlaygroundState {
    pub config: PlaygroundConfig,
    pub seed: u32,
    pub tick: u32,
    pub world: PhysicsWorld,
    /// The first tick the drop ball touched the floor.
    pub first_contact_tick: Option<u32>,
    /// Whether each bounce ball has started its first rebound.
    pub bounce_landed: [bool; 5],
    /// The highest centre each bounce ball reached after its first rebound, in raw Q16.16.
    pub bounce_peak_raw: [i32; 5],
    /// The walker's current direction, -1 or 1.
    pub walker_dir: i32,
    /// The furthest right the walker has reached, in raw Q16.16.
    pub walker_max_x_raw: i32,
    /// Recent ball centres for the drop and bounce trails, oldest first, as raw Q16.16 offsets from the origin.
    pub trails: [Vec<[i32; 2]>; 5],
}

/// The bodies whose trails a scene keeps: the drop ball, or the five bounce balls.
fn trailed(scene: Scene) -> &'static [u64] {
    match scene {
        Scene::Drop => &[2],
        Scene::Bounce | Scene::Bullet => &[2, 3, 4, 5, 6],
        _ => &[],
    }
}

fn sample_trails(state: &mut PlaygroundState) {
    if !state.tick.is_multiple_of(TRAIL_EVERY) {
        return;
    }
    let origin = WorldPos::from_units(Fx::ZERO, Fx::ZERO);
    for (index, id) in trailed(state.config.scene).iter().enumerate() {
        if let Some(body) = state.world.body(physics::BodyId(*id)) {
            let at = origin.delta_to(body.pose.position);
            let trail = &mut state.trails[index];
            if trail.len() == TRAIL_LEN {
                trail.remove(0);
            }
            trail.push([at.x.raw(), at.y.raw()]);
        }
    }
}

pub struct Playground;

impl Game for Playground {
    type Config = PlaygroundConfig;
    type State = PlaygroundState;
    const NAME: &'static str = "playground";
    const TICK_RATE: u32 = TICK_RATE;

    fn init(config: &PlaygroundConfig, seed: u32) -> Result<PlaygroundState, ConfigError> {
        validate(config)?;
        scenes::build(config, seed)
    }

    fn tick(state: &mut PlaygroundState, inputs: &Inputs, ctx: &mut TickCtx) {
        if state.tick >= scenes::restart_after(state.config.scene) {
            *state = scenes::build(&state.config, state.seed).expect("validated playground config");
            return;
        }
        scenes::tick(state, inputs, ctx);
        sample_trails(state);
        state.tick += 1;
    }

    fn hash(state: &PlaygroundState, h: &mut StateHasher) {
        let c = &state.config;
        h.write_u32(c.scene.code());
        for value in [
            c.gravity,
            c.bounciness,
            c.friction,
            c.ball_speed,
            c.step_height,
        ] {
            h.write_i32(value);
        }
        h.write_u32(state.seed);
        h.write_u32(state.tick);
        h.write_u32(state.first_contact_tick.unwrap_or(u32::MAX));
        for landed in state.bounce_landed {
            h.write_u32(u32::from(landed));
        }
        for peak in state.bounce_peak_raw {
            h.write_i32(peak);
        }
        h.write_i32(state.walker_dir);
        h.write_i32(state.walker_max_x_raw);
        for trail in &state.trails {
            h.write_u32(trail.len() as u32);
            for [x, y] in trail {
                h.write_i32(*x);
                h.write_i32(*y);
            }
        }
        state.world.hash_into(h);
    }

    fn draw(state: &PlaygroundState, out: &mut DrawList) {
        draw::draw(state, out);
    }

    /// A fixed camera per scene, fitted to what that scene draws with a small margin.
    fn view(state: &PlaygroundState) -> View {
        let half = |n: i32| Fx::from_int(n).div(Fx::from_int(2));
        let (x, y, half_height) = match state.config.scene {
            Scene::Drop | Scene::Stack => (Fx::ZERO, Fx::from_int(3), half(15)),
            Scene::Bounce => (Fx::ZERO, half(9), half(15)),
            Scene::Slide => (Fx::ZERO, Fx::ZERO, half(13)),
            _ => (half(1), half(3), half(13)),
        };
        View {
            center: WorldPos::from_units(x, y),
            half_height,
        }
    }

    fn background(_state: &PlaygroundState) -> Option<Color> {
        Some(Color::Black)
    }
}
