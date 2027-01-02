//! Headless 3D ragdoll sample: an animated articulated humanoid strides forward, transitions into
//! rigid-body ragdoll physics with inherited tick velocity, falls onto an ordinary-sized floor, and
//! blends back to animation (with an optional partial-ragdoll arm mode).

use linterna::d3::{Environment3d, Light3dKind, Sky3d, Tonemap3d};
use linterna::fixed::Affine3;
use linterna::geom3d::Convex3;
use linterna::physics3d::ragdoll::{RagdollDef, RagdollState, propose_ragdoll, subtree_bones};
use linterna::physics3d::skel3d::{Bone3dId, BoneData3d, Pose3dEval, Skeleton3d, SkeletonData3d};
use linterna::physics3d::{
    Body3dDef, BodyKind3d, Collider3dDef, ColliderShape3d, CollisionFilter, FixedPhysics3d,
    Physics3dBackend, Physics3dConfig, Pose3, Velocity3,
};
use linterna::prelude::*;
use serde::{Deserialize, Serialize};
use std::sync::LazyLock;

const FALL_TICK: u32 = 30;
const RECOVER_TICK: u32 = 130;
const RECOVER_TICKS: u32 = 30;

fn cm(n: i32) -> Fx {
    Fx::ratio(n, 100)
}

fn v(x: i32, y: i32, z: i32) -> Vec3Fx {
    Vec3Fx::new(cm(x), cm(y), cm(z))
}

fn bone(name: &str, parent: Option<u16>, pos: [i32; 3]) -> BoneData3d {
    BoneData3d {
        name: name.into(),
        parent: parent.map(Bone3dId),
        rest_pos: v(pos[0], pos[1], pos[2]),
        rest_rot: QuatFx::IDENTITY,
        rest_scale: Vec3Fx::ONE,
        inverse_bind: Affine3::IDENTITY,
    }
}

static RIG: LazyLock<SkeletonData3d> = LazyLock::new(|| {
    SkeletonData3d::new(vec![
        bone("pelvis", None, [0, 92, 0]),
        bone("torso", Some(0), [0, 42, 0]),
        bone("head", Some(1), [0, 34, 0]),
        bone("arm_l", Some(1), [-26, 30, 0]),
        bone("forearm_l", Some(3), [0, -28, 0]),
        bone("arm_r", Some(1), [26, 30, 0]),
        bone("forearm_r", Some(5), [0, -28, 0]),
        bone("thigh_l", Some(0), [-14, -4, 0]),
        bone("shin_l", Some(7), [0, -44, 0]),
        bone("thigh_r", Some(0), [14, -4, 0]),
        bone("shin_r", Some(9), [0, -44, 0]),
        bone("crest", Some(2), [0, 22, 0]),
    ])
    .expect("humanoid rig")
    .bound_at_rest()
    .expect("bound at rest")
});

static RAGDOLL_DEF: LazyLock<RagdollDef> = LazyLock::new(|| {
    let mut def = propose_ragdoll(&RIG).expect("proposed ragdoll");
    // Leave the crest bone unbodied so the sample also exercises unbodied bones riding on a body.
    let crest = RIG.bone_id("crest").unwrap();
    def.bodies.retain(|b| b.bone != crest);
    def
});

static MESH: LazyLock<RiggedMesh3d> = LazyLock::new(build_humanoid_mesh);

fn push_box(
    data: &mut MeshData3d,
    skin: &mut Vec<SkinWeights3d>,
    bone: u16,
    center: Vec3Fx,
    half: Vec3Fx,
    color: Rgba,
) {
    let faces: [([i32; 3], [[i32; 3]; 4]); 6] = [
        ([0, 0, 1], [[-1, -1, 1], [1, -1, 1], [1, 1, 1], [-1, 1, 1]]),
        (
            [0, 0, -1],
            [[1, -1, -1], [-1, -1, -1], [-1, 1, -1], [1, 1, -1]],
        ),
        ([1, 0, 0], [[1, -1, 1], [1, -1, -1], [1, 1, -1], [1, 1, 1]]),
        (
            [-1, 0, 0],
            [[-1, -1, -1], [-1, -1, 1], [-1, 1, 1], [-1, 1, -1]],
        ),
        ([0, 1, 0], [[-1, 1, 1], [1, 1, 1], [1, 1, -1], [-1, 1, -1]]),
        (
            [0, -1, 0],
            [[-1, -1, -1], [1, -1, -1], [1, -1, 1], [-1, -1, 1]],
        ),
    ];
    for (n, corners) in faces {
        let base = data.positions.len() as u32;
        let normal = Vec3Fx::new(Fx::from_int(n[0]), Fx::from_int(n[1]), Fx::from_int(n[2]));
        for c in corners {
            let p = Vec3Fx::new(
                center.x.add_sat(half.x.mul_sat(Fx::from_int(c[0]))),
                center.y.add_sat(half.y.mul_sat(Fx::from_int(c[1]))),
                center.z.add_sat(half.z.mul_sat(Fx::from_int(c[2]))),
            );
            data.positions.push(p);
            data.normals.push(normal);
            data.colors.push(color);
            skin.push(SkinWeights3d::one(bone));
        }
        data.indices
            .extend([base, base + 1, base + 2, base, base + 2, base + 3]);
    }
}

fn build_humanoid_mesh() -> RiggedMesh3d {
    let rest = RIG.setup_world_transforms();
    let (mut data, mut skin) = (MeshData3d::default(), Vec::new());
    let tunic = Rgba::rgb(212, 68, 52);
    let sleeve = Rgba::rgb(228, 170, 96);
    let trouser = Rgba::rgb(52, 82, 134);
    let helmet = Rgba::rgb(242, 198, 88);
    let crest = Rgba::rgb(246, 232, 180);

    let parts: [(u16, [i32; 3], [i32; 3], Rgba); 12] = [
        (0, [0, 12, 0], [18, 16, 13], tunic),
        (1, [0, 18, 0], [21, 21, 14], tunic),
        (2, [0, 11, 0], [13, 14, 13], helmet),
        (3, [0, -14, 0], [7, 14, 7], sleeve),
        (4, [0, -13, 0], [6, 13, 6], sleeve),
        (5, [0, -14, 0], [7, 14, 7], sleeve),
        (6, [0, -13, 0], [6, 13, 6], sleeve),
        (7, [0, -21, 0], [8, 21, 8], trouser),
        (8, [0, -21, 0], [7, 21, 7], trouser),
        (9, [0, -21, 0], [8, 21, 8], trouser),
        (10, [0, -21, 0], [7, 21, 7], trouser),
        (11, [0, 4, 0], [4, 7, 10], crest),
    ];
    for (bone_idx, off, half, color) in parts {
        let center = rest[usize::from(bone_idx)].apply(v(off[0], off[1], off[2]));
        push_box(
            &mut data,
            &mut skin,
            bone_idx,
            center,
            v(half[0], half[1], half[2]),
            color,
        );
    }
    let mesh = GeneratedMesh3d::new(data).expect("valid humanoid mesh");
    RiggedMesh3d::new(mesh, skin).expect("valid skin weights")
}

#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema,
)]
pub struct RagdollDemoConfig {
    /// Camera preset: 0 front-3/4, 1 right side, 2 back-3/4, 3 high overhead.
    pub camera_angle: u8,
    /// When true, only the right arm ragdolls while the character keeps walking.
    pub partial_arm: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RagdollDemoState {
    pub tick: u32,
    pub camera_angle: u8,
    pub partial_arm: bool,
    #[serde(with = "linterna::game::serde_fx")]
    pub walk_z: Fx,
    pub physics: FixedPhysics3d,
    pub ragdoll: RagdollState,
    pub skeleton: Skeleton3d,
}

impl RagdollDemoState {
    pub fn root_pose(&self) -> Pose3d {
        Pose3d {
            pos: WorldPos3::from_units(Fx::ZERO, Fx::ZERO, self.walk_z),
            rot: QuatFx::IDENTITY,
        }
    }

    pub fn head_world_y(&self) -> Fx {
        let pose = self.skeleton.evaluate(&RIG);
        pose.world_pos(Bone3dId(2)).y
    }
}

fn anim_pose(tick: u32, stride_active: bool) -> Pose3dEval {
    let mut pose = RIG.setup_pose_eval();
    if !stride_active {
        return pose;
    }
    let phase = Angle::from_degrees(((tick * 9) % 360) as i32);
    let swing = phase.sin();
    let deg = |s: Fx, amp: i32| Angle::from_degrees(s.mul_sat(Fx::from_int(amp)).0 >> 16);
    // Slight forward lean while running so full ragdoll pitches forward naturally.
    pose.local[1].rot = QuatFx::from_axis_angle(Vec3Fx::X, Angle::from_degrees(-16));
    pose.local[7].rot = QuatFx::from_axis_angle(Vec3Fx::X, deg(swing, 28));
    pose.local[9].rot = QuatFx::from_axis_angle(Vec3Fx::X, deg(swing.neg(), 28));
    pose.local[3].rot = QuatFx::from_axis_angle(Vec3Fx::X, deg(swing.neg(), 24));
    pose.local[5].rot = QuatFx::from_axis_angle(Vec3Fx::X, deg(swing, 24));
    pose
}

fn make_world() -> FixedPhysics3d {
    let mut world = FixedPhysics3d::new_world(Physics3dConfig::standard(60, WorldPos3::ORIGIN));
    // Ordinary 12x1x12 floor box (avoids very large floor sweep fault).
    let floor = world.add_body(Body3dDef {
        kind: BodyKind3d::Static,
        pose: Pose3 {
            position: WorldPos3::from_units(Fx::ZERO, Fx::ratio(-1, 2), Fx::ZERO),
            rotation: QuatFx::IDENTITY,
        },
        velocity: Velocity3::default(),
    });
    world
        .add_collider(Collider3dDef {
            body: floor,
            local_pos: Vec3Fx::ZERO,
            local_rot: QuatFx::IDENTITY,
            shape: ColliderShape3d::Convex(Convex3::Box3 {
                half_extents: Vec3Fx::new(Fx::from_int(6), Fx::ratio(1, 2), Fx::from_int(6)),
            }),
            filter: CollisionFilter::ALL,
            friction: Fx::ratio(7, 10),
            restitution: Fx::ZERO,
            is_sensor: false,
        })
        .expect("floor collider");
    world
}

pub struct RagdollDemo;

impl Game for RagdollDemo {
    type Config = RagdollDemoConfig;
    type State = RagdollDemoState;
    const NAME: &'static str = "ragdoll_demo";
    const TICK_RATE: u32 = 60;

    fn init(cfg: &RagdollDemoConfig, _seed: u32) -> Result<RagdollDemoState, ConfigError> {
        let mut skeleton = Skeleton3d::new();
        skeleton.set_pose_override(Some(anim_pose(0, true)));
        Ok(RagdollDemoState {
            tick: 0,
            camera_angle: cfg.camera_angle,
            partial_arm: cfg.partial_arm,
            walk_z: Fx::ratio(3, 2),
            physics: make_world(),
            ragdoll: RagdollState::default(),
            skeleton,
        })
    }

    fn tick(state: &mut RagdollDemoState, _inputs: &Inputs, _ctx: &mut TickCtx) {
        let prev_root = state.root_pose();
        let walking = state.partial_arm || state.tick < FALL_TICK;
        let prev_anim = anim_pose(state.tick, walking);
        state.tick = state.tick.saturating_add(1);
        if walking {
            state.walk_z = state.walk_z.sub_sat(Fx::ratio(3, 100));
        }
        let curr_root = state.root_pose();
        let curr_anim = anim_pose(state.tick, walking);

        if state.partial_arm {
            if state.tick == 20 {
                let arm = subtree_bones(&RIG, Bone3dId(5));
                state.ragdoll = RagdollState::start_partial(
                    &mut state.physics,
                    &RIG,
                    &RAGDOLL_DEF,
                    &arm,
                    prev_root,
                    &prev_anim,
                    curr_root,
                    &curr_anim,
                )
                .expect("start partial ragdoll");
            }
            if state.ragdoll.is_active() {
                state.ragdoll.sync_kinematic(
                    &mut state.physics,
                    &RIG,
                    &RAGDOLL_DEF,
                    prev_root,
                    &prev_anim,
                    curr_root,
                    &curr_anim,
                );
                state.physics.step();
            }
        } else {
            if state.tick == FALL_TICK {
                state.ragdoll = RagdollState::start(
                    &mut state.physics,
                    &RIG,
                    &RAGDOLL_DEF,
                    prev_root,
                    &prev_anim,
                    curr_root,
                    &curr_anim,
                )
                .expect("start ragdoll");
                // Add a small forward-and-sideways trip impulse so the fall is crisp and readable.
                for e in state.ragdoll.entries() {
                    if let Some(st) = state.physics.body_state(e.body) {
                        let extra = Vec3Fx::new(Fx::ratio(2, 5), Fx::ZERO, Fx::ratio(-3, 2));
                        state.physics.set_body_velocity(
                            e.body,
                            Velocity3 {
                                linear: st.velocity.linear.add_sat(extra),
                                angular: st.velocity.angular.add_sat(Vec3Fx::new(
                                    Fx::from_int(-2),
                                    Fx::ZERO,
                                    Fx::ZERO,
                                )),
                            },
                        );
                    }
                }
            }
            if state.tick == RECOVER_TICK && state.ragdoll.is_active() {
                let snap = state.ragdoll.read_pose(
                    &state.physics,
                    &RIG,
                    &RAGDOLL_DEF,
                    curr_root,
                    &curr_anim,
                );
                state
                    .ragdoll
                    .begin_blend_from_snapshot(&mut state.physics, snap, RECOVER_TICKS);
            }
            if state.ragdoll.is_active() {
                state.physics.step();
            }
            if state.ragdoll.is_blending() {
                state.ragdoll.step_blend(&mut state.physics);
            }
        }

        let final_pose =
            state
                .ragdoll
                .evaluate_pose(&state.physics, &RIG, &RAGDOLL_DEF, curr_root, &curr_anim);
        state.skeleton.set_pose_override(Some(final_pose));
    }

    fn hash(state: &RagdollDemoState, h: &mut StateHasher) {
        h.write_u32(state.tick);
        h.write_u32(u32::from(state.camera_angle) | (u32::from(state.partial_arm) << 8));
        h.write_fx(state.walk_z);
        state.physics.hash_into(h);
        state.ragdoll.hash_into(h);
        state.skeleton.hash_into(h);
    }

    fn draw_3d(state: &RagdollDemoState, out: &mut DrawList3d) {
        let color = |r, g, b| Color::Rgba(Rgba::rgb(r, g, b));
        let focus_pos = if let Some(rp) = state.ragdoll.root_pose(&state.physics, &RAGDOLL_DEF) {
            let d = WorldPos3::ORIGIN.delta_to(rp.pos);
            WorldPos3::from_units(d.x, Fx::ratio(7, 10), d.z)
        } else {
            WorldPos3::from_units(Fx::ZERO, Fx::ratio(9, 10), state.walk_z)
        };
        let offsets = [
            v(220, 145, 280),
            v(340, 125, 0),
            v(-240, 150, -280),
            v(0, 420, 110),
        ];
        let eye = focus_pos.offset(offsets[usize::from(state.camera_angle % 4)]);
        out.set_camera(Camera3d::look_at(
            eye,
            focus_pos,
            Vec3Fx::Y,
            Projection3d::Perspective {
                fov_y: Angle::from_degrees(48),
                near: Fx::ratio(1, 10),
                far: Fx::from_int(80),
            },
        ));
        out.set_environment(Environment3d {
            sky: Sky3d::Gradient {
                zenith: color(76, 112, 168),
                horizon: color(182, 200, 220),
                nadir: color(86, 94, 104),
            },
            ambient_intensity: Fx::ratio(1, 2),
            tonemap: Tonemap3d::Aces,
            ..Environment3d::default()
        });
        out.push(
            1,
            DrawItem3d::Light {
                kind: Light3dKind::Directional {
                    direction: v(-50, -100, -40),
                },
                color: color(255, 246, 232),
                intensity: Fx::from_int(3),
                shadows: true,
            },
        );
        out.push(
            2,
            DrawItem3d::Light {
                kind: Light3dKind::Point {
                    pos: focus_pos.offset(v(-260, 240, -280)),
                    range: Fx::from_int(16),
                },
                color: color(236, 232, 224),
                intensity: Fx::from_int(8),
                shadows: false,
            },
        );
        let tiles = [color(110, 120, 132), color(128, 138, 150)];
        for i in 0..36 {
            let (gx, gz) = (i % 6, i / 6);
            out.push(
                10 + i as u32,
                DrawItem3d::Primitive {
                    pose: Pose3d {
                        pos: WorldPos3::from_units(
                            Fx::from_int(gx * 2 - 5),
                            Fx::ratio(-1, 2),
                            Fx::from_int(gz * 2 - 5),
                        ),
                        rot: QuatFx::IDENTITY,
                    },
                    scale: Vec3Fx::new(Fx::from_int(2), Fx::ONE, Fx::from_int(2)),
                    shape: Primitive3d::Box,
                    material: Material3d::pbr(tiles[((gx + gz) % 2) as usize]),
                    cast_shadows: false,
                },
            );
        }
        let skin_pose = state.skeleton.skin_pose(&RIG, out);
        out.push(
            100,
            DrawItem3d::RiggedMesh {
                pose: state.root_pose(),
                scale: Vec3Fx::ONE,
                mesh: MESH.clone(),
                skin_pose,
                material: Material3d {
                    roughness: 75,
                    ..Material3d::pbr(Color::White)
                },
                textures: None,
                cast_shadows: true,
            },
        );
    }

    fn draw(_: &RagdollDemoState, _: &mut DrawList) {}
}
