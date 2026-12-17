//! Fixes from the M4 and M5 review (rules 5, 17, 18): two-bone IK reaches its target under a reflected or unevenly
//! scaled first bone; IK on a bone that does not inherit normally is refused; an animation that deforms two
//! attachments of one slot keeps the shown one's deform; malformed code-built data does not panic the pose.

use fixed::{Fx, Vec2Fx};
use skel::conformance::{ik_arm, weighted};
use skel::{
    Animation, Attachment, Curve, DeformKey, Inherit, Pose, Skeleton, SkeletonData, SkeletonId,
    Timeline, TrackPlay,
};

const U: i32 = 65536;

fn tip(data: &SkeletonData, pose: &Pose) -> Vec2Fx {
    let lower = data.bone("lower").expect("lower").index();
    pose.bones[lower].apply(Vec2Fx::new(data.bones[lower].length, Fx::ZERO))
}

fn reaches(data: SkeletonData) {
    let id = SkeletonId::leak(data);
    let at = tip(id.data(), &Skeleton::new(id, 0, 60, 0).pose());
    let close = |a: Fx, b: i32| (a.raw() - b).abs() <= 4 * U / 256;
    assert!(close(at.x, 3 * U) && close(at.y, U), "{at:?}");
}

#[test]
fn ik_reaches_under_a_reflected_or_uneven_first_bone() {
    let upper = |data: &SkeletonData| data.bone("upper").expect("upper").index();
    let mut flipped_y = ik_arm();
    let u = upper(&flipped_y);
    flipped_y.bones[u].setup.scale_y = Fx(-U);
    reaches(flipped_y);
    let mut flipped_x = ik_arm();
    let lower = flipped_x.bone("lower").expect("lower").index();
    flipped_x.bones[u].setup.scale_x = Fx(-U);
    flipped_x.bones[lower].setup.x = Fx(-2 * U);
    reaches(flipped_x);
    // Under uneven scale a turned child changes length, so rule 17 is exact only in direction: the child points
    // at the target from its origin.
    let mut tall = ik_arm();
    tall.bones[u].setup.scale_y = Fx(2 * U);
    let id = SkeletonId::leak(tall);
    let pose = Skeleton::new(id, 0, 60, 0).pose();
    let o = pose.bones[lower];
    let (a, b) = (tip(id.data(), &pose), Vec2Fx::new(Fx(3 * U), Fx(U)));
    let d = |p: Vec2Fx| {
        (
            i128::from(p.x.raw() - o.tx.raw()),
            i128::from(p.y.raw() - o.ty.raw()),
        )
    };
    let ((ax, ay), (bx, by)) = (d(a), d(b));
    let cross = (ax * by - ay * bx).abs();
    let norms = (ax * ax + ay * ay).isqrt() * (bx * bx + by * by).isqrt();
    assert!(
        cross * 100 <= norms && ax * bx + ay * by > 0,
        "{a:?} from {o:?}"
    );
}

#[test]
fn ik_on_a_bone_that_does_not_inherit_normally_is_refused() {
    for mode in [
        Inherit::OnlyTranslation,
        Inherit::NoRotation,
        Inherit::NoScale,
    ] {
        let mut data = ik_arm();
        let lower = data.bone("lower").expect("lower").index();
        data.bones[lower].inherit = mode;
        let e = data.validate(&|_| true).expect_err("refused").to_string();
        assert!(e.contains("lower") && e.contains("inherit"), "{e}");
    }
}

#[test]
fn the_shown_attachments_deform_wins() {
    let mut data = weighted();
    let patch = data.slot("patch").expect("patch").index() as u16;
    let mesh = data.skins[0].attachments[&(patch, "patch".to_string())].clone();
    let Attachment::Mesh { vertices, .. } = &mesh else {
        panic!("a mesh");
    };
    let n = vertices.len();
    data.skins[0]
        .attachments
        .insert((patch, "patch2".to_string()), mesh.clone());
    let deform = |name: &str, dy: i32| Timeline::Deform {
        slot: patch,
        skin: 0,
        attachment: name.to_string(),
        keys: vec![DeformKey {
            time_us: 0,
            offsets: vec![Vec2Fx::new(Fx::ZERO, Fx(dy)); n],
            curve: Curve::Linear,
        }],
    };
    data.animations.push(Animation {
        name: "swap".to_string(),
        duration_us: 1_000_000,
        timelines: vec![
            Timeline::Attachment {
                slot: patch,
                keys: vec![(0, Some("patch2".to_string()))],
            },
            deform("patch2", U),
            deform("patch", 2 * U),
        ],
    });
    data.animations.sort_by(|a, b| a.name.cmp(&b.name));
    let id = SkeletonId::leak(data);
    let mut sk = Skeleton::new(id, 0, 60, 0);
    sk.set(
        0,
        id.data().animation("swap").expect("swap"),
        TrackPlay::default(),
    );
    let pose = sk.pose();
    let d = pose.deforms[usize::from(patch)].as_ref().expect("a deform");
    assert_eq!((d.attachment.as_str(), d.offsets[0].y), ("patch2", Fx(U)));
    let shown = pose.geometry(&sk);
    assert_eq!(shown.items.iter().filter(|i| i.slot == patch).count(), 1);
}

#[test]
fn malformed_code_built_data_does_not_panic() {
    let mut data = ik_arm();
    data.ik[0].bones = vec![99, 100];
    data.ik[1].bones = vec![];
    let id = SkeletonId::leak(data);
    let sk = Skeleton::new(id, 0, 60, 0);
    let _ = sk.pose();
    let mut pose = Skeleton::new(SkeletonId::leak(weighted()), 0, 60, 0).pose();
    pose.deforms.clear();
    let w = SkeletonId::leak(weighted());
    let _ = pose.geometry(&Skeleton::new(w, 0, 60, 0));
}
