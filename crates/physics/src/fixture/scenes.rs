//! The four quality-bar scenes from the physics contract. Each is a complete scene config: its tick
//! horizon, object counts, backend pin and the solver capability it is waiting for.

use crate::scripted::{Frame, ScriptedFactory, Transition};
use crate::*;

/// Stack boxes the contract asks to settle and sleep within three seconds.
pub const STACK_BOXES: u32 = 20;
/// A three second settle window at the fixture's 60 Hz tick rate.
pub const STACK_TICKS: u32 = 180;
/// The stack scene's settle-and-sleep measurement tick.
pub const STACK_SLEEP_TICK: u32 = 150;
/// Links in the revolute chain, with one load hanging from the last link.
pub const CHAIN_LINKS: u32 = 10;
/// Bullet travel per tick in world units, with one-unit tile walls.
pub const BULLET_UNITS_PER_TICK: i32 = 2;
/// The character scene's walkable slope, in degrees.
pub const SLOPE_DEGREES: i32 = 45;
/// The character scene's maximum step height in world units.
pub const STEP_HEIGHT: Fx = Fx(32_768);
/// cos(45 degrees) in Q16.16, the contract's ground-dot threshold.
pub const GROUND_DOT_45: Fx = Fx(46_341);

#[derive(
    Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, serde::Serialize, serde::Deserialize,
)]
#[serde(rename_all = "kebab-case")]
pub enum SceneName {
    Stack,
    Joints,
    Bullets,
    Character,
}

impl SceneName {
    pub fn spec(self) -> &'static SceneSpec {
        scene(self)
    }

    pub fn backend_id(self) -> BackendId {
        let spec = self.spec();
        BackendId::new(
            spec.backend_name,
            spec.backend_revision,
            spec.numeric_profile,
        )
    }
}

/// One quality-bar scene. `solver_todo` is the clear note that the scripted tape records the harness
/// path only; the scene runs on a real solver once that lane lands.
#[derive(Clone, Copy, Debug)]
pub struct SceneSpec {
    pub scene: SceneName,
    pub title: &'static str,
    pub ticks: u32,
    pub bodies: u32,
    pub colliders: u32,
    pub joints: u32,
    pub capability: Capability,
    pub backend_name: &'static str,
    pub backend_revision: u32,
    pub numeric_profile: u32,
    pub solver_todo: &'static str,
}

pub const SCENES: [SceneSpec; 4] = [
    SceneSpec {
        scene: SceneName::Stack,
        title: "twenty boxes settle and sleep",
        ticks: STACK_TICKS,
        bodies: 1 + STACK_BOXES,
        colliders: 2 + STACK_BOXES,
        joints: 0,
        capability: Capability::StackStability,
        backend_name: "scripted-stack",
        backend_revision: 1,
        numeric_profile: 1,
        solver_todo: "TODO(solver): run the 20-box stack on the fixed solver and freeze settle, sleep \
                      and jitter bounds once contact islands and sleeping land",
    },
    SceneSpec {
        scene: SceneName::Joints,
        title: "a ten-link revolute chain carries a load",
        ticks: 120,
        bodies: 1 + CHAIN_LINKS + 1,
        colliders: 1 + CHAIN_LINKS + 1,
        joints: 1 + CHAIN_LINKS,
        capability: Capability::JointLoad,
        backend_name: "scripted-joints",
        backend_revision: 1,
        numeric_profile: 1,
        solver_todo: "TODO(solver): replace the taped chain with revolute constraints and freeze the \
                      load error bound once joints land",
    },
    SceneSpec {
        scene: SceneName::Bullets,
        title: "fast bullets stop at one-unit tile walls",
        ticks: 60,
        bodies: 1 + 4,
        colliders: 1 + 4,
        joints: 0,
        capability: Capability::CcdMotion,
        backend_name: "scripted-bullets",
        backend_revision: 1,
        numeric_profile: 1,
        solver_todo: "TODO(solver): run the bullets through continuous collision detection and freeze \
                      the no-tunnelling bound once CCD lands",
    },
    SceneSpec {
        scene: SceneName::Character,
        title: "a platformer handles slopes, steps and one-way platforms",
        ticks: 90,
        bodies: 6,
        colliders: 6,
        joints: 0,
        capability: Capability::CharacterTraversal,
        backend_name: "scripted-character",
        backend_revision: 1,
        numeric_profile: 1,
        solver_todo: "TODO(solver): run the controller through real sweeps and freeze the slope, step \
                      and one-way thresholds once the character lane lands",
    },
];

pub fn scene(name: SceneName) -> &'static SceneSpec {
    SCENES
        .iter()
        .find(|spec| spec.scene == name)
        .expect("every scene name has one spec")
}

/// The ordered batch a scene sends at `tick`. Each scene slice adds its own setup and per-tick
/// commands; until then a scene sends only empty batches and its TODO above says why.
pub fn commands(_spec: &SceneSpec, _tick: u32) -> Vec<PhysicsCommand> {
    Vec::new()
}

/// Builds the deterministic scripted tape for a scene: one transition per tick plus a final empty
/// self-loop, so a longer run keeps committing empty batches.
pub fn scripted_factory(spec: &SceneSpec) -> Result<ScriptedFactory, PhysicsError> {
    let horizon = spec.ticks as usize;
    let mut frames = vec![Frame::default(); horizon + 1];
    for (tick, frame) in frames.iter_mut().enumerate().take(horizon) {
        frame.transitions.push(Transition {
            commands: commands(spec, tick as u32),
            next: tick as u32 + 1,
        });
    }
    frames[horizon].transitions.push(Transition {
        commands: Vec::new(),
        next: horizon as u32,
    });
    ScriptedFactory::new(spec_backend_id(spec), frames)
}

fn spec_backend_id(spec: &SceneSpec) -> BackendId {
    BackendId::new(
        spec.backend_name,
        spec.backend_revision,
        spec.numeric_profile,
    )
}
