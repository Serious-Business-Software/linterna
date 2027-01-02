use assets3d::{L3dSimBundle, RawClipAsset3d, RawEvent3d, RawInterp3d, RawTrack3d, RawTrackKind3d};
use fixed::{Angle, Fx, QuatFx, Vec3Fx, WorldPos3};
use game::d3::Pose3d;
use skel3d::{
    BlendPoint1d, BlendSpace1d, Bone3dId, RootMotion3d, RootMotionConfig3d, RootRotation3d,
    SkeletonData3d, SyncClock3d, SyncEventMode3d, TwoBoneIk3d, extract_clip_root_motion,
    extract_sync_root_motion, strip_root_motion,
};
use std::path::Path;

fn hero_base_rig() -> SkeletonData3d {
    let path =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../samples/packed/models/hero_actor.l3d");
    let bytes = std::fs::read(&path).expect("read hero_actor.l3d");
    let sim = L3dSimBundle::decode(&bytes).expect("decode hero_actor.l3d");
    SkeletonData3d::from_sim(&sim).expect("hero_actor SkeletonData3d")
}

/// Builds a kinematically foot-planted locomotion clip on `hero_actor`'s 12-bone rig using two-bone IK.
fn planted_stride_clip(
    rig: &SkeletonData3d,
    name: &str,
    duration_us: u64,
    stride_m: Fx,
    lift_m: Fx,
    yaw_turn_deg: i32,
) -> RawClipAsset3d {
    let pelvis = rig.bone_id("pelvis").unwrap();
    let thigh_l = rig.bone_id("thigh_l").unwrap();
    let shin_l = rig.bone_id("shin_l").unwrap();
    let foot_l = rig.bone_id("foot_l").unwrap();
    let thigh_r = rig.bone_id("thigh_r").unwrap();
    let shin_r = rig.bone_id("shin_r").unwrap();
    let foot_r = rig.bone_id("foot_r").unwrap();

    let steps = 16usize;
    let half_stance = stride_m.mul_sat(Fx::ratio(1, 4));
    let pelvis_y = Fx::ratio(82, 100);
    let mut times = Vec::with_capacity(steps + 1);
    let mut pelvis_pos = Vec::with_capacity(steps + 1);
    let mut pelvis_rot = Vec::with_capacity(steps + 1);
    let mut tl = Vec::with_capacity(steps + 1);
    let mut sl = Vec::with_capacity(steps + 1);
    let mut tr = Vec::with_capacity(steps + 1);
    let mut sr = Vec::with_capacity(steps + 1);

    let foot_target = |x: Fx, u: Fx| -> Vec3Fx {
        // u in [0, 0.5]: planted on ground moving backward from -half_stance to +half_stance.
        // u in [0.5, 1.0]: lifted swing forward from +half_stance back to -half_stance.
        let half = Fx::ratio(1, 2);
        if u <= half {
            let f = u.mul_sat(Fx::from_int(2));
            let z = half_stance
                .neg()
                .add_sat(half_stance.mul_sat(Fx::from_int(2)).mul_sat(f));
            Vec3Fx::new(x, Fx::ZERO, z)
        } else {
            let f = u.sub_sat(half).mul_sat(Fx::from_int(2));
            let z = half_stance.sub_sat(half_stance.mul_sat(Fx::from_int(2)).mul_sat(f));
            let arc = Angle::from_bits(((i64::from(f.0) as u64) << 15) as u32).sin();
            Vec3Fx::new(x, lift_m.mul_sat(arc), z)
        }
    };

    for i in 0..=steps {
        times.push(duration_us * i as u64 / steps as u64);
        let u = Fx::ratio(i as i32, steps as i32);
        let u_r = if u >= Fx::ratio(1, 2) {
            u.sub_sat(Fx::ratio(1, 2))
        } else {
            u.add_sat(Fx::ratio(1, 2))
        };
        let z_root = stride_m.mul_sat(u).neg();
        pelvis_pos.push(Vec3Fx::new(Fx::ZERO, pelvis_y, z_root));
        let yaw = Angle::from_degrees_fx(Fx::from_int(yaw_turn_deg).mul_sat(u));
        let lean = Angle::from_degrees(6);
        pelvis_rot.push(
            QuatFx::from_axis_angle(Vec3Fx::Y, yaw).mul(QuatFx::from_axis_angle(Vec3Fx::X, lean)),
        );

        // Solve IK with pelvis at stripped pose (rest XZ, pelvis_y, forward lean).
        let mut pose = rig.setup_pose_eval();
        pose.local[usize::from(pelvis.0)].pos = Vec3Fx::new(Fx::ZERO, pelvis_y, Fx::ZERO);
        pose.local[usize::from(pelvis.0)].rot = QuatFx::from_axis_angle(Vec3Fx::X, lean);
        let fl = foot_target(Fx::ratio(-14, 100), u);
        let fr = foot_target(Fx::ratio(14, 100), u_r);
        pose.apply_two_bone_ik(
            rig,
            &TwoBoneIk3d {
                upper: thigh_l,
                lower: shin_l,
                effector: foot_l,
                target_local: fl,
                pole_local: Vec3Fx::new(Fx::ratio(-14, 100), Fx::ratio(45, 100), Fx::from_int(-1)),
                weight: Fx::ONE,
            },
        );
        pose.apply_two_bone_ik(
            rig,
            &TwoBoneIk3d {
                upper: thigh_r,
                lower: shin_r,
                effector: foot_r,
                target_local: fr,
                pole_local: Vec3Fx::new(Fx::ratio(14, 100), Fx::ratio(45, 100), Fx::from_int(-1)),
                weight: Fx::ONE,
            },
        );
        tl.push(pose.local[usize::from(thigh_l.0)].rot);
        sl.push(pose.local[usize::from(shin_l.0)].rot);
        tr.push(pose.local[usize::from(thigh_r.0)].rot);
        sr.push(pose.local[usize::from(shin_r.0)].rot);
    }

    let track_r = |b: Bone3dId, rots| RawTrack3d {
        joint: b.0,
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
                values: RawTrackKind3d::Translation(pelvis_pos),
                tangents: None,
            },
            track_r(pelvis, pelvis_rot),
            track_r(thigh_l, tl),
            track_r(shin_l, sl),
            track_r(thigh_r, tr),
            track_r(shin_r, sr),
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

#[test]
fn root_motion_wraps_cleanly_extracts_yaw_and_strips_pose() {
    let base = hero_base_rig();
    let walk = planted_stride_clip(
        &base,
        "walk",
        1_000_000,
        Fx::ratio(8, 10),
        Fx::ratio(1, 10),
        0,
    );
    let turn = planted_stride_clip(&base, "turn", 1_000_000, Fx::ZERO, Fx::ZERO, 90);
    let rig = base.with_clips(vec![walk, turn]).expect("clips");
    let walk_id = rig.clip_id("walk").unwrap();
    let turn_id = rig.clip_id("turn").unwrap();
    let pelvis = rig.bone_id("pelvis").unwrap();
    let cfg = RootMotionConfig3d::horizontal(pelvis);

    // Integrate 120 ticks (2 full loops of 1.0s walk = 1.6m along -Z) with zero backward snap on wrap.
    let mut root = Pose3d {
        pos: WorldPos3::ORIGIN,
        rot: QuatFx::IDENTITY,
    };
    for tick in 0..120u64 {
        let prev_us = (tick * 1_000_000 / 60) % 1_000_000;
        let next_us = ((tick + 1) * 1_000_000 / 60) % 1_000_000;
        let wraps = u32::from(next_us < prev_us);
        let rm = extract_clip_root_motion(&rig, &cfg, walk_id, prev_us, next_us, wraps);
        assert!(
            rm.delta_pos.z < Fx::ZERO,
            "tick {tick} (wraps={wraps}) must advance forward (-Z), got {:?}",
            rm.delta_pos
        );
        assert_eq!(
            rm.delta_pos.y,
            Fx::ZERO,
            "horizontal config keeps Y in pose"
        );
        root = rm.apply_to_pose(root);
    }
    let moved = WorldPos3::ORIGIN.delta_to(root.pos);
    assert!(
        (moved.z + Fx::ratio(16, 10)).abs() <= Fx::ratio(1, 50),
        "expected ~-1.6m after 2 loops, got {:?}",
        moved
    );

    // YawOnly extracts yaw turn while stripping yaw from pelvis and preserving forward pitch lean + Y height.
    let rm_turn = extract_clip_root_motion(&rig, &cfg, turn_id, 0, 500_000, 0);
    let turn_deg = rm_turn
        .delta_rot
        .angle_between(QuatFx::IDENTITY)
        .to_degrees_fx();
    assert!(
        (turn_deg - Fx::from_int(45)).abs() <= Fx::from_int(2),
        "half of 90 deg turn should extract ~45 deg yaw, got {turn_deg:?}"
    );
    let mut pose = rig.setup_pose_eval();
    rig.clip(turn_id)
        .unwrap()
        .sample(500_000, &mut pose.local, &mut pose.morphs);
    strip_root_motion(&rig, &cfg, &mut pose);
    assert_eq!(pose.local[usize::from(pelvis.0)].pos.y, Fx::ratio(82, 100));
    let remaining_deg = pose.local[usize::from(pelvis.0)]
        .rot
        .angle_between(QuatFx::IDENTITY)
        .to_degrees_fx();
    assert!(
        (remaining_deg - Fx::from_int(6)).abs() <= Fx::from_int(1),
        "pitch lean of 6 deg should remain after YawOnly strip, got {remaining_deg:?}"
    );

    // Blend helper sanity check.
    let blended = RootMotion3d::blend(
        RootMotion3d::ZERO,
        RootMotion3d {
            delta_pos: Vec3Fx::new(Fx::ZERO, Fx::ZERO, Fx::from_int(-2)),
            delta_rot: QuatFx::IDENTITY,
        },
        Fx::ratio(1, 2),
    );
    assert_eq!(blended.delta_pos.z, Fx::from_int(-1));
    assert_eq!(cfg.extract_rotation, RootRotation3d::YawOnly);
}

#[test]
fn foot_sliding_is_minimal_when_synced_with_root_motion_on_hero_actor() {
    let base = hero_base_rig();
    // Walk: 1.0s, 0.80m stride; Run: 0.6s (different length!), 1.20m stride.
    let walk = planted_stride_clip(
        &base,
        "walk",
        1_000_000,
        Fx::ratio(8, 10),
        Fx::ratio(1, 10),
        0,
    );
    let run = planted_stride_clip(
        &base,
        "run_planted",
        600_000,
        Fx::ratio(12, 10),
        Fx::ratio(18, 100),
        0,
    );
    let rig = base.with_clips(vec![walk, run]).expect("clips");
    let walk_id = rig.clip_id("walk").unwrap();
    let run_id = rig.clip_id("run_planted").unwrap();
    let pelvis = rig.bone_id("pelvis").unwrap();
    let foot_l = rig.bone_id("foot_l").unwrap();
    let foot_r = rig.bone_id("foot_r").unwrap();
    let markers = [
        rig.event_id("left_foot").unwrap(),
        rig.event_id("right_foot").unwrap(),
    ];

    let space = BlendSpace1d::new([
        BlendPoint1d::new(walk_id, Fx::ratio(8, 10)),
        BlendPoint1d::new(run_id, Fx::from_int(2)),
    ])
    .expect("1D blend space");
    let cfg = RootMotionConfig3d::horizontal(pelvis);

    // Measure planted foot horizontal drift in world space at a 50/50 walk/run blend over 3 full cycles.
    let speed = Fx::ratio(14, 10); // exact midpoint: 50% walk (1.0s) + 50% run (0.6s)
    let samples = space.weights(speed);
    assert_eq!(samples.len(), 2);

    let mut clock = SyncClock3d::new();
    let mut events = Vec::new();
    let mut root = Pose3d {
        pos: WorldPos3::ORIGIN,
        rot: QuatFx::IDENTITY,
    };
    let mut prev_left_world: Option<Vec3Fx> = None;
    let mut prev_right_world: Option<Vec3Fx> = None;
    let mut max_tick_slide = Fx::ZERO;
    let mut total_stance_slide = Fx::ZERO;
    let mut stance_ticks = 0u32;

    for _ in 0..144 {
        let step = clock.advance(
            &rig,
            &samples,
            &markers,
            60,
            SyncEventMode3d::Leader,
            0,
            &mut events,
        );
        let rm = extract_sync_root_motion(&rig, &cfg, &step);
        root = rm.apply_to_pose(root);

        let mut pose = clock.sample_pose(&rig, &samples, &markers);
        strip_root_motion(&rig, &cfg, &mut pose);
        let root_off = WorldPos3::ORIGIN.delta_to(root.pos);
        let fl_world = root_off.add_sat(pose.world_pos(foot_l));
        let fr_world = root_off.add_sat(pose.world_pos(foot_r));

        // Phase in [0.05, 0.45]: left foot firmly planted; [0.55, 0.95]: right foot firmly planted.
        let p = step.next_phase.to_fx();
        let left_planted = p >= Fx::ratio(5, 100) && p <= Fx::ratio(45, 100);
        let right_planted = p >= Fx::ratio(55, 100) && p <= Fx::ratio(95, 100);

        if left_planted {
            if let Some(prev) = prev_left_world {
                let slip = Vec3Fx::new(fl_world.x - prev.x, Fx::ZERO, fl_world.z - prev.z).length();
                max_tick_slide = max_tick_slide.max(slip);
                total_stance_slide = total_stance_slide.add_sat(slip);
                stance_ticks += 1;
            }
            prev_left_world = Some(fl_world);
        } else {
            prev_left_world = None;
        }
        if right_planted {
            if let Some(prev) = prev_right_world {
                let slip = Vec3Fx::new(fr_world.x - prev.x, Fx::ZERO, fr_world.z - prev.z).length();
                max_tick_slide = max_tick_slide.max(slip);
                total_stance_slide = total_stance_slide.add_sat(slip);
                stance_ticks += 1;
            }
            prev_right_world = Some(fr_world);
        } else {
            prev_right_world = None;
        }
    }

    assert!(
        stance_ticks >= 90,
        "expected >=90 planted ticks, got {stance_ticks}"
    );
    let mean_tick_slide = Fx(total_stance_slide.0 / stance_ticks as i32);
    // Quantitative foot-sliding bar: < 1.5 cm worst single tick and < 0.5 cm average per tick!
    assert!(
        max_tick_slide <= Fx::ratio(15, 1000),
        "synced max per-tick foot slide too high: {max_tick_slide:?} (mean {mean_tick_slide:?})"
    );
    assert!(
        mean_tick_slide <= Fx::ratio(5, 1000),
        "synced mean per-tick foot slide too high: {mean_tick_slide:?}"
    );
    let total_forward = WorldPos3::ORIGIN.delta_to(root.pos).z.neg();
    assert!(
        total_forward >= Fx::ratio(28, 10) && total_forward <= Fx::ratio(32, 10),
        "3 cycles of 50/50 (0.8m + 1.2m = 1.0m/cycle) should move ~3.0m, got {total_forward:?}"
    );

    // Contrast: running the same blend WITHOUT sync causes large foot sliding during stance.
    let mut unsync_root = Pose3d {
        pos: WorldPos3::ORIGIN,
        rot: QuatFx::IDENTITY,
    };
    let mut prev_u: Option<Vec3Fx> = None;
    let mut max_unsync_slide = Fx::ZERO;
    for tick in 0..144u64 {
        let t0 = tick * 1_000_000 / 60;
        let t1 = (tick + 1) * 1_000_000 / 60;
        let rm_w = extract_clip_root_motion(
            &rig,
            &cfg,
            walk_id,
            t0 % 1_000_000,
            t1 % 1_000_000,
            u32::from(t1 / 1_000_000 > t0 / 1_000_000),
        );
        let rm_r = extract_clip_root_motion(
            &rig,
            &cfg,
            run_id,
            t0 % 600_000,
            t1 % 600_000,
            u32::from(t1 / 600_000 > t0 / 600_000),
        );
        let rm = RootMotion3d::blend(rm_w, rm_r, Fx::ratio(1, 2));
        unsync_root = rm.apply_to_pose(unsync_root);
        let mut pose =
            space.sample_with_times(&rig, speed, |s| t1 % rig.clip(s.clip).unwrap().duration_us);
        strip_root_motion(&rig, &cfg, &mut pose);
        let fl_world = WorldPos3::ORIGIN
            .delta_to(unsync_root.pos)
            .add_sat(pose.world_pos(foot_l));
        if fl_world.y <= Fx::ratio(4, 100) {
            if let Some(prev) = prev_u {
                let slip = Vec3Fx::new(fl_world.x - prev.x, Fx::ZERO, fl_world.z - prev.z).length();
                max_unsync_slide = max_unsync_slide.max(slip);
            }
            prev_u = Some(fl_world);
        } else {
            prev_u = None;
        }
    }
    assert!(
        max_unsync_slide > max_tick_slide.mul_sat(Fx::from_int(3)),
        "expected unsynchronized sliding ({max_unsync_slide:?}) to be >3x worse than synced ({max_tick_slide:?})"
    );
}
