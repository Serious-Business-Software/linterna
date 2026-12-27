//! Every 3D particle preset in one scene, for `game-capture` and agent sessions with previews enabled.

use fixed::{Angle, Fx, QuatFx, Vec3Fx, WorldPos3};
use game::d3::{
    Camera3d, DrawItem3d, DrawList3d, Emitter3d, Emitter3dConfig, Environment3d, Fog3d,
    Light3dKind, Material3d, Pose3d, Primitive3d, Projection3d, Sky3d, Tonemap3d,
};
use game::{
    ButtonEdges, Color, ConfigError, Game, Inputs, Rgba, StateHasher, TickCtx, View, buttons,
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Ticks between explosions that nobody asked for.
const EXPLODE_EVERY: u32 = 180;
const EFFECTS: [&str; 8] = [
    "fire",
    "smoke",
    "sparks",
    "magic",
    "dust",
    "explosion",
    "rain",
    "snow",
];

/// What the preview shows.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct Particles3dConfig {
    /// `all`, or one of fire, smoke, sparks, magic, dust, explosion, rain and snow, seen from close by.
    pub effect: String,
}

impl Default for Particles3dConfig {
    fn default() -> Particles3dConfig {
        Particles3dConfig {
            effect: "all".into(),
        }
    }
}

#[derive(Clone, Serialize)]
pub struct Particles3dState {
    seed: u32,
    tick: u32,
    effect: String,
    /// Where the camera is on its circle, in degrees from the front.
    turn: i32,
    buttons: ButtonEdges,
    /// How many particles each emitter has, in the order of `emitters`.
    counts: Vec<u32>,
    #[serde(skip)]
    emitters: Vec<Emitter3d>,
    /// The emitters of the explosion, within `emitters`.
    #[serde(skip)]
    explosion: core::ops::Range<usize>,
    #[serde(skip)]
    dust: Option<usize>,
}

fn size(x: i32, y: i32, z: i32) -> Vec3Fx {
    Vec3Fx::new(Fx::ratio(x, 10), Fx::ratio(y, 10), Fx::ratio(z, 10))
}

fn tenths(x: i32, y: i32, z: i32) -> WorldPos3 {
    WorldPos3::ORIGIN.offset(size(x, y, z))
}

fn configs(effect: &str) -> Vec<Emitter3dConfig> {
    match effect {
        "explosion" => Emitter3dConfig::explosion().to_vec(),
        "fire" => vec![Emitter3dConfig::fire(), Emitter3dConfig::embers()],
        "smoke" => vec![Emitter3dConfig::smoke()],
        "sparks" => vec![Emitter3dConfig::sparks()],
        "magic" => vec![Emitter3dConfig::magic()],
        "dust" => vec![Emitter3dConfig::dust()],
        "rain" => vec![Emitter3dConfig::rain()],
        _ => vec![Emitter3dConfig::snow()],
    }
}

/// Where an effect stands in the scene, in tenths of a unit.
fn station(effect: &str) -> [i32; 3] {
    match effect {
        "fire" => [-25, 2, 10],
        "smoke" => [-55, 2, 0],
        "sparks" => [25, 6, 15],
        "magic" => [0, 2, 25],
        "dust" => [0, 0, 45],
        "explosion" => [55, 12, 0],
        "rain" => [-60, 70, -70],
        _ => [60, 70, -70],
    }
}

/// The dust runs from side to side, as if behind something fast.
fn dust_place(tick: u32) -> WorldPos3 {
    let (sway, _) = Angle::from_degrees((tick % 240) as i32 * 3 / 2).sin_cos();
    let [x, y, z] = station("dust");
    tenths(x, y, z).offset(Vec3Fx::X.scale_sat(sway.mul_sat(Fx::from_int(3))))
}

pub struct Particles3d;

impl Game for Particles3d {
    type Config = Particles3dConfig;
    type State = Particles3dState;
    const NAME: &'static str = "particles_3d";
    const TICK_RATE: u32 = 60;

    fn init(config: &Particles3dConfig, seed: u32) -> Result<Particles3dState, ConfigError> {
        let one = EFFECTS.contains(&config.effect.as_str());
        if !one && config.effect != "all" {
            return Err(ConfigError::Invalid {
                field: "effect".into(),
                problem: format!("must be all or one of {}", EFFECTS.join(", ")),
            });
        }
        let (mut emitters, mut explosion, mut dust) = (Vec::new(), 0..0, None);
        for effect in EFFECTS {
            if one && effect != config.effect {
                continue;
            }
            let [x, y, z] = station(effect);
            let first = emitters.len();
            for config in &configs(effect) {
                emitters.push(Emitter3d::new(config, tenths(x, y, z))?);
            }
            match effect {
                "explosion" => explosion = first..emitters.len(),
                "dust" => dust = Some(first),
                _ => {}
            }
        }
        Ok(Particles3dState {
            seed,
            tick: 0,
            effect: config.effect.clone(),
            turn: 0,
            buttons: ButtonEdges::default(),
            counts: vec![0; emitters.len()],
            emitters,
            explosion,
            dust,
        })
    }

    fn tick(state: &mut Particles3dState, inputs: &Inputs, _ctx: &mut TickCtx) {
        state.buttons.update(inputs);
        let turn = i32::from(inputs.players[0].axis[0]) * 2;
        state.turn = (state.turn + turn).rem_euclid(360);
        let asked = state.buttons.pressed(0, buttons::ACTION);
        if asked || state.tick % EXPLODE_EVERY == 30 {
            for emitter in &mut state.emitters[state.explosion.clone()] {
                emitter.burst(emitter.config().cap);
            }
        }
        if let Some(dust) = state.dust {
            state.emitters[dust].set_position(dust_place(state.tick));
        }
        for (i, emitter) in state.emitters.iter_mut().enumerate() {
            emitter.tick(state.seed, state.tick, i as u32);
            state.counts[i] = emitter.len() as u32;
        }
        state.tick += 1;
    }

    fn hash(state: &Particles3dState, h: &mut StateHasher) {
        h.write_u32(state.seed);
        h.write_u32(state.tick);
        h.write_u32(state.turn as u32);
        state.buttons.hash_into(h);
        for emitter in &state.emitters {
            emitter.hash(h);
        }
    }

    fn draw_3d(state: &Particles3dState, out: &mut DrawList3d) {
        let (target, back, up) = match state.effect.as_str() {
            "all" => (tenths(0, 19, 0), 11, 28),
            "rain" | "snow" => (tenths(0, 20, 0).offset(place_of(&state.effect)), 9, 30),
            effect => (tenths(0, 12, 0).offset(place_of(effect)), 5, 20),
        };
        let (sin, cos) = Angle::from_degrees(state.turn).sin_cos();
        let back = Fx::from_int(back);
        let eye = Vec3Fx::new(sin.mul_sat(back), Fx::ratio(up, 10), cos.mul_sat(back));
        out.set_camera(Camera3d::look_at(
            target.offset(eye),
            target,
            Vec3Fx::Y,
            Projection3d::Perspective {
                fov_y: Angle::from_degrees(50),
                near: Fx::ratio(1, 10),
                far: Fx::from_int(120),
            },
        ));
        let color = |r, g, b| Color::Rgba(Rgba::new(r, g, b, 255));
        out.set_environment(Environment3d {
            sky: Sky3d::Gradient {
                zenith: color(28, 40, 78),
                horizon: color(112, 116, 142),
                nadir: color(30, 28, 38),
            },
            ambient_intensity: Fx::ratio(3, 2),
            fog: Some(Fog3d {
                color: color(92, 98, 122),
                density: Fx::ratio(1, 50),
                start_dist: Fx::from_int(14),
                height_falloff: Fx::ratio(1, 10),
            }),
            tonemap: Tonemap3d::Aces,
        });
        out.push(
            1,
            DrawItem3d::Light {
                kind: Light3dKind::Directional {
                    direction: size(-7, -6, -3),
                },
                color: color(255, 236, 214),
                intensity: Fx::from_int(5),
                shadows: true,
            },
        );
        let mut solid = |id, place: WorldPos3, scale: [i32; 3], shape, material| {
            out.push(
                id,
                DrawItem3d::Primitive {
                    pose: Pose3d {
                        pos: place,
                        rot: QuatFx::IDENTITY,
                    },
                    scale: size(scale[0], scale[1], scale[2]),
                    shape,
                    material,
                    cast_shadows: true,
                },
            );
        };
        solid(
            2,
            tenths(0, -5, 0),
            [600, 10, 600],
            Primitive3d::Box,
            Material3d::pbr(color(74, 84, 88)),
        );
        let stone = Material3d::pbr(color(128, 120, 116));
        for (i, effect) in ["fire", "smoke", "sparks", "magic"].into_iter().enumerate() {
            let [x, y, z] = station(effect);
            let id = 3 + i as u32;
            solid(
                id,
                tenths(x, y / 2, z),
                [16, y, 16],
                Primitive3d::Cylinder,
                stone,
            );
        }
        if state.emitters.len() > 1 || state.effect == "fire" {
            let [x, _, z] = station("fire");
            let flicker = (state.tick / 3 % 5) as i32;
            out.push(
                7,
                DrawItem3d::Light {
                    kind: Light3dKind::Point {
                        pos: tenths(x, 10, z),
                        range: Fx::from_int(6),
                    },
                    color: color(255, 140, 60),
                    intensity: Fx::from_int(6 + flicker),
                    shadows: false,
                },
            );
        }
        for (i, emitter) in state.emitters.iter().enumerate() {
            emitter.draw(out, 100 + i as u32);
        }
    }

    fn view(_state: &Particles3dState) -> View {
        View {
            center: fixed::WorldPos::from_units(Fx::ZERO, Fx::ZERO),
            half_height: Fx::from_int(8),
        }
    }
}

/// An effect's place on the ground.
fn place_of(effect: &str) -> Vec3Fx {
    let [x, _, z] = station(effect);
    size(x, 0, z)
}
