//! Golden-hour 3D proving ground: FPS `LockedLook`, `TileExtrusion` courtyard, `FixedPhysics3d`, and 2P netplay.

use linterna::d3::{
    Environment3d, Fog3d, Light3dKind, Shading3d, Sky3d, TileExtrusionSpec, Tonemap3d,
};
use linterna::game::{Netplay, mouse_buttons};
use linterna::prelude::*;
use serde::{Deserialize, Serialize};

const ARENA: usize = 12;
const DOOR_OPEN_Y: i32 = 6;
const DOOR_CLOSED_Y: i32 = 5;

fn arena_heights() -> Vec<u16> {
    let mut h = vec![1u16; ARENA * ARENA];
    for r in 0..ARENA {
        for c in 0..ARENA {
            if r == 0 || c == 0 || r + 1 == ARENA || c + 1 == ARENA {
                h[r * ARENA + c] = 4;
            } else if matches!((c, r), (3, 3) | (8, 3) | (3, 8) | (8, 8)) {
                h[r * ARENA + c] = 3;
            } else {
                h[r * ARENA + c] = 0;
            }
        }
    }
    h
}

#[derive(Clone, Debug, Serialize, Deserialize, schemars::JsonSchema)]
pub struct Arena3dConfig {
    pub move_speed_q16: i32,
    #[cfg(feature = "d3")]
    pub scene: linterna::scene3d::Scene3dDoc,
}

impl Default for Arena3dConfig {
    fn default() -> Self {
        serde_json::from_str(include_str!("../arena_3d.json")).expect("valid arena_3d.json")
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Target3d {
    pub x_q16: i32,
    pub y_q16: i32,
    pub z_q16: i32,
    pub dir: i8,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Bolt3d {
    pub pos_q16: [i32; 3],
    pub vel_q16: [i32; 3],
    pub life: u8,
}

pub type Config = Arena3dConfig;
pub const ACTOR_ID: u32 = 1_090;
pub const HELD_ITEM_ID: u32 = 1_091;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Arena3dState {
    pub pos_q16: [i32; 3],
    pub p2_pos_q16: [i32; 3],
    pub yaw_bits: u32,
    pub pitch_bits: i32,
    pub look: LookTracker,
    pub targets: [Target3d; 3],
    pub bolts: Vec<Bolt3d>,
    pub prev_fire: bool,
    pub prev_door: bool,
    pub cooldown: u8,
    pub score: u32,
    pub hits: u32,
    pub tick: u32,
    #[serde(default)]
    pub objectives_mask: u8,
    pub speed_q16: i32,
    #[serde(with = "linterna::game::serde_pos3")]
    pub door_blocker: WorldPos3,
    #[cfg(feature = "d3")]
    pub char_states: [linterna::physics3d::Character3dState; 2],
    #[cfg(feature = "d3")]
    pub vel_y_q16: [i32; 2],
    #[cfg(feature = "d3")]
    pub physics: linterna::physics3d::FixedPhysics3d,
    #[cfg(feature = "d3")]
    pub door_body: linterna::physics3d::Body3dId,
    #[cfg(feature = "d3")]
    pub crate_bodies: [linterna::physics3d::Body3dId; 2],
    #[cfg(feature = "d3")]
    pub actor_rig: linterna::skel3d::SkeletonData3d,
    #[cfg(feature = "d3")]
    pub actor: linterna::skel3d::Skeleton3d,
    #[cfg(feature = "d3")]
    pub actor_running: bool,
    #[cfg(feature = "d3")]
    pub actor_yaw_bits: u32,
    #[cfg(feature = "d3")]
    #[serde(with = "linterna::game::serde_pos3")]
    pub held_item_pos: WorldPos3,
    #[cfg(feature = "d3")]
    #[serde(with = "linterna::game::serde_quat")]
    pub held_item_rot: QuatFx,
    #[cfg(feature = "d3")]
    #[serde(skip)]
    pub scene: linterna::scene3d::Scene3d,
}

impl Arena3dState {
    pub fn remaining_objectives(&self) -> u32 {
        2u32.saturating_sub((self.objectives_mask & 0b11).count_ones())
    }

    pub fn held_item_pose(&self) -> Pose3d {
        #[cfg(feature = "d3")]
        {
            Pose3d {
                pos: self.held_item_pos,
                rot: self.held_item_rot,
            }
        }
        #[cfg(not(feature = "d3"))]
        {
            Pose3d {
                pos: WorldPos3::from_units(
                    Fx(self.p2_pos_q16[0]),
                    Fx(self.p2_pos_q16[1]),
                    Fx(self.p2_pos_q16[2]),
                ),
                rot: QuatFx::IDENTITY,
            }
        }
    }
}

pub struct Arena3d;

fn eye_camera(state: &Arena3dState) -> Camera3d {
    Camera3d {
        eye: WorldPos3::from_units(
            Fx(state.pos_q16[0]),
            Fx(state.pos_q16[1]),
            Fx(state.pos_q16[2]),
        ),
        orientation: QuatFx::from_yaw_pitch_roll(
            Angle::from_bits(state.yaw_bits),
            Angle::from_bits(state.pitch_bits as u32),
            Angle::ZERO,
        ),
        projection: Projection3d::Perspective {
            fov_y: Angle::from_degrees(68),
            near: Fx::ratio(1, 5),
            far: Fx::from_int(100),
        },
        viewport: Viewport::FULL,
    }
}

fn spawn_target(ctx: &TickCtx, idx: u32) -> Target3d {
    let col = (ctx.rand(1, idx) % 8) as i32 + 2;
    let row = (ctx.rand(2, idx) % 4) as i32 + 2;
    Target3d {
        x_q16: Fx::from_int(col * 2 + 1).raw(),
        y_q16: Fx::from_int(3).raw(),
        z_q16: Fx::from_int(row * 2 + 1).raw(),
        dir: if ctx.rand(3, idx).is_multiple_of(2) {
            1
        } else {
            -1
        },
    }
}

#[cfg(feature = "d3")]
fn char_cfg() -> linterna::physics3d::Character3dConfig {
    linterna::physics3d::Character3dConfig {
        half_height: Fx::ratio(1, 2),
        radius: Fx::ratio(2, 5),
        max_slope: Angle::from_degrees(45),
        max_step_height: Fx::ratio(35, 100),
        snap_down: Fx::ratio(2, 5),
        skin_width: Fx::ratio(1, 50),
    }
}

#[cfg(feature = "d3")]
fn build_physics(
    scene: &linterna::scene3d::Scene3d,
) -> (
    linterna::physics3d::FixedPhysics3d,
    linterna::physics3d::Body3dId,
    [linterna::physics3d::Body3dId; 2],
) {
    use linterna::geom3d::Convex3;
    use linterna::physics3d::{
        Body3dDef, BodyKind3d, Collider3dDef, ColliderShape3d, CollisionFilter, FixedPhysics3d,
        Physics3dBackend, Physics3dConfig, Pose3, Velocity3,
    };

    let mut w = FixedPhysics3d::new_world(Physics3dConfig::standard(60, WorldPos3::ORIGIN));
    let mut add_box = |kind, pos: WorldPos3, rot, half| {
        let b = w.add_body(Body3dDef {
            kind,
            pose: Pose3 {
                position: pos,
                rotation: rot,
            },
            velocity: Velocity3::default(),
        });
        w.add_collider(Collider3dDef {
            body: b,
            local_pos: Vec3Fx::ZERO,
            local_rot: QuatFx::IDENTITY,
            shape: ColliderShape3d::Convex(Convex3::Box3 { half_extents: half }),
            filter: CollisionFilter::ALL,
            friction: Fx::ratio(1, 2),
            restitution: Fx::ZERO,
            is_sensor: false,
        });
        b
    };

    for name in [
        "floor_south",
        "floor_north",
        "divider_left",
        "divider_right",
        "divider_lintel",
    ] {
        if let Some(id) = scene.node_by_name(name)
            && let Some((pos, rot, s)) = scene.world_pose(id)
        {
            let half = Vec3Fx::new(
                s.x.div_sat(Fx::from_int(2)),
                s.y.div_sat(Fx::from_int(2)),
                s.z.div_sat(Fx::from_int(2)),
            );
            add_box(BodyKind3d::Static, pos, rot, half);
        }
    }

    let (dp, dr, ds) = scene
        .node_by_name("door_blocker")
        .and_then(|id| scene.world_pose(id))
        .expect("door_blocker node");
    let dhalf = Vec3Fx::new(
        ds.x.div_sat(Fx::from_int(2)),
        ds.y.div_sat(Fx::from_int(2)),
        ds.z.div_sat(Fx::from_int(2)),
    );
    let door_body = add_box(BodyKind3d::Kinematic, dp, dr, dhalf);

    let heights = arena_heights();
    for r in 0..ARENA {
        for c in 0..ARENA {
            let h = heights[r * ARENA + c];
            if h > 0 {
                let hy = Fx::ratio(i32::from(h), 2);
                add_box(
                    BodyKind3d::Static,
                    WorldPos3::from_units(
                        Fx::from_int((c * 2 + 1) as i32),
                        hy,
                        Fx::from_int((r * 2 + 1) as i32),
                    ),
                    QuatFx::IDENTITY,
                    Vec3Fx::new(Fx::ONE, hy, Fx::ONE),
                );
            }
        }
    }

    add_box(
        BodyKind3d::Static,
        WorldPos3::from_units(Fx::ratio(11, 2), Fx::ratio(9, 8), Fx::ratio(31, 2)),
        QuatFx::IDENTITY,
        Vec3Fx::new(Fx::ratio(6, 5), Fx::ratio(1, 8), Fx::ratio(3, 4)),
    );
    add_box(
        BodyKind3d::Static,
        WorldPos3::from_units(Fx::ratio(11, 2), Fx::ratio(5, 4), Fx::from_int(14)),
        QuatFx::IDENTITY,
        Vec3Fx::new(Fx::ratio(6, 5), Fx::ratio(1, 4), Fx::ratio(3, 4)),
    );

    let crate_half = Vec3Fx::splat(Fx::ratio(3, 5));
    let dyn_kind = BodyKind3d::Dynamic {
        mass: Fx::from_int(2),
        ccd: false,
        can_sleep: true,
    };
    let c0 = add_box(
        dyn_kind,
        WorldPos3::from_units(Fx::from_int(6), Fx::ratio(8, 5), Fx::from_int(12)),
        QuatFx::IDENTITY,
        crate_half,
    );
    let c1 = add_box(
        dyn_kind,
        WorldPos3::from_units(Fx::ratio(35, 2), Fx::ratio(8, 5), Fx::from_int(13)),
        QuatFx::IDENTITY,
        crate_half,
    );
    (w, door_body, [c0, c1])
}

#[cfg(feature = "d3")]
fn build_actor_rig() -> Result<linterna::skel3d::SkeletonData3d, ConfigError> {
    let idx = usize::from(crate::models::HERO_ACTOR.index);
    let hero = linterna::assets3d::L3dSimBundle::decode(crate::models::MODELS.blobs[idx]).map_err(
        |e| ConfigError::Invalid {
            field: "models".into(),
            problem: e.to_string(),
        },
    )?;
    let rig =
        linterna::skel3d::SkeletonData3d::from_sim(&hero).map_err(|e| ConfigError::Invalid {
            field: "models".into(),
            problem: e.to_string(),
        })?;
    let hand_bone = rig.bone_id("hand_r").map(|b| b.0);
    Ok(rig.with_sockets(vec![linterna::assets3d::Socket3d {
        name: "hand_r".into(),
        bone: hand_bone,
        local_pos: Vec3Fx::new(Fx::ZERO, Fx::ratio(-1, 10), Fx::ratio(-1, 5)),
        local_rot: QuatFx::IDENTITY,
    }]))
}

#[cfg(feature = "d3")]
fn actor_root_pose(p2_pos_q16: [i32; 3], yaw_bits: u32) -> Pose3d {
    Pose3d {
        pos: WorldPos3::from_units(
            Fx(p2_pos_q16[0]),
            Fx(p2_pos_q16[1]).sub_sat(Fx::ratio(9, 10)),
            Fx(p2_pos_q16[2]),
        ),
        rot: QuatFx::from_axis_angle(Vec3Fx::Y, Angle::from_bits(yaw_bits)),
    }
}

#[cfg(feature = "d3")]
fn facing_yaw_bits(dx: i32, dz: i32) -> Option<u32> {
    let deg = match (dx.signum(), dz.signum()) {
        (0, -1) => 0,
        (-1, -1) => 45,
        (-1, 0) => 90,
        (-1, 1) => 135,
        (0, 1) => 180,
        (1, 1) => 225,
        (1, 0) => 270,
        (1, -1) => 315,
        _ => return None,
    };
    Some(Angle::from_degrees(deg).bits())
}

#[cfg(feature = "d3")]
fn pose_skinned_actor(
    actor: &mut linterna::skel3d::Skeleton3d,
    rig: &linterna::skel3d::SkeletonData3d,
    physics: &linterna::physics3d::FixedPhysics3d,
    root: Pose3d,
    p1_eye: WorldPos3,
    scene: &mut linterna::scene3d::Scene3d,
) -> Pose3d {
    use linterna::physics3d::{CollisionFilter, Physics3dBackend};
    use linterna::skel3d::{LookAtIk3d, TwoBoneIk3d};

    let mut pose = actor.anim.evaluate(rig);
    let foot_clearance = Fx::ratio(1, 12);
    for (u_name, l_name, e_name) in [
        ("thigh_l", "shin_l", "foot_l"),
        ("thigh_r", "shin_r", "foot_r"),
    ] {
        if let (Some(upper), Some(lower), Some(effector)) = (
            rig.bone_id(u_name),
            rig.bone_id(l_name),
            rig.bone_id(e_name),
        ) {
            let hip_local = pose.world_pos(upper);
            let foot_local = pose.world_pos(effector);
            let ray_start = root.pos.offset(root.rot.rotate(Vec3Fx::new(
                foot_local.x,
                hip_local.y,
                foot_local.z,
            )));
            if let Some(hit) = physics.raycast(
                ray_start,
                Vec3Fx::Y.neg(),
                Fx::from_int(2),
                CollisionFilter::ALL,
            ) {
                let ground_local_y = hip_local.y.sub_sat(hit.distance);
                let target_y = ground_local_y
                    .add_sat(foot_clearance)
                    .clamp(Fx::ratio(-1, 5), Fx::ratio(2, 5))
                    .max(foot_local.y);
                let ik = TwoBoneIk3d {
                    upper,
                    lower,
                    effector,
                    target_local: Vec3Fx::new(foot_local.x, target_y, foot_local.z),
                    pole_local: Vec3Fx::new(
                        foot_local.x,
                        hip_local.y.sub_sat(Fx::ratio(2, 5)),
                        Fx::from_int(-1),
                    ),
                    weight: Fx::ratio(4, 5),
                };
                pose.apply_two_bone_ik(rig, &ik);
            }
        }
    }
    if let Some(head) = rig.bone_id("head") {
        let to_eye = root.rot.conjugate().rotate(root.pos.delta_to(p1_eye));
        pose.apply_look_at_ik(
            rig,
            &LookAtIk3d {
                bone: head,
                target_local: to_eye,
                max_angle: Angle::from_degrees(45),
                weight: Fx::ratio(3, 5),
            },
        );
    }
    actor.set_pose_override(Some(pose));
    let held = actor.socket_world_pose(rig, root, "hand_r").unwrap_or(root);
    if let Some(hero_id) = scene.node_by_name("hero_actor") {
        let _ = scene.set_transform(
            hero_id,
            linterna::scene3d::Transform3d {
                pos: WorldPos3::ORIGIN.delta_to(root.pos),
                rot: root.rot,
                scale: Vec3Fx::ONE,
            },
        );
        if let Some(held_id) = scene.node_by_name("held_item") {
            let _ = scene.attach_to_socket(held_id, hero_id, actor, rig, "hand_r");
        }
    }
    held
}

#[cfg(feature = "d3")]
fn hash_physics(state: &Arena3dState, h: &mut StateHasher) {
    use linterna::physics3d::Physics3dBackend;
    state.char_states[0].hash_into(h);
    state.char_states[1].hash_into(h);
    for vy in state.vel_y_q16 {
        h.write_i32(vy);
    }
    state.physics.hash_into(h);
    state.actor.hash_into(h);
    state.actor_rig.hash_into(h);
    h.write_u32(u32::from(state.actor_running));
    h.write_u32(state.actor_yaw_bits);
    for c in state.held_item_pos.chunk {
        h.write_i32(c);
    }
    for l in state.held_item_pos.local {
        h.write_fx(l);
    }
    for q in state.held_item_rot.components_q30() {
        h.write_i32(q);
    }
}

#[cfg(not(feature = "d3"))]
fn hash_physics(_state: &Arena3dState, _h: &mut StateHasher) {}

impl Game for Arena3d {
    type Config = Arena3dConfig;
    type State = Arena3dState;
    const NAME: &'static str = "arena_3d";
    const TICK_RATE: u32 = 60;
    const NETPLAY: Netplay = Netplay::players(2, 2);

    fn init(config: &Self::Config, _seed: u32) -> Result<Self::State, ConfigError> {
        #[cfg(feature = "d3")]
        let (mut scene, door_blocker, physics, door_body, crate_bodies, actor_rig, mut actor) = {
            let mut scene = linterna::scene3d::Scene3d::from_doc(
                &config.scene,
                linterna::game::ContentSet::empty_ref(),
            )
            .map_err(|e| ConfigError::Invalid {
                field: "scene".into(),
                problem: e.to_string(),
            })?;
            scene.set_billboard_atlas(Some(&crate::sprites::ATLAS));
            let beacon = linterna::assets3d::L3dSimBundle::decode(crate::models::MODELS.blobs[0])
                .map_err(|e| ConfigError::Invalid {
                field: "models".into(),
                problem: e.to_string(),
            })?;
            scene.bind_named_sim(&[("beacon_prop", &beacon)]);
            if let Some(beacon_id) = scene.node_by_name("beacon_prop")
                && let Some(sock_id) = scene.socket_node(beacon_id, "prop_top")
                && let Some(orb_id) = scene.node_by_name("beacon_orb")
            {
                let _ = scene.reparent(orb_id, Some(sock_id));
            }
            let door_blocker = scene
                .node_by_name("door_blocker")
                .and_then(|id| scene.world_pose(id))
                .map(|(p, _, _)| p)
                .ok_or_else(|| ConfigError::Invalid {
                    field: "scene".into(),
                    problem: "missing door_blocker node".into(),
                })?;
            let (physics, door_body, crate_bodies) = build_physics(&scene);
            let actor_rig = build_actor_rig()?;
            let mut actor = linterna::skel3d::Skeleton3d::new();
            let idle_id = actor_rig
                .clip_id("idle")
                .ok_or_else(|| ConfigError::Invalid {
                    field: "models".into(),
                    problem: "missing idle clip".into(),
                })?;
            actor.anim.play(0, idle_id, true);
            (
                scene,
                door_blocker,
                physics,
                door_body,
                crate_bodies,
                actor_rig,
                actor,
            )
        };
        #[cfg(not(feature = "d3"))]
        let door_blocker = WorldPos3::from_units(
            Fx::from_int(12),
            Fx::from_int(DOOR_OPEN_Y),
            Fx::from_int(10),
        );
        #[cfg(feature = "d3")]
        let (char_states, pos_q16, p2_pos_q16, held_item) = {
            let p1_start =
                WorldPos3::from_units(Fx::from_int(12), Fx::ratio(48, 25), Fx::from_int(18));
            let p2_start =
                WorldPos3::from_units(Fx::from_int(15), Fx::ratio(48, 25), Fx::from_int(18));
            let mut cs = [
                linterna::physics3d::Character3dState::new(p1_start),
                linterna::physics3d::Character3dState::new(p2_start),
            ];
            let cc = char_cfg();
            let down = Vec3Fx::new(Fx::ZERO, Fx::ratio(-1, 20), Fx::ZERO);
            for s in &mut cs {
                linterna::physics3d::move_character_3d(
                    &physics,
                    &cc,
                    s,
                    down,
                    linterna::physics3d::CollisionFilter::ALL,
                );
            }
            let p1 = WorldPos3::ORIGIN.delta_to(cs[0].position);
            let p2 = WorldPos3::ORIGIN.delta_to(cs[1].position);
            let p1_pos = [p1.x.raw(), p1.y.add_sat(Fx::ratio(7, 25)).raw(), p1.z.raw()];
            let p2_pos = [p2.x.raw(), p2.y.raw(), p2.z.raw()];
            let root = actor_root_pose(p2_pos, 0);
            if let Ok(hero_id) = scene.spawn(
                "hero_actor",
                linterna::scene3d::Transform3d {
                    pos: WorldPos3::ORIGIN.delta_to(root.pos),
                    rot: root.rot,
                    scale: Vec3Fx::ONE,
                },
            ) {
                let _ = scene.spawn_child(
                    hero_id,
                    "held_item",
                    linterna::scene3d::Transform3d::IDENTITY,
                );
            }
            let p1_eye = WorldPos3::from_units(Fx(p1_pos[0]), Fx(p1_pos[1]), Fx(p1_pos[2]));
            let held =
                pose_skinned_actor(&mut actor, &actor_rig, &physics, root, p1_eye, &mut scene);
            (cs, p1_pos, p2_pos, held)
        };
        #[cfg(not(feature = "d3"))]
        let (pos_q16, p2_pos_q16) = (
            [
                Fx::from_int(12).raw(),
                Fx::ratio(11, 5).raw(),
                Fx::from_int(18).raw(),
            ],
            [
                Fx::from_int(15).raw(),
                Fx::ratio(48, 25).raw(),
                Fx::from_int(18).raw(),
            ],
        );
        Ok(Arena3dState {
            pos_q16,
            p2_pos_q16,
            yaw_bits: 0,
            pitch_bits: 0,
            look: LookTracker::default(),
            targets: [
                Target3d {
                    x_q16: Fx::from_int(6).raw(),
                    y_q16: Fx::from_int(3).raw(),
                    z_q16: Fx::from_int(6).raw(),
                    dir: 1,
                },
                Target3d {
                    x_q16: Fx::from_int(12).raw(),
                    y_q16: Fx::from_int(3).raw(),
                    z_q16: Fx::from_int(8).raw(),
                    dir: -1,
                },
                Target3d {
                    x_q16: Fx::from_int(18).raw(),
                    y_q16: Fx::from_int(3).raw(),
                    z_q16: Fx::from_int(6).raw(),
                    dir: 1,
                },
            ],
            bolts: Vec::new(),
            prev_fire: false,
            prev_door: false,
            cooldown: 0,
            score: 0,
            hits: 0,
            tick: 0,
            objectives_mask: 0,
            speed_q16: config.move_speed_q16.clamp(2_048, 32_768),
            door_blocker,
            #[cfg(feature = "d3")]
            char_states,
            #[cfg(feature = "d3")]
            vel_y_q16: [0, 0],
            #[cfg(feature = "d3")]
            physics,
            #[cfg(feature = "d3")]
            door_body,
            #[cfg(feature = "d3")]
            crate_bodies,
            #[cfg(feature = "d3")]
            actor_rig,
            #[cfg(feature = "d3")]
            actor,
            #[cfg(feature = "d3")]
            actor_running: false,
            #[cfg(feature = "d3")]
            actor_yaw_bits: 0,
            #[cfg(feature = "d3")]
            held_item_pos: held_item.pos,
            #[cfg(feature = "d3")]
            held_item_rot: held_item.rot,
            #[cfg(feature = "d3")]
            scene,
        })
    }

    fn pointer_3d(_state: &Self::State) -> Option<PointerMode3d> {
        Some(PointerMode3d::LockedLook)
    }

    fn tick(state: &mut Self::State, inputs: &Inputs, ctx: &mut TickCtx) {
        state.tick += 1;
        let [dyaw, dpitch] = state
            .look
            .step(inputs, 0, Angle::from_degrees(150), Self::TICK_RATE);
        state.yaw_bits = (i64::from(state.yaw_bits) + dyaw) as u32;
        let max_pitch = i64::from(Angle::from_degrees(65).bits() as i32);
        state.pitch_bits =
            (i64::from(state.pitch_bits) + dpitch).clamp(-max_pitch, max_pitch) as i32;

        let door_down =
            ((inputs.players[0].buttons | inputs.players[1].buttons) & buttons::SECONDARY) != 0;
        if door_down && !state.prev_door {
            let y = WorldPos3::ORIGIN.delta_to(state.door_blocker).y;
            let next_y = if y > Fx::from_int(4) {
                Fx::ratio(DOOR_CLOSED_Y, 2)
            } else {
                Fx::from_int(DOOR_OPEN_Y)
            };
            state.door_blocker = WorldPos3::from_units(Fx::from_int(12), next_y, Fx::from_int(10));
        }
        state.prev_door = door_down;

        let yaw_rot = QuatFx::from_axis_angle(Vec3Fx::Y, Angle::from_bits(state.yaw_bits));
        let fwd = yaw_rot.rotate(Vec3Fx::NEG_Z);
        let right = yaw_rot.rotate(Vec3Fx::X);
        let speed = Fx(state.speed_q16);

        #[cfg(feature = "d3")]
        {
            use linterna::physics3d::{
                CollisionFilter, Physics3dBackend, Pose3, move_character_3d,
            };
            let door_pose = Pose3 {
                position: state.door_blocker,
                rotation: QuatFx::IDENTITY,
            };
            state
                .physics
                .set_kinematic_target(state.door_body, door_pose);
            if let Some(did) = state.scene.node_by_name("door_blocker")
                && let Some(mut tr) = state.scene.node(did).map(|n| n.transform)
            {
                tr.pos = WorldPos3::ORIGIN.delta_to(state.door_blocker);
                let _ = state.scene.set_transform(did, tr);
            }
            state.physics.step();
            let cfg = char_cfg();
            for i in 0..2 {
                let pi = inputs.players[i];
                let mx = Fx::from_int(i32::from(pi.axis[0].signum())).mul_sat(speed);
                let mz = Fx::from_int(i32::from(pi.axis[1].signum())).mul_sat(speed);
                let (ax, az) = if i == 0 {
                    (
                        right.x.mul_sat(mx).add_sat(fwd.x.mul_sat(mz)),
                        right.z.mul_sat(mx).add_sat(fwd.z.mul_sat(mz)),
                    )
                } else {
                    (mx, mz.neg())
                };
                if (pi.buttons & buttons::INTERACT) != 0 && state.char_states[i].grounded {
                    state.vel_y_q16[i] = Fx::ratio(9, 50).raw();
                } else if state.char_states[i].grounded && state.vel_y_q16[i] < 0 {
                    state.vel_y_q16[i] = Fx::ratio(-1, 20).raw();
                } else {
                    state.vel_y_q16[i] = (state.vel_y_q16[i] - 800).max(Fx::ratio(-1, 2).raw());
                }
                let delta = Vec3Fx::new(ax, Fx(state.vel_y_q16[i]), az);
                move_character_3d(
                    &state.physics,
                    &cfg,
                    &mut state.char_states[i],
                    delta,
                    CollisionFilter::ALL,
                );
            }
            let p1 = WorldPos3::ORIGIN.delta_to(state.char_states[0].position);
            state.pos_q16 = [p1.x.raw(), p1.y.add_sat(Fx::ratio(7, 25)).raw(), p1.z.raw()];
            let p2 = WorldPos3::ORIGIN.delta_to(state.char_states[1].position);
            state.p2_pos_q16 = [p2.x.raw(), p2.y.raw(), p2.z.raw()];

            let p2_in = inputs.players[1];
            let dx = i32::from(p2_in.axis[0].signum());
            let dz = -i32::from(p2_in.axis[1].signum());
            if let Some(yaw) = facing_yaw_bits(dx, dz) {
                state.actor_yaw_bits = yaw;
            }
            let running = dx != 0 || dz != 0;
            if running != state.actor_running {
                state.actor_running = running;
                let clip_name = if running { "run" } else { "idle" };
                if let Some(cid) = state.actor_rig.clip_id(clip_name) {
                    state.actor.anim.crossfade(0, cid, 12, true);
                }
            }
            let mut skel_events = Vec::new();
            state
                .actor
                .step(&state.actor_rig, Self::TICK_RATE, &mut skel_events);
            let p1_eye = WorldPos3::from_units(
                Fx(state.pos_q16[0]),
                Fx(state.pos_q16[1]),
                Fx(state.pos_q16[2]),
            );
            let root = actor_root_pose(state.p2_pos_q16, state.actor_yaw_bits);
            let held = pose_skinned_actor(
                &mut state.actor,
                &state.actor_rig,
                &state.physics,
                root,
                p1_eye,
                &mut state.scene,
            );
            state.held_item_pos = held.pos;
            state.held_item_rot = held.rot;
        }
        #[cfg(not(feature = "d3"))]
        {
            let p = inputs.players[0];
            let mx = Fx::from_int(i32::from(p.axis[0].signum())).mul_sat(speed);
            let mz = Fx::from_int(i32::from(p.axis[1].signum())).mul_sat(speed);
            let min_b = Fx::ratio(5, 2).raw();
            let max_b = Fx::ratio(43, 2).raw();
            state.pos_q16[0] =
                (state.pos_q16[0] + right.x.mul_sat(mx).raw() + fwd.x.mul_sat(mz).raw())
                    .clamp(min_b, max_b);
            state.pos_q16[2] =
                (state.pos_q16[2] + right.z.mul_sat(mx).raw() + fwd.z.mul_sat(mz).raw())
                    .clamp(min_b, max_b);
            state.p2_pos_q16[0] = (state.p2_pos_q16[0]
                + i32::from(inputs.players[1].axis[0].signum()) * speed.raw())
            .clamp(min_b, max_b);
            state.p2_pos_q16[2] = (state.p2_pos_q16[2]
                - i32::from(inputs.players[1].axis[1].signum()) * speed.raw())
            .clamp(min_b, max_b);
        }

        let p0 = inputs.players[0];
        let fire_down = (p0.buttons & buttons::ACTION) != 0
            || inputs
                .mouse
                .is_some_and(|m| (m.buttons & mouse_buttons::LEFT) != 0);
        let fire_edge = fire_down && !state.prev_fire;
        state.prev_fire = fire_down;
        if state.cooldown > 0 {
            state.cooldown -= 1;
        }
        if fire_edge && state.cooldown == 0 && state.bolts.len() < 6 {
            let dir = eye_camera(state).orientation.rotate(Vec3Fx::NEG_Z);
            let muzzle = Fx::ratio(1, 2);
            let bvel = Fx::ratio(3, 5);
            state.bolts.push(Bolt3d {
                pos_q16: [
                    state.pos_q16[0] + dir.x.mul_sat(muzzle).raw(),
                    state.pos_q16[1] + dir.y.mul_sat(muzzle).raw(),
                    state.pos_q16[2] + dir.z.mul_sat(muzzle).raw(),
                ],
                vel_q16: [
                    dir.x.mul_sat(bvel).raw(),
                    dir.y.mul_sat(bvel).raw(),
                    dir.z.mul_sat(bvel).raw(),
                ],
                life: 45,
            });
            state.cooldown = 8;
        }

        for t in &mut state.targets {
            t.x_q16 += i32::from(t.dir) * 2_048;
            if t.x_q16 < Fx::from_int(4).raw() || t.x_q16 > Fx::from_int(20).raw() {
                t.dir = -t.dir;
            }
        }

        let mut kept = Vec::with_capacity(state.bolts.len());
        let hit_r = Fx::ratio(5, 4).raw();
        for mut b in state.bolts.drain(..) {
            if b.life == 0 {
                continue;
            }
            b.life -= 1;
            #[cfg(feature = "d3")]
            {
                use linterna::physics3d::{CollisionFilter, Physics3dBackend};
                let step = Vec3Fx::new(Fx(b.vel_q16[0]), Fx(b.vel_q16[1]), Fx(b.vel_q16[2]));
                let len = step.length();
                if len > Fx::ZERO {
                    let origin =
                        WorldPos3::from_units(Fx(b.pos_q16[0]), Fx(b.pos_q16[1]), Fx(b.pos_q16[2]));
                    let dir = step.normalize_or_zero();
                    if let Some(rh) = state
                        .physics
                        .raycast(origin, dir, len, CollisionFilter::ALL)
                    {
                        if state.crate_bodies.contains(&rh.body)
                            && let Some(bs) = state.physics.body_state(rh.body)
                        {
                            let vel = linterna::physics3d::Velocity3 {
                                linear: bs.velocity.linear.add_sat(dir.scale_sat(Fx::from_int(3))),
                                angular: bs.velocity.angular,
                            };
                            let _ = state.physics.set_body_velocity(rh.body, vel);
                        }
                        continue;
                    }
                }
            }
            for i in 0..3 {
                b.pos_q16[i] += b.vel_q16[i];
            }
            let mut hit = None;
            for (ti, t) in state.targets.iter().enumerate() {
                let dx = (b.pos_q16[0] - t.x_q16).abs();
                let dy = (b.pos_q16[1] - t.y_q16).abs();
                let dz = (b.pos_q16[2] - t.z_q16).abs();
                if dx < hit_r && dy < hit_r && dz < hit_r {
                    hit = Some(ti);
                    break;
                }
            }
            if let Some(ti) = hit {
                state.score += 100;
                state.hits += 1;
                state.targets[ti] = spawn_target(ctx, state.hits + ti as u32);
            } else {
                kept.push(b);
            }
        }
        state.bolts = kept;

        let p1_x = Fx(state.pos_q16[0]);
        let p1_y = Fx(state.pos_q16[1]);
        let p1_z = Fx(state.pos_q16[2]);
        let p1_world = WorldPos3::from_units(p1_x, p1_y, p1_z);
        if (state.objectives_mask & 1) == 0
            && (p1_x - Fx::ratio(11, 2)).abs() <= Fx::ratio(6, 5)
            && (p1_z - Fx::from_int(14)).abs() <= Fx::from_int(1)
            && p1_y >= Fx::ratio(5, 2)
        {
            state.objectives_mask |= 1;
            ctx.emit_at_3d("objective", 0, 1, p1_world);
        }
        if (state.objectives_mask & 2) == 0
            && (p1_x - Fx::from_int(12)).abs() <= Fx::ratio(3, 2)
            && (p1_z - Fx::from_int(5)).abs() <= Fx::ratio(3, 2)
        {
            state.objectives_mask |= 2;
            ctx.emit_at_3d("objective", 1, 1, p1_world);
        }
        if inputs.players[0].axis != [0, 0] {
            ctx.emit_at_3d("step", 0, 0, p1_world);
        } else if state.remaining_objectives() == 0 {
            let exit = WorldPos3::from_units(Fx::from_int(12), Fx::ONE, Fx::from_int(5));
            ctx.emit_at_3d("exit_beacon", 0, 0, exit);
        }
    }

    fn hash(state: &Self::State, h: &mut StateHasher) {
        for v in state.pos_q16.into_iter().chain(state.p2_pos_q16) {
            h.write_i32(v);
        }
        h.write_u32(state.yaw_bits);
        h.write_i32(state.pitch_bits);
        state.look.hash_into(h);
        for t in state.targets {
            h.write_i32(t.x_q16);
            h.write_i32(t.y_q16);
            h.write_i32(t.z_q16);
            h.write_i32(i32::from(t.dir));
        }
        h.write_u32(state.bolts.len() as u32);
        for b in &state.bolts {
            b.pos_q16
                .into_iter()
                .chain(b.vel_q16)
                .for_each(|v| h.write_i32(v));
            h.write_u32(u32::from(b.life));
        }
        h.write_u32(u32::from(state.prev_fire) | (u32::from(state.prev_door) << 1));
        h.write_u32(u32::from(state.cooldown));
        h.write_u32(state.score);
        h.write_u32(state.hits);
        h.write_u32(state.tick);
        h.write_u32(u32::from(state.objectives_mask));
        for c in state.door_blocker.chunk {
            h.write_i32(c);
        }
        for l in state.door_blocker.local {
            h.write_fx(l);
        }
        hash_physics(state, h);
    }

    fn spatial_3d(state: &Self::State, out: &mut linterna::d3::SpatialWorld3d) {
        #[cfg(feature = "d3")]
        {
            state.scene.describe_spatial(out);
            let mut phys = linterna::d3::SpatialWorld3d::new();
            state.physics.describe_spatial(&mut phys);
            for mut b in phys.bodies {
                b.draw_id += 2_000;
                out.push_body(b);
            }
        }
        #[cfg(not(feature = "d3"))]
        let _ = (state, out);
    }

    fn draw_3d(state: &Self::State, out: &mut DrawList3d) {
        out.set_camera(eye_camera(state));
        out.set_environment(Environment3d {
            sky: Sky3d::Gradient {
                zenith: Color::Rgba(Rgba::new(46, 68, 124, 255)),
                horizon: Color::Rgba(Rgba::new(236, 158, 106, 255)),
                nadir: Color::Rgba(Rgba::new(108, 100, 114, 255)),
            },
            ambient_intensity: Fx::ratio(13, 20),
            fog: Some(Fog3d {
                color: Color::Rgba(Rgba::new(212, 152, 114, 255)),
                density: Fx::ratio(1, 140),
                start_dist: Fx::from_int(18),
                height_falloff: Fx::ratio(1, 20),
            }),
            tonemap: Tonemap3d::Aces,
        });
        #[cfg(feature = "d3")]
        {
            state.scene.draw_models(out, |id| {
                (id == "beacon_prop").then_some(crate::models::BEACON_PROP)
            });
            for (ci, bid) in state.crate_bodies.into_iter().enumerate() {
                if let Some(bs) = state.physics.body_state(bid) {
                    out.push(
                        1_070 + ci as u32,
                        DrawItem3d::Primitive {
                            pose: Pose3d {
                                pos: bs.pose.position,
                                rot: bs.pose.rotation,
                            },
                            scale: Vec3Fx::splat(Fx::ratio(6, 5)),
                            shape: Primitive3d::Box,
                            material: Material3d {
                                metallic: 32,
                                roughness: 168,
                                ..Material3d::pbr(Color::Rgba(Rgba::new(196, 142, 84, 255)))
                            },
                            cast_shadows: true,
                        },
                    );
                }
            }
        }
        #[cfg(feature = "d3")]
        {
            let root = actor_root_pose(state.p2_pos_q16, state.actor_yaw_bits);
            state.actor.draw(
                ACTOR_ID,
                root,
                Vec3Fx::ONE,
                crate::models::HERO_ACTOR,
                &state.actor_rig,
                out,
            );
            out.push(
                HELD_ITEM_ID,
                DrawItem3d::Mesh {
                    pose: state.held_item_pose(),
                    scale: Vec3Fx::splat(Fx::ratio(2, 5)),
                    mesh: crate::models::BEACON_PROP,
                    submesh: None,
                    material_override: None,
                    cast_shadows: true,
                },
            );
        }
        #[cfg(not(feature = "d3"))]
        out.push(
            1_080,
            DrawItem3d::Primitive {
                pose: Pose3d {
                    pos: WorldPos3::from_units(
                        Fx(state.p2_pos_q16[0]),
                        Fx(state.p2_pos_q16[1]),
                        Fx(state.p2_pos_q16[2]),
                    ),
                    rot: QuatFx::IDENTITY,
                },
                scale: Vec3Fx::ONE,
                shape: Primitive3d::Capsule {
                    half_height: Fx::ratio(1, 2),
                    radius: Fx::ratio(2, 5),
                },
                material: Material3d {
                    roughness: 140,
                    ..Material3d::pbr(Color::Rgba(Rgba::new(92, 188, 224, 255)))
                },
                cast_shadows: true,
            },
        );
        for (si, (pos, sy)) in [
            (
                WorldPos3::from_units(Fx::ratio(11, 2), Fx::ratio(9, 8), Fx::ratio(31, 2)),
                Fx::ratio(1, 4),
            ),
            (
                WorldPos3::from_units(Fx::ratio(11, 2), Fx::ratio(5, 4), Fx::from_int(14)),
                Fx::ratio(1, 2),
            ),
        ]
        .into_iter()
        .enumerate()
        {
            out.push(
                1_085 + si as u32,
                DrawItem3d::Primitive {
                    pose: Pose3d {
                        pos,
                        rot: QuatFx::IDENTITY,
                    },
                    scale: Vec3Fx::new(Fx::ratio(12, 5), sy, Fx::ratio(3, 2)),
                    shape: Primitive3d::Box,
                    material: Material3d::pbr(Color::Rgba(Rgba::new(172, 162, 152, 255))),
                    cast_shadows: true,
                },
            );
        }
        out.push(
            1_001,
            DrawItem3d::Light {
                kind: Light3dKind::Directional {
                    direction: Vec3Fx::new(Fx::ratio(-1, 2), Fx::from_int(-1), Fx::ratio(-1, 2)),
                },
                color: Color::Rgba(Rgba::new(255, 224, 186, 255)),
                intensity: Fx::from_int(3),
                shadows: true,
            },
        );
        out.push(
            1_002,
            DrawItem3d::Light {
                kind: Light3dKind::Point {
                    pos: WorldPos3::from_units(Fx::from_int(12), Fx::from_int(5), Fx::from_int(12)),
                    range: Fx::from_int(14),
                },
                color: Color::Rgba(Rgba::new(98, 212, 228, 255)),
                intensity: Fx::from_int(3),
                shadows: false,
            },
        );
        let heights = arena_heights();
        let mats = vec![
            Material3d::pbr(Color::Rgba(Rgba::new(152, 156, 166, 255))),
            Material3d::pbr(Color::Rgba(Rgba::new(192, 168, 134, 255))),
            Material3d {
                metallic: 64,
                roughness: 160,
                ..Material3d::pbr(Color::Rgba(Rgba::new(142, 150, 168, 255)))
            },
        ];
        let cell_materials = heights
            .iter()
            .map(|&h| match h {
                1 => 0,
                2 => 1,
                _ => 2,
            })
            .collect();
        out.push(
            1_003,
            DrawItem3d::TileExtrusion {
                spec: TileExtrusionSpec {
                    revision: 1,
                    origin: WorldPos3::default(),
                    cols: ARENA as u16,
                    rows: ARENA as u16,
                    cell_size: Fx::from_int(2),
                    step_height: Fx::ONE,
                    heights,
                    materials: mats,
                    cell_materials,
                },
                cast_shadows: true,
            },
        );
        let spin = QuatFx::from_axis_angle(Vec3Fx::Y, Angle::from_degrees((state.tick * 3) as i32));
        for (i, t) in state.targets.iter().enumerate() {
            out.push(
                1_020 + i as u32,
                DrawItem3d::Primitive {
                    pose: Pose3d {
                        pos: WorldPos3::from_units(Fx(t.x_q16), Fx(t.y_q16), Fx(t.z_q16)),
                        rot: spin,
                    },
                    scale: Vec3Fx::splat(Fx::ratio(6, 5)),
                    shape: Primitive3d::Box,
                    material: Material3d {
                        shading: Shading3d::Toon,
                        emissive: Rgba::new(220, 96, 48, 255),
                        emissive_strength: Fx::ratio(1, 3),
                        ..Material3d::pbr(Color::Rgba(Rgba::new(230, 114, 62, 255)))
                    },
                    cast_shadows: true,
                },
            );
        }
        for (i, b) in state.bolts.iter().enumerate() {
            out.push(
                1_050 + i as u32,
                DrawItem3d::Primitive {
                    pose: Pose3d {
                        pos: WorldPos3::from_units(
                            Fx(b.pos_q16[0]),
                            Fx(b.pos_q16[1]),
                            Fx(b.pos_q16[2]),
                        ),
                        rot: QuatFx::IDENTITY,
                    },
                    scale: Vec3Fx::splat(Fx::ratio(1, 3)),
                    shape: Primitive3d::Sphere,
                    material: Material3d {
                        shading: Shading3d::Unlit,
                        emissive: Rgba::new(112, 238, 248, 255),
                        emissive_strength: Fx::from_int(2),
                        ..Material3d::pbr(Color::Rgba(Rgba::new(140, 246, 255, 255)))
                    },
                    cast_shadows: false,
                },
            );
        }
    }

    fn draw(state: &Self::State, out: &mut DrawList) {
        out.push_in(
            Space::Screen,
            100,
            false,
            DrawItem::Rect {
                center: WorldPos::from_units(Fx::from_int(640), Fx::from_int(360)),
                half: Vec2Fx::new(Fx::from_int(9), Fx::from_int(2)),
                color: Color::Rgba(Rgba::new(244, 238, 224, 220)),
            },
        );
        out.push_in(
            Space::Screen,
            101,
            false,
            DrawItem::Rect {
                center: WorldPos::from_units(Fx::from_int(640), Fx::from_int(360)),
                half: Vec2Fx::new(Fx::from_int(2), Fx::from_int(9)),
                color: Color::Rgba(Rgba::new(244, 238, 224, 220)),
            },
        );
        out.push_in(
            Space::Screen,
            102,
            false,
            DrawItem::Rect {
                center: WorldPos::from_units(Fx::from_int(176), Fx::from_int(38)),
                half: Vec2Fx::new(Fx::from_int(160), Fx::from_int(24)),
                color: Color::Rgba(Rgba::new(20, 24, 36, 195)),
            },
        );
        out.push_in(
            Space::Screen,
            103,
            false,
            DrawItem::Text {
                pos: WorldPos::from_units(Fx::from_int(26), Fx::from_int(24)),
                text: format!("ARENA 3D  HITS {}  SCORE {}", state.hits, state.score),
                font: FontId::DEFAULT,
                px: 20,
                color: Color::Rgba(Rgba::new(244, 238, 224, 255)),
                align: Default::default(),
                max_width: None,
                layer: 2,
            },
        );
    }
}

#[cfg(feature = "d3")]
pub struct Arena3dPathBot {
    mesh: linterna::nav3d::NavMesh3d,
    steer: linterna::nav3d::NavSteer3d,
    goal_id: u8,
    path: Option<linterna::nav3d::NavPath3d>,
    last_plan_tick: u32,
    anchor_pos: Vec3Fx,
    anchor_tick: u32,
    recover_until: u32,
    recover_phase: u8,
}

#[cfg(feature = "d3")]
impl linterna::goals::Bot<Arena3d> for Arena3dPathBot {
    fn start(_config: &Config, state: &Arena3dState, _slot: u8) -> Self {
        use linterna::nav3d::{NavAgent3d, NavMesh3d, NavSteer3d, OffMeshLink3d};
        let mut sp = linterna::d3::SpatialWorld3d::new();
        Arena3d::spatial_3d(state, &mut sp);
        let agent = NavAgent3d {
            radius: Fx::ratio(2, 5),
            height: Fx::ratio(18, 10),
            max_slope: Angle::from_degrees(45),
            max_step: Fx::ratio(35, 100),
        };
        let mut mesh = NavMesh3d::from_spatial(&sp, &agent).expect("arena_3d navmesh");
        for (start, end) in [
            (
                Vec3Fx::new(Fx::from_int(5), Fx::ONE, Fx::from_int(17)),
                Vec3Fx::new(Fx::ratio(11, 2), Fx::ratio(5, 4), Fx::ratio(31, 2)),
            ),
            (
                Vec3Fx::new(Fx::ratio(11, 2), Fx::ratio(5, 4), Fx::ratio(31, 2)),
                Vec3Fx::new(Fx::ratio(11, 2), Fx::ratio(3, 2), Fx::from_int(14)),
            ),
            (
                Vec3Fx::new(Fx::ratio(11, 2), Fx::ratio(3, 2), Fx::from_int(14)),
                Vec3Fx::new(Fx::ratio(15, 2), Fx::ONE, Fx::from_int(14)),
            ),
        ] {
            mesh.add_off_mesh_link(OffMeshLink3d {
                start,
                end,
                bidirectional: true,
                cost_scale: Fx::ONE,
            });
        }
        let feet = Vec3Fx::new(
            Fx(state.pos_q16[0]),
            Fx(state.pos_q16[1]).sub_sat(Fx::ratio(6, 5)),
            Fx(state.pos_q16[2]),
        );
        Self {
            mesh,
            steer: NavSteer3d::new(Fx::ONE, Fx::from_int(2)),
            goal_id: u8::MAX,
            path: None,
            last_plan_tick: 0,
            anchor_pos: feet,
            anchor_tick: state.tick,
            recover_until: 0,
            recover_phase: 0,
        }
    }

    fn intent(
        &mut self,
        state: &Arena3dState,
        tick: u32,
        _rng: &mut Rng,
    ) -> linterna::goals::Intent {
        use linterna::nav3d::{SteeringAgent3d, avoid_neighbors_3d};
        let (goal_id, target) = if (state.objectives_mask & 1) == 0 {
            (
                0u8,
                Vec3Fx::new(Fx::ratio(11, 2), Fx::ratio(3, 2), Fx::from_int(14)),
            )
        } else if (state.objectives_mask & 2) == 0 {
            (1u8, Vec3Fx::new(Fx::from_int(12), Fx::ONE, Fx::from_int(5)))
        } else {
            return linterna::goals::Intent::default();
        };
        let feet = Vec3Fx::new(
            Fx(state.pos_q16[0]),
            Fx(state.pos_q16[1]).sub_sat(Fx::ratio(6, 5)),
            Fx(state.pos_q16[2]),
        );
        if self.goal_id != goal_id {
            self.goal_id = goal_id;
            self.path = None;
            self.anchor_pos = feet;
            self.anchor_tick = tick;
            self.recover_until = 0;
        }
        let mut need_replan = self.path.is_none() || tick.saturating_sub(self.last_plan_tick) >= 18;
        if tick.saturating_sub(self.anchor_tick) >= 18 {
            let dx = i128::from(feet.x.0) - i128::from(self.anchor_pos.x.0);
            let dz = i128::from(feet.z.0) - i128::from(self.anchor_pos.z.0);
            let min_move = i128::from(Fx::ratio(3, 10).0);
            if dx * dx + dz * dz < min_move * min_move {
                need_replan = true;
                self.recover_until = tick.saturating_add(18);
                self.recover_phase = self.recover_phase.wrapping_add(1);
            }
            self.anchor_pos = feet;
            self.anchor_tick = tick;
        }
        if need_replan {
            let max_nodes = self.mesh.polys().len().saturating_mul(2).max(512);
            self.path = self.mesh.find_path(feet, target, max_nodes).ok();
            self.last_plan_tick = tick;
            self.steer.reset();
        }
        if tick < self.recover_until {
            let (ax, az, btn) = match self.recover_phase & 3 {
                0 => (1, 0, buttons::INTERACT),
                1 => (-1, -1, 0),
                2 => (-1, 0, buttons::INTERACT),
                _ => (1, -1, 0),
            };
            return linterna::goals::Intent {
                player: linterna::game::PlayerInput {
                    axis: [ax, az],
                    buttons: btn,
                },
                aim: Some([12_000 * ax as i16, 0]),
                ..Default::default()
            };
        }
        let ag = SteeringAgent3d {
            pos: feet,
            vel: Vec3Fx::ZERO,
            radius: Fx::ratio(2, 5),
            max_speed: Fx::from_int(4),
        };
        let raw_des = match &self.path {
            Some(path) if !self.steer.is_finished(feet, path) => self.steer.follow(&ag, path),
            _ => target.sub_sat(feet),
        };
        let p2 = SteeringAgent3d {
            pos: Vec3Fx::new(
                Fx(state.p2_pos_q16[0]),
                Fx(state.p2_pos_q16[1]),
                Fx(state.p2_pos_q16[2]),
            ),
            vel: Vec3Fx::ZERO,
            radius: Fx::ratio(2, 5),
            max_speed: Fx::from_int(4),
        };
        let steered = avoid_neighbors_3d(&ag, raw_des, &[p2]);
        let yaw_rot = QuatFx::from_axis_angle(Vec3Fx::Y, Angle::from_bits(state.yaw_bits));
        let fwd = yaw_rot.rotate(Vec3Fx::NEG_Z);
        let right = yaw_rot.rotate(Vec3Fx::X);
        let dot_r = i64::from(steered.x.0) * i64::from(right.x.0)
            + i64::from(steered.z.0) * i64::from(right.z.0);
        let dot_f = i64::from(steered.x.0) * i64::from(fwd.x.0)
            + i64::from(steered.z.0) * i64::from(fwd.z.0);
        let hlen = (dot_r.unsigned_abs() + dot_f.unsigned_abs()).max(1) as i64;
        let ax = if dot_r > hlen / 4 {
            1
        } else if dot_r < -(hlen / 4) {
            -1
        } else {
            0
        };
        let az = if dot_f > hlen / 4 {
            1
        } else if dot_f < -(hlen / 4) {
            -1
        } else {
            0
        };
        let aim_x = if dot_f < 0 && dot_r.abs() < hlen / 3 {
            28_000
        } else {
            ((dot_r * 28_000) / hlen).clamp(-32_000, 32_000) as i16
        };
        linterna::goals::Intent {
            player: linterna::game::PlayerInput {
                axis: [ax, az],
                buttons: 0,
            },
            aim: Some([aim_x, 0]),
            ..Default::default()
        }
    }
}
