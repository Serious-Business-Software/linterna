//! An eel in a pond: steer with the arrows, or let it find its food. What it eats goes down its body as a bulge and
//! makes it larger. The body is a mesh made in code, and another one at every tick while it digests, on a skeleton
//! that is made in code too and swims on through every change.

use linterna::d3::{Environment3d, Light3dKind, Sky3d, Tonemap3d};
use linterna::fixed::Affine3;
use linterna::prelude::*;
use linterna::skel3d::{Bone3dId, BoneData3d, BoneTrs3d, Skeleton3d, SkeletonData3d};
use serde::{Deserialize, Serialize};
use std::sync::LazyLock;

/// Bones from the head to the tail, and rings of the body from one to the next.
pub const BONES: u16 = 14;
const RINGS: u16 = 5;
const SIDES: u32 = 14;
/// How far apart the bones are, in thousandths of a metre as everything here.
const STEP: i32 = 320;
const POND: [i32; 2] = [5200, 3300];
/// Ticks that food takes from the mouth to the tail.
pub const DIGEST: u32 = 150;
pub const LARGEST: u32 = 12;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct EelState {
    #[serde(with = "linterna::game::serde_vec3")]
    pub head: Vec3Fx,
    pub yaw: u32,
    /// How sharply it turns, eased.
    pub bend: i32,
    /// How far the wave of its body has come.
    pub wave: u32,
    /// Ticks since each thing in it was eaten.
    pub meals: Vec<u32>,
    /// How much it has digested.
    pub size: u32,
    #[serde(with = "linterna::game::serde_vec3")]
    pub food: Vec3Fx,
}

fn mm(n: i32) -> Fx {
    Fx::ratio(n, 1000)
}

fn v(x: i32, y: i32, z: i32) -> Vec3Fx {
    Vec3Fx::new(mm(x), mm(y), mm(z))
}

fn rgb(r: u8, g: u8, b: u8) -> Rgba {
    Rgba::rgb(r, g, b)
}

/// Bones in a row along +Z behind the head, which looks to -Z.
static RIG: LazyLock<SkeletonData3d> = LazyLock::new(|| {
    let bone = |i: u16| BoneData3d {
        name: format!("spine {i}"),
        parent: i.checked_sub(1).map(Bone3dId),
        rest_pos: v(0, 0, if i == 0 { 0 } else { STEP }),
        rest_rot: QuatFx::IDENTITY,
        rest_scale: Vec3Fx::ONE,
        inverse_bind: Affine3::IDENTITY,
    };
    let rig = SkeletonData3d::new((0..BONES).map(bone).collect());
    rig.and_then(SkeletonData3d::bound_at_rest)
        .expect("a row of bones")
});

/// The body of an eel that has digested `size` things and has others on their way.
pub fn body(size: u32, meals: &[u32]) -> RiggedMesh3d {
    let (mut data, mut skin) = (MeshData3d::default(), Vec::new());
    let last = i32::from((BONES - 1) * RINGS);
    let size = size.min(LARGEST) as i32;
    for ring in 0..=last {
        let along = ring * 1000 / last;
        // Round at the head, thickest behind it, and flat and high at the tail.
        let thick = match along {
            0..100 => 420 + along * 58 / 10,
            _ => 1000 - (along - 100) * 85 / 100,
        };
        let mut wide = thick * (190 + size * 9) / 1000;
        for &ticks in meals {
            let off = (along - (ticks * 1000 / DIGEST) as i32).abs();
            wide += (90 - off).max(0) * 2;
        }
        let end = ring == 0 || ring == last;
        let flat = 1000 - (along - 600).max(0) * 2;
        let (wide, high) = match end {
            true => (0, 0),
            false => (wide * flat / 1000, wide + (1000 - flat) / 5),
        };
        let bone = (ring as u16 / RINGS).min(BONES - 2);
        let part = Fx::ratio(ring - i32::from(bone * RINGS), i32::from(RINGS));
        for side in 0..=SIDES {
            let (sin, cos) = Angle::from_bits((u32::MAX / SIDES).wrapping_mul(side)).sin_cos();
            let place = Vec3Fx::new(
                mm(wide).mul_sat(sin),
                mm(high).mul_sat(cos),
                mm(ring * STEP / i32::from(RINGS)),
            );
            data.positions.push(place);
            skin.push(SkinWeights3d::between(bone, bone + 1, part));
            // A pale belly, and more stripes on a larger one.
            let stripe = size > 1 && ring % (16 - size) < 2;
            data.colors.push(match cos {
                cos if cos < mm(-350) => rgb(236, 214, 160),
                cos if (3..5).contains(&ring) && cos > mm(500) && cos < mm(700) => rgb(8, 8, 12),
                _ if stripe => rgb(250, 190, 60),
                cos if cos > mm(900) => rgb(18, 74, 84),
                _ => rgb(30, 128, 128),
            });
        }
    }
    let row = SIDES + 1;
    for ring in 0..last as u32 {
        for side in 0..SIDES {
            let (a, b) = (ring * row + side, (ring + 1) * row + side);
            data.indices.extend([a, b, a + 1, a + 1, b, b + 1]);
        }
    }
    let mesh = GeneratedMesh3d::new(data).expect("a small mesh");
    RiggedMesh3d::new(mesh, skin).expect("weights for every position")
}

impl EelState {
    /// The turns of its bones: a wave that grows towards the tail, and a curve that follows its way.
    pub fn skeleton(&self) -> Skeleton3d {
        let mut skeleton = Skeleton3d::new();
        let mut pose = skeleton.evaluate(&RIG);
        for (i, BoneTrs3d { rot, .. }) in pose.local.iter_mut().enumerate() {
            let back = (i as u32).wrapping_mul(Angle::from_degrees(42).bits());
            let sway = Angle::from_bits(self.wave.wrapping_sub(back)).sin();
            let degrees = sway.mul_sat(Fx::from_int(5 + i as i32));
            let turn = (i64::from(degrees.0) << 16) / 360 - i64::from(self.bend) * 3;
            *rot = QuatFx::from_axis_angle(Vec3Fx::Y, Angle::from_bits(turn as u32));
        }
        skeleton.set_pose_override(Some(pose));
        skeleton
    }

    fn way(&self) -> QuatFx {
        QuatFx::from_axis_angle(Vec3Fx::Y, Angle::from_bits(self.yaw))
    }

    fn at_head(&self, place: Vec3Fx) -> WorldPos3 {
        WorldPos3::ORIGIN.offset(self.head.add_sat(self.way().rotate(place)))
    }
}

pub struct Eel;

impl Game for Eel {
    type Config = ();
    type State = EelState;
    const NAME: &'static str = "eel";
    const TICK_RATE: u32 = 60;

    fn init(_: &(), _seed: u32) -> Result<EelState, ConfigError> {
        Ok(EelState {
            head: v(-1500, 400, 0),
            yaw: Angle::from_degrees(-90).bits(),
            bend: 0,
            wave: 0,
            meals: Vec::new(),
            size: 0,
            food: v(1500, 400, 800),
        })
    }

    fn tick(state: &mut EelState, inputs: &Inputs, ctx: &mut TickCtx) {
        let [aside, _] = inputs.players[0].axis;
        let to = state
            .way()
            .conjugate()
            .rotate(state.food.sub_sat(state.head));
        // Without a player it turns to its food.
        let aside = match (aside, to) {
            (0, to) if to.z > Fx::ZERO => i32::from(to.x > Fx::ZERO) * 254 - 127,
            (0, to) => (to.x.0 >> 8).clamp(-127, 127),
            (aside, _) => i32::from(aside),
        };
        let most = Angle::from_degrees(2).bits() as i32;
        state.bend += (aside * (most / 127) - state.bend) / 12;
        state.yaw = state.yaw.wrapping_sub(state.bend as u32);
        state.wave = state.wave.wrapping_add(Angle::from_degrees(6).bits());
        let ahead = state.way().rotate(v(0, 0, -36));
        state.head = state.head.add_sat(ahead);
        let [x, z] = POND.map(mm);
        state.head.x = state.head.x.max(Fx::ZERO.sub_sat(x)).min(x);
        state.head.z = state.head.z.max(Fx::ZERO.sub_sat(z)).min(z);
        let before = state.meals.len();
        state.meals.iter_mut().for_each(|ticks| *ticks += 1);
        state.meals.retain(|ticks| *ticks < DIGEST);
        state.size += (before - state.meals.len()) as u32;
        if state.food.sub_sat(state.head).length() < mm(420) {
            state.meals.push(0);
            let random = ctx.rand(1, 0);
            let [x, z] = [(random, POND[0]), (random >> 16, POND[1])]
                .map(|(r, most)| (r % 1600) as i32 * most / 1000 - most * 8 / 10);
            state.food = v(x, 400, z);
        }
    }

    fn hash(state: &EelState, h: &mut StateHasher) {
        for v in [state.head, state.food] {
            [v.x, v.y, v.z].iter().for_each(|v| h.write_fx(*v));
        }
        h.write_i32(state.bend);
        for n in [state.yaw, state.wave, state.size, state.meals.len() as u32] {
            h.write_u32(n);
        }
        state.meals.iter().for_each(|ticks| h.write_u32(*ticks));
    }

    fn draw_3d(state: &EelState, out: &mut DrawList3d) {
        let color = |r, g, b| Color::Rgba(rgb(r, g, b));
        let still = |pos| Pose3d {
            pos,
            rot: QuatFx::IDENTITY,
        };
        let projection = Projection3d::Perspective {
            fov_y: Angle::from_degrees(42),
            near: Fx::ratio(1, 10),
            far: Fx::from_int(80),
        };
        let [eye, target] = [v(0, 7500, 7600), v(0, 0, 500)].map(|p| WorldPos3::ORIGIN.offset(p));
        out.set_camera(Camera3d::look_at(eye, target, Vec3Fx::Y, projection));
        out.set_environment(Environment3d {
            sky: Sky3d::Gradient {
                zenith: color(120, 190, 210),
                horizon: color(190, 220, 210),
                nadir: color(40, 80, 90),
            },
            ambient_intensity: Fx::ratio(1, 2),
            tonemap: Tonemap3d::Aces,
            ..Environment3d::default()
        });
        let sun = DrawItem3d::Light {
            kind: Light3dKind::Directional {
                direction: v(-500, -1000, -400),
            },
            color: color(255, 244, 220),
            intensity: Fx::from_int(3),
            shadows: true,
        };
        out.push(1, sun);
        let solid = |pos, scale, shape, paint| DrawItem3d::Primitive {
            pose: still(pos),
            scale,
            shape,
            material: Material3d::pbr(paint),
            cast_shadows: true,
        };
        let ground = WorldPos3::ORIGIN.offset(v(0, -500, 0));
        let sand = solid(
            ground,
            v(30_000, 1000, 24_000),
            Primitive3d::Box,
            color(196, 170, 120),
        );
        out.push(2, sand);
        let shrimp = solid(
            WorldPos3::ORIGIN.offset(state.food),
            v(260, 260, 260),
            Primitive3d::Sphere,
            color(240, 90, 80),
        );
        out.push(3, shrimp);
        let skin_pose = state.skeleton().skin_pose(&RIG, out);
        let eel = DrawItem3d::RiggedMesh {
            pose: Pose3d {
                pos: state.at_head(Vec3Fx::ZERO),
                rot: state.way(),
            },
            scale: Vec3Fx::ONE,
            mesh: body(state.size, &state.meals),
            skin_pose,
            material: Material3d {
                roughness: 70,
                ..Material3d::pbr(Color::White)
            },
            textures: None,
            cast_shadows: true,
        };
        out.push(4, eel);
    }

    fn draw(_: &EelState, _: &mut DrawList) {}
}
