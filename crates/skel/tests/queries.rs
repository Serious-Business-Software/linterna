//! Skeletal animation contract tests 15 (rule 19) and 16 (rules 11, 15): bounding boxes and points agree with the
//! pose drawn at the same tick, `contains` counts edges and corners and picks the topmost box, and the pose is a
//! pure function of the skeleton that never panics and saturates only past `Fx`'s range.

use fixed::{Angle, Fx, Vec2Fx};
use proptest::prelude::*;
use skel::conformance::{ik_arm, layered, weighted};
use skel::{Attachment, MeshVertices, Skeleton, SkeletonId, Skin, SlotData, TrackPlay};

const U: i32 = 65536;

fn v(x: i32, y: i32) -> Vec2Fx {
    Vec2Fx::new(Fx(x), Fx(y))
}

#[test]
fn bounds_follow_the_pose_at_the_same_tick() {
    let id = SkeletonId::leak(weighted());
    let data = id.data();
    let shin = data.bone("shin").expect("shin");
    let shin_box = data.slot("shin_box").expect("shin_box");
    let mut sk = Skeleton::new(id, 0, 60, 0);
    sk.set(
        0,
        data.animation("bend").expect("bend"),
        TrackPlay::default(),
    );
    for tick in [0, 17, 30, 60] {
        sk.advance(tick, &mut Vec::new());
        let pose = sk.pose();
        let local = [v(0, -U / 2), v(2 * U, -U / 2), v(2 * U, U / 2), v(0, U / 2)];
        let expect: Vec<Vec2Fx> = local.iter().map(|p| pose.bone(shin).apply(*p)).collect();
        assert_eq!(pose.bounds(&sk, shin_box), Some(expect), "tick {tick}");
    }
    let pose = sk.pose();
    assert_eq!(pose.bounds(&sk, data.slot("hat").expect("hat")), None);
}

#[test]
fn contains_counts_edges_and_corners_and_picks_the_topmost() {
    let mut data = weighted();
    // A second box on the hip, drawn above the shin's, covering x in [-1, 0] and y in [1, 3].
    let hip = data.bone("hip").expect("hip").index() as u16;
    data.slots.push(SlotData {
        name: "hip_box".to_string(),
        bone: hip,
        color: game::Rgba::new(255, 255, 255, 255),
        attachment: Some("hip_box".to_string()),
    });
    let corners = vec![v(-U, -3 * U), v(0, -3 * U), v(0, -U), v(-U, -U)];
    let slot = (data.slots.len() - 1) as u16;
    let attachment = Attachment::BoundingBox {
        vertices: MeshVertices::Plain(corners),
    };
    let default: &mut Skin = &mut data.skins[0];
    default
        .attachments
        .insert((slot, "hip_box".to_string()), attachment);
    let id = SkeletonId::leak(data);
    let data = id.data();
    let (shin_box, hip_box) = (
        data.slot("shin_box").expect("a"),
        data.slot("hip_box").expect("b"),
    );
    let sk = Skeleton::new(id, 0, 60, 0);
    let pose = sk.pose();
    // The shin's box covers x in [-0.5, 0.5] and y in [0, 2] at setup.
    assert_eq!(pose.contains(&sk, v(U / 4, U / 2)), Some(shin_box));
    assert_eq!(
        pose.contains(&sk, v(U / 2, U)),
        Some(shin_box),
        "on an edge"
    );
    assert_eq!(
        pose.contains(&sk, v(U / 2, 0)),
        Some(shin_box),
        "on a corner"
    );
    assert_eq!(pose.contains(&sk, v(U / 2 + 1, U)), None);
    assert_eq!(
        pose.contains(&sk, v(-U / 4, U + U / 2)),
        Some(hip_box),
        "the topmost wins"
    );
    assert_eq!(pose.contains(&sk, v(-U + 1, 2 * U)), Some(hip_box));
}

#[test]
fn points_have_a_position_and_an_angle() {
    let id = SkeletonId::leak(weighted());
    let data = id.data();
    let toe = data.slot("toe").expect("toe");
    let mut sk = Skeleton::new(id, 0, 60, 0);
    // The toe is at the shin's (2, 0), turned -90 degrees: at (0, 0), facing -x.
    let (at, angle) = sk.pose().point(&sk, toe).expect("a point");
    assert_eq!(at, v(0, 0));
    assert_eq!(angle.to_degrees_fx(), Fx(180 * U));
    sk.set_flip(true, false);
    let (at, angle) = sk.pose().point(&sk, toe).expect("a point");
    assert_eq!((at, angle), (v(0, 0), Angle::ZERO));
    assert_eq!(sk.pose().point(&sk, data.slot("hat").expect("hat")), None);
}

#[test]
fn the_pose_is_a_pure_function_of_the_skeleton() {
    let id = SkeletonId::leak(layered());
    let mut sk = Skeleton::new(id, 0, 60, 0);
    sk.set(
        0,
        id.data().animation("walk").expect("walk"),
        TrackPlay {
            looping: true,
            ..TrackPlay::default()
        },
    );
    sk.advance(23, &mut Vec::new());
    assert_eq!(sk.pose(), sk.pose());
    assert_eq!(sk.clone().pose(), sk.pose());
    // Scaled far past Fx's range, the pose saturates and says so.
    let mut big = layered();
    big.bones[0].setup.scale_x = Fx(30000 * U);
    big.bones[1].setup.x = Fx(30000 * U);
    let id = SkeletonId::leak(big);
    assert!(Skeleton::new(id, 0, 60, 0).pose().saturations > 0);
}

/// One mutator call: (kind, track, animation or skin or slot index, a parameter).
type Call = (u8, u8, u8, i32);

fn call() -> impl Strategy<Value = Call> {
    (0u8..6, 0u8..4, 0u8..8, -3i32..400)
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(128))]

    #[test]
    fn random_calls_never_panic_or_saturate(calls in prop::collection::vec(call(), 0..40)) {
        for fixture in [layered(), ik_arm()] {
            let id = SkeletonId::leak(fixture);
            let data = id.data();
            let mut sk = Skeleton::new(id, 1, 60, 0);
            let mut tick = 0;
            for &(kind, track, which, n) in &calls {
                let track = usize::from(track);
                let anim = data.animation(&data.animations[usize::from(which) % data.animations.len()].name).expect("an animation");
                let play = TrackPlay { looping: n % 2 == 0, speed: Fx(n * 400), mix_ticks: n.unsigned_abs() % 20, delay: n.unsigned_abs() % 7, weight: Fx(n * 300), ..TrackPlay::default() };
                match kind {
                    0 => sk.set(track, anim, play),
                    1 => sk.queue(track, anim, play),
                    2 => sk.clear(track, n.unsigned_abs() % 15),
                    3 => {
                        let skins: Vec<_> = data.skins.iter().skip(1).take(usize::from(which) % 2).map(|s| data.skin(&s.name).expect("a skin")).collect();
                        sk.set_skins(&skins);
                    }
                    4 => if let Some(ik) = data.ik.first() {
                        let ik = data.ik_constraint(&ik.name).expect("ik");
                        sk.set_ik_target(ik, (n > 0).then(|| v(n * 900, -n * 500)));
                    },
                    _ => {
                        tick += n.unsigned_abs() % 90;
                        sk.advance(tick, &mut Vec::new());
                    }
                }
                let pose = sk.pose();
                prop_assert_eq!(pose.saturations, 0);
                let _ = pose.geometry(&sk);
            }
        }
    }
}
