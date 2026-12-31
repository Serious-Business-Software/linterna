//! What a cloth costs for each tick: `cargo run --release -p skel3d --example cloth_cost`.

use fixed::{Affine3, Angle, Fx, QuatFx, Vec3Fx, WorldPos3};
use game::d3::Pose3d;
use skel3d::{
    Bone3dId, BoneData3d, ClothCollider3d, ClothFeel3d, ClothRig3d, ClothRow3d, ClothSheet3d,
    ClothState3d, ClothWorld3d, SkeletonData3d, SpringCollider3d, Wind3d, WorldCollider3d,
};
use std::{hint::black_box, time::Instant};

const TICKS: usize = 400;

/// A closed ring of rows on one bone.
fn ring(rows: u16, links: u16) -> (SkeletonData3d, ClothSheet3d) {
    let bone = |parent: Option<u16>, rest_pos: Vec3Fx| BoneData3d {
        name: String::new(),
        parent: parent.map(Bone3dId),
        rest_pos,
        rest_rot: QuatFx::IDENTITY,
        rest_scale: Vec3Fx::ONE,
        inverse_bind: Affine3::IDENTITY,
    };
    let down = Vec3Fx::new(Fx::ZERO, Fx::ratio(-3, 10), Fx::ZERO);
    let mut bones = vec![bone(None, Vec3Fx::ZERO)];
    let mut all = Vec::new();
    for r in 0..rows {
        let (sin, cos) = Angle(u32::MAX / u32::from(rows) * u32::from(r)).sin_cos();
        let out = Vec3Fx::new(sin, Fx::ZERO, cos);
        let first = bones.len() as u16;
        bones.push(bone(Some(0), Vec3Fx { y: Fx::ONE, ..out }));
        bones.extend((1..links).map(|k| bone(Some(first + k - 1), down)));
        all.push(ClothRow3d {
            bones: (first..first + links).map(Bone3dId).collect(),
            tail: down,
            out,
        });
    }
    for (i, bone) in bones.iter_mut().enumerate() {
        bone.name = format!("b{i}");
    }
    let sheet = ClothSheet3d {
        rows: all,
        closed: true,
        feel: ClothFeel3d {
            groups: 1,
            ..ClothFeel3d::cloak()
        },
    };
    (SkeletonData3d::new(bones).unwrap(), sheet)
}

fn main() {
    // The last has nearly as many points as the study's shroud with its strips.
    for (rows, links) in [(12, 4), (28, 7), (59, 5)] {
        let (rig, sheet) = ring(rows, links);
        let points = rows * (links + 1);
        for (label, own, swords, moves) in [
            ("no colliders", 0, 0, true),
            ("4 of its own", 4, 0, true),
            ("4 of its own and 4 swords", 4, 4, true),
            ("16 of its own and 16 swords", 16, 16, true),
            ("4 of its own, standing still", 4, 0, false),
        ] {
            let limbs = (0..own).map(|i| {
                let x = Fx::ratio(i * 2 - own, own.max(1));
                let ends = [2, -9].map(|y| Vec3Fx::new(x, Fx::ratio(y, 10), Fx::ZERO));
                SpringCollider3d::capsule(Bone3dId(0), ends[0], ends[1], Fx::ratio(1, 8))
            });
            let cloth = ClothRig3d::new(&rig, 60, vec![sheet.clone()]).unwrap();
            let cloth = cloth.with_colliders(&rig, limbs.collect()).unwrap();
            let rest = rig.setup_pose_eval();
            let mut pose = rest.clone();
            let mut state = ClothState3d::new();
            let mut tick = |i: usize| {
                let i = if moves { i as i32 } else { 0 };
                let step = Vec3Fx::new(Fx::ratio(i % 200, 20), Fx::ZERO, Fx::ZERO);
                let root = Pose3d {
                    pos: WorldPos3::ORIGIN.offset(step),
                    rot: QuatFx::from_axis_angle(Vec3Fx::Y, Angle((i as u32) << 24)),
                };
                let colliders: [_; 16] = std::array::from_fn(|n| {
                    let z = Fx::ratio((i * 3 + n as i32 * 7) % 40 - 20, 10);
                    let at = |y: i32| root.pos.offset(Vec3Fx::new(Fx::ZERO, Fx::ratio(y, 10), z));
                    let shape = WorldCollider3d {
                        from: at(2),
                        to: at(8),
                        radius: Fx::ratio(1, 12),
                        groups: 1,
                    };
                    ClothCollider3d {
                        key: n as u64,
                        shape,
                    }
                });
                let push = Vec3Fx::new(Fx::from_int(3), Fx::ZERO, Fx::ONE);
                let world = ClothWorld3d {
                    wind: if moves {
                        Wind3d::steady(push)
                    } else {
                        Wind3d::default()
                    },
                    colliders: &colliders[..swords],
                };
                pose.local.clone_from(&rest.local);
                cloth.step(&mut state, root, black_box(&mut pose), world);
            };
            // Long enough for a cloth that is let alone to come to rest.
            (0..3_000).for_each(&mut tick);
            let mut times = [0u128; 25];
            for time in &mut times {
                let start = Instant::now();
                (0..TICKS).for_each(&mut tick);
                *time = start.elapsed().as_nanos() / TICKS as u128 / 1_000;
            }
            times.sort_unstable();
            let [median, fastest] = [times[12], times[0]];
            println!("{points} points, {label}: {median} us a tick, at best {fastest} us");
        }
    }
}
