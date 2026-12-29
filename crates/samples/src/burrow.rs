//! A hill to walk into: one or two people dig tunnels and stand in them, and the crates on top of the hill fall through
//! when the ground under them is gone. The ground is part of the physics world, which is the state, so all of it saves,
//! replays, rewinds and plays online.

use linterna::d3::{Environment3d, Fog3d, Light3dKind, Sky3d, SpatialWorld3d, Tonemap3d};
use linterna::game::Netplay;
use linterna::game::progress::DrawCtx;
use linterna::geom3d::Convex3;
use linterna::physics3d::{
    Body3dDef, Body3dId, BodyKind3d, Character3dConfig, Character3dState, Collider3dDef,
    ColliderShape3d, CollisionFilter, FixedPhysics3d, Physics3dBackend, Physics3dConfig, Pose3,
    Velocity3, move_character_3d,
};
use linterna::prelude::*;
use linterna::saves::SaveGame;
use serde::{Deserialize, Serialize};

pub const GRASS: u8 = 0;
pub const SOIL: u8 = 1;
pub const ROCK: u8 = 2;

/// The draw ids. The ground keeps its own from tick to tick, so that only what was dug is made again.
pub const GROUND: u32 = 2;
pub const DIGGERS: u32 = 10;
pub const CRATES: u32 = 100;

const HALF_HEIGHT: Fx = Fx::ratio(1, 2);
const RADIUS: Fx = Fx::ratio(2, 5);
/// Half as wide as a tunnel, how far it reaches ahead, and how far its middle is above the middle of whoever digs. The
/// floor of a level tunnel is then as high as the feet.
const DRILL: Fx = Fx::ratio(23, 20);
const REACH: Fx = Fx::ratio(7, 2);
const LIFT: Fx = Fx::ratio(1, 4);
const CRATE: Fx = Fx::ratio(7, 20);

/// People walk on the ground and the crates, and not on each other.
const PEOPLE: CollisionFilter = CollisionFilter { layers: 2, mask: 1 };

#[derive(Clone, Debug, Serialize, Deserialize, schemars::JsonSchema)]
pub struct BurrowConfig {
    /// How many chunks of 4 by 4 by 4 metres may be dug before the ground is too hard.
    pub chunks: u32,
}

impl Default for BurrowConfig {
    fn default() -> Self {
        BurrowConfig { chunks: 256 }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Digger {
    pub walk: Character3dState,
    /// How far they fall in a tick, below zero while they do.
    #[serde(with = "linterna::game::serde_fx")]
    pub fall: Fx,
    pub yaw: u32,
    pub pitch: i32,
    pub look: LookTracker,
    /// What the crates feel of them.
    pub body: Body3dId,
}

impl Digger {
    fn turn(&self) -> QuatFx {
        let (yaw, pitch) = (self.yaw, self.pitch as u32);
        QuatFx::from_yaw_pitch_roll(Angle::from_bits(yaw), Angle::from_bits(pitch), Angle::ZERO)
    }

    /// The middle of the body, in metres.
    pub fn place(&self) -> Vec3Fx {
        WorldPos3::ORIGIN.delta_to(self.walk.position)
    }

    fn step(&mut self, world: &mut FixedPhysics3d, inputs: &Inputs, slot: usize) {
        let fast = Angle::from_degrees(150);
        let [yaw, pitch] = self.look.step(inputs, slot, fast, Burrow::TICK_RATE);
        let steep = i64::from(Angle::from_degrees(75).bits());
        self.yaw = (i64::from(self.yaw) + yaw) as u32;
        self.pitch = (i64::from(self.pitch) + pitch).clamp(-steep, steep) as i32;

        let player = inputs.players[slot];
        let jumps = player.buttons & buttons::SECONDARY != 0 && self.walk.grounded;
        self.fall = match self.walk.grounded && self.fall <= Fx::ZERO {
            true if jumps => Fx::ratio(1, 11),
            true => Fx::ratio(-1, 100),
            false => (self.fall - Fx::ratio(1, 360)).max(Fx::ratio(-1, 2)),
        };
        let [right, up] = player.axis.map(|a| Fx::ratio(i32::from(a), 20));
        let level = QuatFx::from_axis_angle(Vec3Fx::Y, Angle::from_bits(self.yaw));
        let way = level.rotate(Vec3Fx::new(right, Fx::ZERO, up.neg()));
        let config = Character3dConfig {
            half_height: HALF_HEIGHT,
            radius: RADIUS,
            max_slope: Angle::from_degrees(50),
            max_step_height: Fx::ratio(3, 10),
            snap_down: Fx::ratio(1, 5),
            skin_width: Fx::ratio(1, 50),
        };
        let by = Vec3Fx::new(way.x, self.fall, way.z);
        move_character_3d(world, &config, &mut self.walk, by, PEOPLE);
        if self.walk.hit_ceiling {
            self.fall = self.fall.min(Fx::ZERO);
        }
        // Their body leans a little ahead of them, which pushes the crates away.
        let target = Pose3 {
            position: self.walk.position.offset(way),
            rotation: QuatFx::IDENTITY,
        };
        let now = world.body_state(self.body).map(|body| body.pose);
        if now != Some(target) {
            world.set_kinematic_target(self.body, target);
        }
    }

    /// What they dig, or fill in front of their feet.
    fn work(&self, buttons: u16) -> Option<FieldEdit3> {
        let middle = self.place().add_sat(Vec3Fx::Y.scale_sat(LIFT));
        let ahead = self.turn().rotate(Vec3Fx::NEG_Z);
        if buttons & buttons::ACTION != 0 {
            let tip = middle.add_sat(ahead.scale_sat(REACH));
            return Some(FieldEdit3::carve(Shape3::capsule(middle, tip, DRILL)));
        }
        // No lower than the feet, so that whoever looks down gets a step under them.
        let mut by = ahead.scale_sat(Fx::from_int(2)).sub_sat(Vec3Fx::Y);
        by.y = by.y.max(Fx::ratio(-11, 10));
        let low = self.place().add_sat(by);
        (buttons & buttons::INTERACT != 0)
            .then(|| FieldEdit3::fill(Shape3::ball(Fx::ratio(4, 5)).at(low).made_of(SOIL)))
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct BurrowState {
    /// Everything that is solid, the ground too.
    pub world: FixedPhysics3d,
    pub soil: Body3dId,
    pub crates: Vec<Body3dId>,
    pub diggers: [Digger; 2],
    /// The last dig was refused: too much of the ground is changed already.
    pub too_hard: bool,
}

impl BurrowState {
    pub fn ground(&self) -> &Field3 {
        self.world.field(self.soil).expect("the hill stays")
    }
}

/// A hill that melts into flat ground, with soil under the grass and rock deep inside.
fn hill() -> Shape3 {
    let m = Fx::from_int;
    let layer = |wide, high| {
        let ball = Shape3::ball(wide).at(Vec3Fx::new(m(0), Fx::ratio(-26, 5), m(-4)));
        Shape3::ground(high).union(ball, m(4))
    };
    let soil = layer(Fx::ratio(48, 5), Fx::ratio(-2, 5));
    let rock = layer(m(7), m(-2));
    let grass = layer(m(10), Fx::ZERO).made_of(GRASS);
    grass.inlay(soil.made_of(SOIL)).inlay(rock.made_of(ROCK))
}

fn add(world: &mut FixedPhysics3d, kind: BodyKind3d, shape: Convex3, at: Vec3Fx) -> Body3dId {
    let body = world.add_body(Body3dDef {
        kind,
        pose: Pose3 {
            position: WorldPos3::ORIGIN.offset(at),
            rotation: QuatFx::IDENTITY,
        },
        velocity: Velocity3::default(),
    });
    let person = kind == BodyKind3d::Kinematic;
    world.add_collider(Collider3dDef {
        body,
        local_pos: Vec3Fx::ZERO,
        local_rot: QuatFx::IDENTITY,
        shape: ColliderShape3d::Convex(shape),
        filter: if person { PEOPLE } else { CollisionFilter::ALL },
        friction: Fx::ratio(3, 5),
        restitution: Fx::ZERO,
        is_sensor: false,
    });
    body
}

pub struct Burrow;

impl Game for Burrow {
    type Config = BurrowConfig;
    type State = BurrowState;
    const NAME: &'static str = "burrow";
    const TICK_RATE: u32 = 60;
    const NETPLAY: Netplay = Netplay::players(1, 2);

    fn init(config: &BurrowConfig, _seed: u32) -> Result<BurrowState, ConfigError> {
        let m = Fx::from_int;
        let ground = Field3::new(FieldDef3 {
            cell: CellSize3::Quarter,
            samples: [160, 80, 160],
            origin: WorldPos3::from_units(m(-20), m(-8), m(-20)),
            base: hill(),
            edited_chunks: config.chunks,
        });
        let ground = ground.map_err(|e| ConfigError::Invalid {
            field: "chunks".into(),
            problem: e.to_string(),
        })?;
        let mut world = FixedPhysics3d::new_world(Physics3dConfig::standard(
            Self::TICK_RATE,
            WorldPos3::ORIGIN,
        ));
        let soil = (world.add_field(ground, Fx::ratio(4, 5))).expect("the hill is at the origin");
        let half = Vec3Fx::splat(CRATE);
        let kind = BodyKind3d::Dynamic {
            mass: m(20),
            ccd: false,
            can_sleep: true,
        };
        // Six on top of the hill, in two layers, and two on the grass.
        let top = |x, y, z| {
            Vec3Fx::new(
                Fx::ratio(x, 100),
                Fx::ratio(y, 100),
                Fx::ratio(z, 100) - m(4),
            )
        };
        let mut places: Vec<_> = [(-45, -40), (45, -40), (-45, 45), (45, 45)]
            .map(|(x, z)| top(x, 530, z))
            .into();
        places.extend([top(-40, 605, 0), top(42, 605, 5)]);
        places.extend([(3, 10), (-3, 11)].map(|(x, z)| Vec3Fx::new(m(x), Fx::ONE, m(z))));
        let boxes = places.into_iter();
        let crates = boxes
            .map(|at| add(&mut world, kind, Convex3::Box3 { half_extents: half }, at))
            .collect();
        let diggers = [0, 2].map(|x| {
            let start = Vec3Fx::new(m(x), Fx::ONE, m(12));
            let shape = Convex3::CapsuleY {
                half_height: HALF_HEIGHT,
                radius: RADIUS,
            };
            Digger {
                walk: Character3dState::new(WorldPos3::ORIGIN.offset(start)),
                fall: Fx::ZERO,
                yaw: 0,
                pitch: 0,
                look: LookTracker::default(),
                body: add(&mut world, BodyKind3d::Kinematic, shape, start),
            }
        });
        Ok(BurrowState {
            world,
            soil,
            crates,
            diggers,
            too_hard: false,
        })
    }

    fn tick(state: &mut BurrowState, inputs: &Inputs, ctx: &mut TickCtx) {
        for (slot, digger) in state.diggers.iter_mut().enumerate() {
            digger.step(&mut state.world, inputs, slot);
            // They take turns, each every fourth tick. It looks the same and costs less.
            if ctx.tick() % 4 == 2 * slot as u32
                && let Some(edit) = digger.work(inputs.players[slot].buttons)
            {
                state.too_hard = state.world.edit_field(state.soil, &edit).is_err();
            }
        }
        state.world.step();
    }

    fn hash(state: &BurrowState, h: &mut StateHasher) {
        state.world.hash_into(h);
        for digger in &state.diggers {
            digger.walk.hash_into(h);
            h.write_fx(digger.fall);
            h.write_u32(digger.yaw);
            h.write_i32(digger.pitch);
            digger.look.hash_into(h);
        }
        h.write_u32(u32::from(state.too_hard));
    }

    /// Going back in time keeps many states. This tells the session how heavy the ground makes each.
    fn snapshot_bytes(state: &BurrowState, previous: &BurrowState) -> u64 {
        state.world.bytes_beside(&previous.world)
    }

    fn pointer_3d(_: &BurrowState) -> Option<PointerMode3d> {
        Some(PointerMode3d::LockedLook)
    }

    fn spatial_3d(state: &BurrowState, out: &mut SpatialWorld3d) {
        state.world.describe_spatial(out);
    }

    fn draw_3d(state: &BurrowState, out: &mut DrawList3d) {
        let rgb = |r, g, b| Color::Rgba(Rgba::rgb(r, g, b));
        let first = &state.diggers[0];
        // The camera looks over the shoulder of the first player, and comes closer where the ground is in the way.
        let head = Pose3 {
            position: first
                .walk
                .position
                .offset(Vec3Fx::Y.scale_sat(LIFT * Fx::from_int(3))),
            rotation: QuatFx::IDENTITY,
        };
        let shoulder = Vec3Fx::new(Fx::ratio(4, 5), Fx::ratio(1, 2), Fx::ratio(7, 2));
        let back = first.turn().rotate(shoulder);
        let eye = Convex3::Sphere {
            radius: Fx::ratio(1, 4),
        };
        let hit = state.world.shape_cast(&eye, head, back, PEOPLE);
        let free = hit.map_or(Fx::ONE, |hit| hit.fraction);
        out.set_camera(Camera3d {
            eye: head.position.offset(back.scale_sat(free)),
            orientation: first.turn(),
            projection: Projection3d::Perspective {
                fov_y: Angle::from_degrees(68),
                near: Fx::ratio(1, 10),
                far: Fx::from_int(120),
            },
            viewport: Viewport::FULL,
        });
        out.set_environment(Environment3d {
            sky: Sky3d::Gradient {
                zenith: rgb(70, 120, 190),
                horizon: rgb(214, 214, 200),
                nadir: rgb(96, 88, 80),
            },
            ambient_intensity: Fx::ratio(3, 10),
            fog: Some(Fog3d {
                color: rgb(200, 204, 200),
                density: Fx::ratio(1, 200),
                start_dist: Fx::from_int(20),
                height_falloff: Fx::ratio(1, 20),
            }),
            tonemap: Tonemap3d::Aces,
        });
        let sun = DrawItem3d::Light {
            kind: Light3dKind::Directional {
                direction: Vec3Fx::new(Fx::ratio(-2, 5), Fx::from_int(-1), Fx::ratio(-1, 4)),
            },
            color: rgb(255, 240, 214),
            intensity: Fx::from_int(3),
            shadows: true,
        };
        out.push(1, sun);
        out.push(
            GROUND,
            DrawItem3d::Field {
                field: state.ground().clone(),
                look: FieldLook3d::colors(&[
                    rgb(112, 138, 66),
                    rgb(140, 100, 66),
                    rgb(134, 124, 116),
                ]),
                cast_shadows: true,
            },
        );
        let mut solid = |id, pos, rot, scale, shape, color| {
            let item = DrawItem3d::Primitive {
                pose: Pose3d { pos, rot },
                scale,
                shape,
                material: Material3d::pbr(color),
                cast_shadows: true,
            };
            out.push(id, item);
        };
        for (id, body) in (CRATES..).zip(&state.crates) {
            if let Some(body) = state.world.body_state(*body) {
                let (pose, wide) = (body.pose, Vec3Fx::splat(CRATE * Fx::from_int(2)));
                let brown = rgb(176, 116, 58);
                solid(
                    id,
                    pose.position,
                    pose.rotation,
                    wide,
                    Primitive3d::Box,
                    brown,
                );
            }
        }
        let coats = [rgb(214, 74, 52), rgb(52, 110, 206)];
        for ((id, digger), coat) in (DIGGERS..).step_by(4).zip(&state.diggers).zip(coats) {
            let shape = Primitive3d::Capsule {
                half_height: HALF_HEIGHT,
                radius: RADIUS,
            };
            let level = QuatFx::from_axis_angle(Vec3Fx::Y, Angle::from_bits(digger.yaw));
            let middle = digger.walk.position;
            solid(id, middle, level, Vec3Fx::ONE, shape, coat);
            let hand = level.rotate(Vec3Fx::new(Fx::ratio(9, 20), Fx::ratio(1, 10), Fx::ZERO));
            let drill = hand.add_sat(digger.turn().rotate(Vec3Fx::NEG_Z).scale_sat(RADIUS));
            let size = Vec3Fx::new(Fx::ratio(1, 5), Fx::ratio(1, 5), Fx::ONE);
            let grey = rgb(150, 152, 160);
            solid(
                id + 1,
                middle.offset(drill),
                digger.turn(),
                size,
                Primitive3d::Box,
                grey,
            );
        }
        for ((id, digger), lit) in (DIGGERS + 2..).step_by(4).zip(&state.diggers).zip([14, 8]) {
            // The lamp hangs above and a little behind them, so that they are seen too.
            let lamp = digger.turn().rotate(Vec3Fx::Z.scale_sat(Fx::ratio(4, 5)));
            let lamp = lamp.add_sat(Vec3Fx::Y.scale_sat(HALF_HEIGHT + RADIUS));
            out.push(
                id,
                DrawItem3d::Light {
                    kind: Light3dKind::Point {
                        pos: digger.walk.position.offset(lamp),
                        range: Fx::from_int(14),
                    },
                    color: rgb(255, 222, 180),
                    intensity: Fx::from_int(lit),
                    shadows: false,
                },
            );
        }
    }

    fn draw_with(state: &BurrowState, ctx: &DrawCtx, out: &mut DrawList) {
        let text = match ctx.shapes_3d {
            linterna::d3::Shapes3d::Missing => "THE HILL CANNOT BE SHOWN HERE",
            _ if state.too_hard => "TOO HARD TO DIG",
            _ => return,
        };
        let hud = DrawItem::Text {
            pos: WorldPos::from_units(Fx::from_int(24), Fx::from_int(20)),
            text: text.into(),
            font: FontId::DEFAULT,
            px: 28,
            color: Color::White,
            align: Default::default(),
            max_width: None,
            layer: 1,
        };
        out.push_in(Space::Screen, 1, false, hud);
    }
}

impl SaveGame for Burrow {}

/// When the scripted player stops under the crates, has opened the ground above them, and walks on.
pub const UNDER: u32 = 270;
pub const OPEN: u32 = UNDER + 60;
pub const ON: u32 = OPEN + 90;

/// A player who digs into the hill, opens its top so that the crates fall in, and walks on, for tests and pictures.
pub fn script(tick: u32) -> Inputs {
    let mut inputs = Inputs::default();
    let player = &mut inputs.players[0];
    if !(UNDER..ON).contains(&tick) {
        player.axis = [0, 1];
    }
    if !(OPEN..ON).contains(&tick) {
        player.buttons = buttons::ACTION;
    }
    if (UNDER..UNDER + 24).contains(&tick) {
        inputs.aim[0] = Some([0, 32_767]);
    } else if (OPEN..OPEN + 24).contains(&tick) {
        inputs.aim[0] = Some([0, -32_767]);
    }
    inputs
}
