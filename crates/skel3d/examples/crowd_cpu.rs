//! Measure the CPU work before a frame reaches the renderer.
use fixed::{Affine3, Angle, Fx, QuatFx, Vec3Fx};
use game::d3::{DrawList3d, Mesh3dId, ModelPack, Pose3d};
use skel3d::{Bone3dId, BoneData3d, Skeleton3d, SkeletonData3d, SpringCollider3d, SpringRig3d};
use std::{hint::black_box, time::Instant};
static PACK: ModelPack = ModelPack { blobs: &[] };
const COUNT: u32 = 256;

fn time(label: &str, mut f: impl FnMut()) {
    let mut samples = Vec::new();
    for i in 0..59 {
        let start = Instant::now();
        f();
        if i >= 8 {
            samples.push(start.elapsed().as_nanos());
        }
    }
    samples.sort_unstable();
    let micros = |ns: u128| {
        let hundredths = (ns + 5) / 10;
        format!("{}.{:02}", hundredths / 100, hundredths % 100)
    };
    println!(
        "{label},{COUNT},{},{}",
        micros(samples[25]),
        micros(samples[48])
    );
}

fn main() {
    let rig = SkeletonData3d::new(
        (0..64u16)
            .map(|i| BoneData3d {
                name: format!("bone{i}"),
                parent: if i == 0 {
                    None
                } else if i % 16 == 0 {
                    Some(Bone3dId(0))
                } else {
                    Some(Bone3dId(i - 1))
                },
                rest_pos: Vec3Fx::Y * Fx::ratio(1, 8),
                rest_rot: QuatFx::from_axis_angle(
                    Vec3Fx::Z,
                    Angle::from_degrees(i32::from(i) % 7 - 3),
                ),
                rest_scale: Vec3Fx::ONE,
                inverse_bind: Affine3::from_trs(Vec3Fx::Y.neg(), QuatFx::IDENTITY, Vec3Fx::ONE),
            })
            .collect(),
    )
    .unwrap();
    let actors: Vec<_> = (0..COUNT)
        .map(|i| {
            let mut actor = Skeleton3d::new();
            let mut pose = actor.evaluate(&rig);
            pose.local[1].rot = QuatFx::from_axis_angle(Vec3Fx::X, Angle::from_degrees(i as i32));
            actor.set_pose_override(Some(pose.clone()));
            (actor, pose)
        })
        .collect();
    let mesh = Mesh3dId {
        pack: &PACK,
        index: 0,
    };
    println!("stage,actors,median_us,p95_us");
    time("draw", || {
        let mut list = DrawList3d::new();
        for (i, (actor, _)) in actors.iter().enumerate() {
            actor.draw(
                i as u32,
                Pose3d::default(),
                Vec3Fx::ONE,
                mesh,
                &rig,
                &mut list,
            );
        }
        black_box(list);
    });
    for n in [1, 8, 32] {
        let colliders = (0..n)
            .map(|i| SpringCollider3d::sphere(Bone3dId(63 - i * (64 / n)), Vec3Fx::X, Fx::ONE));
        let springs = SpringRig3d::new(&rig, 60, [])
            .unwrap()
            .with_colliders(&rig, colliders)
            .unwrap();
        time(&format!("colliders_{n}"), || {
            for (_, pose) in &actors {
                for c in springs.colliders_in_world(&rig, Pose3d::default(), pose) {
                    black_box(c);
                }
            }
        });
    }
}
