//! Headless 3D locomotion sample using `hero_actor.l3d`: 1D speed blend, 2D directional strafe blend,
//! cycle phase synchronization, wrap-safe root motion and a bone-masked upper-body layer.

use assets3d::{L3dSimBundle, RawClipAsset3d, RawEvent3d, RawInterp3d, RawTrack3d, RawTrackKind3d};
use linterna::d3::{Environment3d, Light3dKind, Sky3d, Tonemap3d};
use linterna::prelude::*;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use skel3d::{
    AnimCondition3d, AnimController3d, AnimGraph3d, AnimGraphState3d, AnimNodeId, AnimParams3d,
    AnimSource3d, AnimStateDef3d, AnimTransition3d, BlendPoint1d, BlendPoint2d, BlendSpace1d,
    BlendSpace2d, Bone3dId, LayerBlend3d, Param3dId, Pose3dEval, RootMotionConfig3d, Skeleton3d,
    SkeletonData3d, SyncEventMode3d, TwoBoneIk3d,
};
use std::sync::LazyLock;

pub const HERO_DRAW_ID: u32 = 100;

struct Assets {
    rig: SkeletonData3d,
    ctrl: AnimController3d,
    p_speed: Param3dId,
    p_strafe: Param3dId,
    p_forward: Param3dId,
    p_strafe_mag: Param3dId,
    salute_clip: skel3d::Clip3dId,
    foot_l: Bone3dId,
    foot_r: Bone3dId,
}

static ASSETS: LazyLock<Assets> = LazyLock::new(build_assets);

fn build_assets() -> Assets {
    let idx = usize::from(crate::models::HERO_ACTOR.index);
    let bundle = L3dSimBundle::decode(crate::models::MODELS.blobs[idx]).expect("hero_actor.l3d");
    let base = SkeletonData3d::from_sim(&bundle).expect("hero_actor rig");
    let neg_x = Vec3Fx::X.neg();
    let specs: [(&str, u64, Vec3Fx, i32, i32); 8] = [
        ("walk_fwd", 1_000_000, Vec3Fx::NEG_Z, 80, 10),
        ("run_fwd", 600_000, Vec3Fx::NEG_Z, 120, 18),
        ("walk_back", 1_000_000, Vec3Fx::Z, 70, 10),
        ("strafe_l", 850_000, neg_x, 75, 10),
        ("strafe_r", 850_000, Vec3Fx::X, 75, 10),
        ("run_back", 600_000, Vec3Fx::Z, 105, 16),
        ("run_l", 600_000, neg_x, 110, 16),
        ("run_r", 600_000, Vec3Fx::X, 110, 16),
    ];
    let mut clips: Vec<RawClipAsset3d> = specs
        .into_iter()
        .map(|(n, dur, dir, s, l)| {
            planted_clip(&base, n, dur, dir, Fx::ratio(s, 100), Fx::ratio(l, 100))
        })
        .collect();
    clips.push(salute_clip(&base));
    let rig = base.with_clips(clips).expect("locomotion clips");
    let clip = |n: &str| rig.clip_id(n).expect("clip id");
    let markers = vec![
        rig.event_id("left_foot").expect("left_foot"),
        rig.event_id("right_foot").expect("right_foot"),
    ];
    let (p_speed, p_strafe, p_forward, p_strafe_mag) =
        (Param3dId(0), Param3dId(1), Param3dId(2), Param3dId(3));

    let space_1d = BlendSpace1d::new([
        BlendPoint1d::new(clip("walk_fwd"), Fx::ratio(8, 10)),
        BlendPoint1d::new(clip("run_fwd"), Fx::from_int(2)),
    ])
    .expect("1D space");
    let pt2 = |n, x, y| BlendPoint2d::new(clip(n), Vec2Fx::new(Fx::from_int(x), Fx::from_int(y)));
    let space_2d = BlendSpace2d::new([
        pt2("idle", 0, 0),
        pt2("walk_fwd", 0, 1),
        pt2("walk_back", 0, -1),
        pt2("strafe_l", -1, 0),
        pt2("strafe_r", 1, 0),
        pt2("run_fwd", 0, 2),
        pt2("run_back", 0, -2),
        pt2("run_l", -2, 0),
        pt2("run_r", 2, 0),
    ])
    .expect("2D space");

    let tr = |from, to, condition, sync_phase| AnimTransition3d {
        from: AnimNodeId(from),
        to: AnimNodeId(to),
        condition,
        mix_ticks: 6,
        sync_phase,
    };
    let pelvis = rig.bone_id("pelvis").expect("pelvis");
    let graph = AnimGraph3d {
        params: vec![
            "speed".into(),
            "strafe".into(),
            "forward".into(),
            "strafe_mag".into(),
        ],
        triggers: vec![],
        states: vec![
            AnimStateDef3d {
                name: "idle".into(),
                source: AnimSource3d::Clip {
                    clip: clip("idle"),
                    looped: true,
                    speed: Fx::ONE,
                },
            },
            AnimStateDef3d {
                name: "loco_1d".into(),
                source: AnimSource3d::Blend1d {
                    space: space_1d,
                    param: p_speed,
                    markers: markers.clone(),
                },
            },
            AnimStateDef3d {
                name: "loco_2d".into(),
                source: AnimSource3d::Blend2d {
                    space: space_2d,
                    param_x: p_strafe,
                    param_y: p_forward,
                    markers,
                },
            },
        ],
        transitions: vec![
            tr(
                0,
                1,
                AnimCondition3d::Greater {
                    param: p_speed,
                    value: Fx::ratio(1, 10),
                },
                false,
            ),
            tr(
                1,
                2,
                AnimCondition3d::AtLeast {
                    param: p_strafe_mag,
                    value: Fx::ratio(1, 4),
                },
                true,
            ),
            tr(
                2,
                1,
                AnimCondition3d::All(vec![
                    AnimCondition3d::Less {
                        param: p_strafe_mag,
                        value: Fx::ratio(1, 10),
                    },
                    AnimCondition3d::Greater {
                        param: p_speed,
                        value: Fx::ratio(1, 10),
                    },
                ]),
                true,
            ),
            tr(
                1,
                0,
                AnimCondition3d::AtMost {
                    param: p_speed,
                    value: Fx::ratio(1, 20),
                },
                false,
            ),
            tr(
                2,
                0,
                AnimCondition3d::All(vec![
                    AnimCondition3d::AtMost {
                        param: p_speed,
                        value: Fx::ratio(1, 20),
                    },
                    AnimCondition3d::AtMost {
                        param: p_strafe_mag,
                        value: Fx::ratio(1, 20),
                    },
                ]),
                false,
            ),
        ],
        initial: AnimNodeId(0),
        root_motion: Some(RootMotionConfig3d::horizontal(pelvis)),
        event_mode: SyncEventMode3d::Leader,
    };
    let ctrl = graph.compile(&rig).expect("compile stride graph");
    Assets {
        salute_clip: clip("salute"),
        foot_l: rig.bone_id("foot_l").expect("foot_l"),
        foot_r: rig.bone_id("foot_r").expect("foot_r"),
        rig,
        ctrl,
        p_speed,
        p_strafe,
        p_forward,
        p_strafe_mag,
    }
}

fn planted_clip(
    rig: &SkeletonData3d,
    name: &str,
    duration_us: u64,
    dir: Vec3Fx,
    stride: Fx,
    lift: Fx,
) -> RawClipAsset3d {
    let b = |n: &str| rig.bone_id(n).expect("bone");
    let [pelvis, thigh_l, shin_l, foot_l, thigh_r, shin_r, foot_r] = [
        "pelvis", "thigh_l", "shin_l", "foot_l", "thigh_r", "shin_r", "foot_r",
    ]
    .map(b);
    let (steps, pelvis_y, half_s) = (16usize, Fx::ratio(82, 100), stride.mul_sat(Fx::ratio(1, 4)));
    let (mut times, mut p_pos) = (Vec::with_capacity(steps + 1), Vec::with_capacity(steps + 1));
    let [mut tl, mut sl, mut tr, mut sr] = std::array::from_fn(|_| Vec::with_capacity(steps + 1));
    let target = |x: Fx, u: Fx| {
        let half = Fx::ratio(1, 2);
        let (along, y) = if u <= half {
            let f = u.mul_sat(Fx::from_int(2));
            (
                half_s.sub_sat(half_s.mul_sat(Fx::from_int(2)).mul_sat(f)),
                Fx::ZERO,
            )
        } else {
            let f = u.sub_sat(half).mul_sat(Fx::from_int(2));
            let arc = Angle::from_bits(((i64::from(f.0) as u64) << 15) as u32).sin();
            (
                half_s
                    .neg()
                    .add_sat(half_s.mul_sat(Fx::from_int(2)).mul_sat(f)),
                lift.mul_sat(arc),
            )
        };
        Vec3Fx::new(x, y, Fx::ZERO).add_sat(dir.scale_sat(along))
    };
    for i in 0..=steps {
        times.push(duration_us * i as u64 / steps as u64);
        let u = Fx::ratio(i as i32, steps as i32);
        let u_r = if u >= Fx::ratio(1, 2) {
            u.sub_sat(Fx::ratio(1, 2))
        } else {
            u.add_sat(Fx::ratio(1, 2))
        };
        p_pos.push(
            Vec3Fx::new(Fx::ZERO, pelvis_y, Fx::ZERO).add_sat(dir.scale_sat(stride.mul_sat(u))),
        );
        let mut pose = rig.setup_pose_eval();
        pose.local[usize::from(pelvis.0)].pos = Vec3Fx::new(Fx::ZERO, pelvis_y, Fx::ZERO);
        for (up, lo, ef, x, ph) in [
            (thigh_l, shin_l, foot_l, Fx::ratio(-14, 100), u),
            (thigh_r, shin_r, foot_r, Fx::ratio(14, 100), u_r),
        ] {
            let ik = TwoBoneIk3d {
                upper: up,
                lower: lo,
                effector: ef,
                target_local: target(x, ph),
                pole_local: Vec3Fx::new(x, Fx::ratio(45, 100), Fx::from_int(-1)),
                weight: Fx::ONE,
            };
            pose.apply_two_bone_ik(rig, &ik);
        }
        tl.push(pose.local[usize::from(thigh_l.0)].rot);
        sl.push(pose.local[usize::from(shin_l.0)].rot);
        tr.push(pose.local[usize::from(thigh_r.0)].rot);
        sr.push(pose.local[usize::from(shin_r.0)].rot);
    }
    let trk = |bone: Bone3dId, rots| RawTrack3d {
        joint: bone.0,
        interp: RawInterp3d::Linear,
        times_us: times.clone(),
        values: RawTrackKind3d::Rotation(rots),
        tangents: None,
    };
    RawClipAsset3d {
        name: name.into(),
        duration_us,
        tracks: vec![
            RawTrack3d {
                joint: pelvis.0,
                interp: RawInterp3d::Linear,
                times_us: times.clone(),
                values: RawTrackKind3d::Translation(p_pos),
                tangents: None,
            },
            trk(thigh_l, tl),
            trk(shin_l, sl),
            trk(thigh_r, tr),
            trk(shin_r, sr),
        ],
        events: vec![
            RawEvent3d {
                time_us: 0,
                name: "left_foot".into(),
            },
            RawEvent3d {
                time_us: duration_us / 2,
                name: "right_foot".into(),
            },
        ],
    }
}

fn salute_clip(rig: &SkeletonData3d) -> RawClipAsset3d {
    let (arm, fore) = (
        rig.bone_id("arm_r").unwrap(),
        rig.bone_id("forearm_r").unwrap(),
    );
    let up = QuatFx::from_axis_angle(Vec3Fx::Z, Angle::from_degrees(115));
    let bend = QuatFx::from_axis_angle(Vec3Fx::X, Angle::from_degrees(-55));
    let mk = |b: Bone3dId, q| RawTrack3d {
        joint: b.0,
        interp: RawInterp3d::Linear,
        times_us: vec![0, 600_000],
        values: RawTrackKind3d::Rotation(vec![q, q]),
        tangents: None,
    };
    RawClipAsset3d {
        name: "salute".into(),
        duration_us: 600_000,
        tracks: vec![mk(arm, up), mk(fore, bend)],
        events: vec![],
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct StrideState {
    #[serde(with = "pose3d_serde")]
    pub root: Pose3d,
    pub graph: AnimGraphState3d,
    pub params: AnimParams3d,
    pub actor: Skeleton3d,
    pub tick: u32,
    pub footsteps: u32,
}

impl StrideState {
    pub fn state_name(&self) -> &'static str {
        let idx = usize::from(self.graph.state().0);
        ASSETS
            .ctrl
            .graph()
            .states
            .get(idx)
            .map_or("", |s| s.name.as_str())
    }

    pub fn evaluated_pose(&self) -> Pose3dEval {
        let mut pose = self.graph.evaluate(&ASSETS.ctrl, &ASSETS.rig, &self.params);
        self.actor.anim.apply_onto(&ASSETS.rig, &mut pose);
        pose
    }

    pub fn foot_world_positions(&self) -> (Vec3Fx, Vec3Fx) {
        let pose = self.evaluated_pose();
        let origin = WorldPos3::ORIGIN.delta_to(self.root.pos);
        let to_world = |bone| origin.add_sat(self.root.rot.rotate(pose.world_pos(bone)));
        (to_world(ASSETS.foot_l), to_world(ASSETS.foot_r))
    }
}

pub struct Stride;

impl Game for Stride {
    type Config = ();
    type State = StrideState;
    const NAME: &'static str = "stride";
    const TICK_RATE: u32 = 60;

    fn init(_: &(), _seed: u32) -> Result<StrideState, ConfigError> {
        let a = &*ASSETS;
        let mut actor = Skeleton3d::new();
        let arm_bones = ["arm_r", "forearm_r", "hand_r"]
            .into_iter()
            .filter_map(|n| a.rig.bone_id(n));
        actor.anim.set_track_bones(1, arm_bones);
        actor
            .anim
            .set_layer_blend(1, LayerBlend3d::Replace, Fx::ZERO);
        actor.anim.play(1, a.salute_clip, true);
        let mut state = StrideState {
            root: Pose3d {
                pos: WorldPos3::ORIGIN,
                rot: QuatFx::IDENTITY,
            },
            graph: a.ctrl.start(),
            params: AnimParams3d::new(a.ctrl.graph()),
            actor,
            tick: 0,
            footsteps: 0,
        };
        let pose = state.evaluated_pose();
        state.actor.set_pose_override(Some(pose));
        Ok(state)
    }

    fn tick(state: &mut StrideState, inputs: &Inputs, _ctx: &mut TickCtx) {
        let a = &*ASSETS;
        let [ax, ay] = inputs.players[0].axis;
        let (speed, strafe, forward, salute) = if ax == 0 && ay == 0 {
            match state.tick {
                0..20 => (Fx::ZERO, Fx::ZERO, Fx::ZERO, false),
                20..120 => (Fx::ratio(14, 10), Fx::ZERO, Fx::ratio(14, 10), false),
                120..200 => (Fx::from_int(2), Fx::ZERO, Fx::from_int(2), false),
                200..300 => (Fx::ratio(14, 10), Fx::ONE, Fx::ONE, true),
                _ => (Fx::ZERO, Fx::ZERO, Fx::ZERO, false),
            }
        } else {
            let (sx, sy) = (
                Fx::ratio(i32::from(ax) * 2, 127),
                Fx::ratio(i32::from(ay) * 2, 127),
            );
            (
                Vec2Fx::new(sx, sy).length(),
                sx,
                sy,
                inputs.players[0].buttons & buttons::ACTION != 0,
            )
        };
        state.params.set(a.p_speed, speed);
        state.params.set(a.p_strafe, strafe);
        state.params.set(a.p_forward, forward);
        state.params.set(a.p_strafe_mag, strafe.abs());

        let mut events = Vec::new();
        let rm = state.graph.step(
            &a.ctrl,
            &a.rig,
            &mut state.params,
            Self::TICK_RATE,
            &mut events,
        );
        state.root = rm.apply_to_pose(state.root);
        state.footsteps = state.footsteps.saturating_add(events.len() as u32);
        state.actor.anim.set_layer_blend(
            1,
            LayerBlend3d::Replace,
            if salute { Fx::ONE } else { Fx::ZERO },
        );
        state.actor.step(&a.rig, Self::TICK_RATE, &mut events);
        let pose = state.evaluated_pose();
        state.actor.set_pose_override(Some(pose));
        state.tick = state.tick.saturating_add(1);
    }

    fn hash(state: &StrideState, h: &mut StateHasher) {
        let p = WorldPos3::ORIGIN.delta_to(state.root.pos);
        [p.x, p.y, p.z].into_iter().for_each(|v| h.write_fx(v));
        state
            .root
            .rot
            .components_q30()
            .into_iter()
            .for_each(|q| h.write_i32(q));
        state.graph.hash_into(h);
        state.actor.hash_into(h);
        h.write_u32(state.tick);
        h.write_u32(state.footsteps);
    }

    fn draw_3d(state: &StrideState, out: &mut DrawList3d) {
        let rgb = |r, g, b| Color::Rgba(Rgba::rgb(r, g, b));
        let proj = Projection3d::Perspective {
            fov_y: Angle::from_degrees(44),
            near: Fx::ratio(1, 10),
            far: Fx::from_int(80),
        };
        let eye = WorldPos3::from_units(Fx::ratio(46, 10), Fx::ratio(34, 10), Fx::ratio(24, 10));
        let target = WorldPos3::from_units(Fx::ratio(8, 10), Fx::ratio(8, 10), Fx::ratio(-32, 10));
        out.set_camera(Camera3d::look_at(eye, target, Vec3Fx::Y, proj));
        out.set_environment(Environment3d {
            sky: Sky3d::Gradient {
                zenith: rgb(90, 145, 200),
                horizon: rgb(195, 215, 225),
                nadir: rgb(60, 70, 80),
            },
            ambient_intensity: Fx::ratio(1, 2),
            tonemap: Tonemap3d::Aces,
            ..Environment3d::default()
        });
        out.push(
            1,
            DrawItem3d::Light {
                kind: Light3dKind::Directional {
                    direction: Vec3Fx::new(Fx::ratio(-1, 2), Fx::from_int(-1), Fx::ratio(-2, 5)),
                },
                color: rgb(255, 245, 225),
                intensity: Fx::from_int(3),
                shadows: true,
            },
        );
        let mut id = 10u32;
        for gx in -2..=4i32 {
            for gz in -6..=1i32 {
                let dark = (gx + gz).rem_euclid(2) == 0;
                let pos = WorldPos3::from_units(
                    Fx::from_int(gx * 2),
                    Fx::ratio(-1, 10),
                    Fx::from_int(gz * 2),
                );
                out.push(
                    id,
                    DrawItem3d::Primitive {
                        pose: Pose3d {
                            pos,
                            rot: QuatFx::IDENTITY,
                        },
                        scale: Vec3Fx::new(Fx::from_int(2), Fx::ratio(1, 5), Fx::from_int(2)),
                        shape: Primitive3d::Box,
                        material: Material3d::pbr(if dark {
                            rgb(95, 110, 120)
                        } else {
                            rgb(155, 165, 170)
                        }),
                        cast_shadows: false,
                    },
                );
                id += 1;
            }
        }
        out.push(
            90,
            DrawItem3d::Mesh {
                pose: Pose3d {
                    pos: WorldPos3::from_units(Fx::from_int(-2), Fx::ZERO, Fx::from_int(-6)),
                    rot: QuatFx::IDENTITY,
                },
                scale: Vec3Fx::ONE,
                mesh: crate::models::BEACON_PROP,
                submesh: None,
                material_override: None,
                cast_shadows: true,
            },
        );
        state.actor.draw(
            HERO_DRAW_ID,
            state.root,
            Vec3Fx::ONE,
            crate::models::HERO_ACTOR,
            &ASSETS.rig,
            out,
        );
    }

    fn draw(_: &StrideState, _: &mut DrawList) {}
}

mod pose3d_serde {
    use super::*;
    pub fn serialize<S: Serializer>(p: &Pose3d, s: S) -> Result<S::Ok, S::Error> {
        let d = WorldPos3::ORIGIN.delta_to(p.pos);
        ([d.x.0, d.y.0, d.z.0], p.rot.components_q30()).serialize(s)
    }
    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Pose3d, D::Error> {
        let ([x, y, z], q) = <([i32; 3], [i32; 4])>::deserialize(d)?;
        let rot = QuatFx::from_q30_exact(q).ok_or_else(|| serde::de::Error::custom("bad quat"))?;
        Ok(Pose3d {
            pos: WorldPos3::from_units(Fx(x), Fx(y), Fx(z)),
            rot,
        })
    }
}
