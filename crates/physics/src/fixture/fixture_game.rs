//! The opt-in headless physics fixture game. It owns one physics world, sends the scene's ordered
//! batch each tick, emits committed results as replay events, and hashes its checkpoint.

use super::*;
use crate::*;
use game::session::Session;
use game::{ConfigError, DrawItem, DrawList, Game, Inputs, StateHasher, TickCtx, View};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::sync::Arc;

/// The fixture's serialized config pins the scene and the exact backend identity a replay used.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, default)]
pub struct FixtureConfig {
    pub scene: SceneName,
    pub backend_name: String,
    pub backend_revision: u32,
    pub numeric_profile: u32,
}

impl Default for FixtureConfig {
    fn default() -> FixtureConfig {
        FixtureConfig::for_scene(SceneName::Stack)
    }
}

impl FixtureConfig {
    pub fn for_scene(scene: SceneName) -> FixtureConfig {
        let spec = scene.spec();
        FixtureConfig {
            scene,
            backend_name: spec.backend_name.into(),
            backend_revision: spec.backend_revision,
            numeric_profile: spec.numeric_profile,
        }
    }

    /// The selected scene's registered identity, or a clear error when the pinned choice differs.
    fn pinned(&self) -> Result<BackendId, ConfigError> {
        let spec = self.scene.spec();
        let id = BackendId::new(
            self.backend_name.clone(),
            self.backend_revision,
            self.numeric_profile,
        );
        if id == spec.scene.backend_id() {
            Ok(id)
        } else {
            Err(invalid(format!(
                "backend unavailable: {} revision {} profile {} for scene {}",
                self.backend_name, self.backend_revision, self.numeric_profile, spec.backend_name
            )))
        }
    }
}

/// The full game state, including the physics world's checkpoint.
#[derive(Clone, Serialize)]
pub struct FixtureState {
    pub config: FixtureConfig,
    pub seed: u32,
    pub tick: u32,
    pub world: PhysicsWorld,
}

pub struct PhysicsFixture;

/// Runs every scene headlessly for its configured horizon at seed 1 and returns the committed game
/// hash. This is the native half of the fixture's platform lane; the other half compiles the crate
/// for `wasm32-unknown-unknown`.
pub fn headless_hashes() -> Result<Vec<(SceneName, u64, StateHash)>, ConfigError> {
    let mut report = Vec::new();
    for scene in [
        SceneName::Stack,
        SceneName::Joints,
        SceneName::Bullets,
        SceneName::Character,
    ] {
        let spec = scene.spec();
        let mut session =
            Session::<PhysicsFixture>::new(FixtureConfig::for_scene(scene), 1, spec.ticks)?;
        for _ in 0..spec.ticks {
            session.step(&Inputs::default());
        }
        report.push((scene, u64::from(session.tick_index()), session.hash()));
    }
    Ok(report)
}

fn invalid(problem: impl ToString) -> ConfigError {
    ConfigError::Invalid {
        field: "physics".into(),
        problem: problem.to_string(),
    }
}

fn scene_code(scene: SceneName) -> u32 {
    match scene {
        SceneName::Stack => 1,
        SceneName::Joints => 2,
        SceneName::Bullets => 3,
        SceneName::Character => 4,
    }
}

impl Game for PhysicsFixture {
    type Config = FixtureConfig;
    type State = FixtureState;
    const NAME: &'static str = "physics-fixture";
    const TICK_RATE: u32 = 60;

    fn init(config: &FixtureConfig, seed: u32) -> Result<FixtureState, ConfigError> {
        let id = config.pinned()?;
        let spec = config.scene.spec();
        let factory = Arc::new(scripted_factory(spec).map_err(invalid)?);
        let world = PhysicsWorld::new(factory, id, PhysicsConfig::default()).map_err(invalid)?;
        Ok(FixtureState {
            config: config.clone(),
            seed,
            tick: 0,
            world,
        })
    }

    fn tick(state: &mut FixtureState, _inputs: &Inputs, ctx: &mut TickCtx) {
        let spec = state.config.scene.spec();
        let result = state
            .world
            .step(&commands(spec, state.tick))
            .expect("the scene tape covers every tick");
        for event in result.sensors {
            let kind = match event.edge {
                SensorEdge::Enter => "physics.enter",
                SensorEdge::Exit => "physics.exit",
            };
            ctx.emit(kind, event.pair[0].0 as u32, event.pair[1].0 as i32);
        }
        for character in result.characters {
            ctx.emit(
                "physics.move",
                character.collider.0 as u32,
                character.moved.x.raw(),
            );
        }
        for body in result.ccd_clamped {
            ctx.emit("physics.ccd", body.0 as u32, 0);
        }
        state.tick += 1;
    }

    fn hash(state: &FixtureState, hasher: &mut StateHasher) {
        let spec = state.config.scene.spec();
        for value in [
            scene_code(spec.scene),
            spec.backend_revision,
            spec.numeric_profile,
            state.seed,
            state.tick,
        ] {
            hasher.write_u32(value);
        }
        state.world.hash_into(hasher);
    }

    fn draw(state: &FixtureState, out: &mut DrawList) {
        let spec = state.config.scene.spec();
        for id in 1..=u64::from(spec.bodies) {
            let Some(body) = state.world.body(BodyId(id)) else {
                continue;
            };
            out.push(
                id as u32,
                false,
                DrawItem::Rect {
                    center: body.pose.position,
                    half: Vec2Fx::new(Fx(16_384), Fx(16_384)),
                    color: game::Color::Gray,
                },
            );
        }
    }

    fn view(_state: &FixtureState) -> View {
        View {
            center: WorldPos::from_units(Fx::ZERO, Fx::from_int(5)),
            half_height: Fx::from_int(10),
        }
    }
}
