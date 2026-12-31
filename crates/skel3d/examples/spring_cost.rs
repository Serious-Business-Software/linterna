//! What spring bones and joint limits cost for each bone and tick: `cargo run --release -p skel3d --example spring_cost`.

use fixed::{Affine3, Angle, Fx, QuatFx, Vec3Fx, WorldPos3};
use game::d3::Pose3d;
use skel3d::{
    Bone3dId, BoneData3d, JointLimit3d, JointLimits3d, SkeletonData3d, SpringBone3d,
    SpringCollider3d, SpringFeel3d, SpringRig3d, SpringState3d, TwoBoneIk3d,
};
use std::{hint::black_box, time::Instant};

const SPINE: usize = 6;
const LINKS: usize = 4;
const TICKS: usize = 400;

/// The median and the fastest of 45 runs of `TICKS`, for each tick and one of `each`. On a busy machine the fastest is the one
/// to go by.
fn measure(label: &str, each: usize, mut tick: impl FnMut(usize)) {
    let mut times = [0u128; 45];
    for time in &mut times {
        let start = Instant::now();
        (0..TICKS).for_each(&mut tick);
        *time = start.elapsed().as_nanos();
    }
    times.sort_unstable();
    let [median, fastest] = [times[22], times[0]].map(|t| t / (TICKS * each) as u128);
    println!("{label}: {median} ns, at best {fastest} ns");
}

/// A spine with `chains` of four bones on its end.
fn rig(chains: usize) -> SkeletonData3d {
    let bone = |i: usize| BoneData3d {
        name: format!("b{i}"),
        parent: i.checked_sub(1).map(|p| {
            let first = i >= SPINE && (i - SPINE).is_multiple_of(LINKS);
            Bone3dId(if first { SPINE - 1 } else { p } as u16)
        }),
        rest_pos: Vec3Fx::new(Fx::ratio(1, 4), Fx::ratio(1, 16), Fx::ZERO),
        rest_rot: QuatFx::IDENTITY,
        rest_scale: Vec3Fx::ONE,
        inverse_bind: Affine3::IDENTITY,
    };
    SkeletonData3d::new((0..SPINE + chains * LINKS).map(bone).collect()).unwrap()
}

fn main() {
    let turned = |i: usize| QuatFx::from_axis_angle(Vec3Fx::Z, Angle((i as u32) << 24));
    for chains in [1, 12, 48] {
        let rig = rig(chains);
        let bones = chains * LINKS;
        let ids = || (SPINE..SPINE + bones).map(|i| Bone3dId(i as u16));
        let rest = rig.setup_pose_eval();
        let mut pose = rest.clone();

        for (label, gravity) in [("spring", Fx::ZERO), ("spring with gravity", Fx::ONE)] {
            let springs = ids().map(|bone| SpringBone3d {
                gravity,
                ..SpringBone3d::new(bone)
            });
            let springs = SpringRig3d::new(&rig, 60, springs).unwrap();
            let mut state = SpringState3d::new();
            measure(&format!("{chains} chains, a {label}"), bones, |i| {
                pose.local.clone_from(&rest.local);
                pose.local[0].rot = turned(i);
                let step = Vec3Fx::new(Fx(i as i32 * 900), Fx::ZERO, Fx::ZERO);
                let root = Pose3d {
                    pos: WorldPos3::ORIGIN.offset(step),
                    rot: turned(i / 8),
                };
                springs.step(&mut state, root, black_box(&mut pose));
            });
        }

        // Capsules on the end of the spine: off the chains, side by side among them, or all in nearly one place.
        for (label, count, off, step) in [
            ("0 colliders", 0, 0, 0),
            ("4 colliders, far", 4, 90, 1),
            ("4 colliders, side by side", 4, -8, 4),
            ("4 colliders, in one place", 4, 0, 1),
            ("16 colliders, far", 16, 90, 1),
            ("16 colliders, side by side", 16, -32, 4),
            ("16 colliders, in one place", 16, 0, 1),
        ] {
            let colliders = (0..count).map(|i| {
                let y = Fx::ratio(off + i * step, 10);
                let ends = [2, 10].map(|x| Vec3Fx::new(Fx::ratio(x, 10), y, Fx::ZERO));
                let bone = Bone3dId(SPINE as u16 - 1);
                SpringCollider3d::capsule(bone, ends[0], ends[1], Fx::ratio(1, 8))
            });
            let feels = ids().map(|bone| SpringFeel3d {
                groups: 1,
                ..SpringFeel3d::new(bone)
            });
            let springs = SpringRig3d::new(&rig, 60, ids().map(SpringBone3d::new)).unwrap();
            let springs = springs.with_colliders(&rig, colliders).unwrap();
            let springs = springs.feeling(&rig, feels).unwrap();
            let mut state = SpringState3d::new();
            measure(&format!("{chains} chains, a spring, {label}"), bones, |i| {
                pose.local.clone_from(&rest.local);
                pose.local[0].rot = turned(i);
                let root = Pose3d {
                    pos: WorldPos3::ORIGIN,
                    rot: turned(i / 8),
                };
                springs.step(&mut state, root, black_box(&mut pose));
            });
        }

        let cone = JointLimit3d::cone(Vec3Fx::X, 40, 20);
        let limits = JointLimits3d::new(&rig, ids().map(|bone| (bone, cone))).unwrap();
        for (label, turn) in [("held at", 80), ("within", 10)] {
            let bent = QuatFx::from_axis_angle(Vec3Fx::Y, Angle::from_degrees(turn));
            measure(
                &format!("{chains} chains, a bone {label} its cone"),
                bones,
                |_| {
                    for local in &mut pose.local {
                        local.rot = bent;
                    }
                    limits.clamp(&rig, black_box(&mut pose));
                },
            );
        }
    }

    let rig = rig(1);
    let [upper, lower, end] = [SPINE, SPINE + 1, SPINE + 2].map(|i| Bone3dId(i as u16));
    let hinge = JointLimit3d::hinge(Vec3Fx::Z, 0, 140);
    let limits = JointLimits3d::new(&rig, [(lower, hinge)]).unwrap();
    let rest = rig.setup_pose_eval();
    let mut pose = rest.clone();
    for limited in [false, true] {
        measure(&format!("an arm, limited: {limited}"), 1, |i| {
            pose.local.clone_from(&rest.local);
            let ik = TwoBoneIk3d {
                upper,
                lower,
                effector: end,
                target_local: Vec3Fx::new(Fx::from_int(2), Fx(i as i32 * 9), Fx::ratio(1, 8)),
                pole_local: Vec3Fx::new(Fx::ONE, Fx::from_int(3), Fx::ZERO),
                weight: Fx::ONE,
            };
            if limited {
                pose.apply_two_bone_ik_within(&rig, &ik, &limits);
            } else {
                pose.apply_two_bone_ik(&rig, &ik);
            }
            black_box(&pose);
        });
    }
}
