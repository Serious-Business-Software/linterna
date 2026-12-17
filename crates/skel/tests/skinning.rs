//! Skeletal animation contract test 14 (rule 18), and test 13's flip case: the weighted fixture's vertices at three
//! ticks equal hand-computed values; plain and weighted meshes with deforms; regions as quads; colours; skins and
//! slot overrides; flips applied to bones and geometry alike, including under `NoRotation`, and mirroring IK.

use fixed::{Affine, Angle, Fx, Vec2Fx};
use skel::conformance::{ik_arm, layered, weighted};
use skel::{Geometry, GeometryItem, Inherit, Skeleton, SkeletonId, TrackPlay};

const U: i32 = 65536;

fn v(x: i32, y: i32) -> Vec2Fx {
    Vec2Fx::new(Fx(x), Fx(y))
}

fn close(a: &[Vec2Fx], b: &[Vec2Fx], within: i32) -> bool {
    a.len() == b.len()
        && a.iter().zip(b).all(|(p, q)| {
            (p.x.raw() - q.x.raw()).abs() <= within && (p.y.raw() - q.y.raw()).abs() <= within
        })
}

fn item(g: &Geometry, slot: u16) -> &GeometryItem {
    g.items.iter().find(|i| i.slot == slot).expect("slot drawn")
}

fn bent(tick: u32, flip: bool) -> (SkeletonId, Geometry) {
    let id = SkeletonId::leak(weighted());
    let mut sk = Skeleton::new(id, 0, 60, 0);
    sk.set(
        0,
        id.data().animation("bend").expect("bend"),
        TrackPlay::default(),
    );
    sk.set_flip(flip, false);
    sk.advance(tick, &mut Vec::new());
    let g = sk.pose().geometry(&sk);
    (id, g)
}

#[test]
fn the_weighted_fixture_matches_hand_computed_vertices() {
    // Hip at (0, 4); the thigh turned -90 degrees hangs down; the shin starts at (0, 2).
    let (_, g) = bent(0, false);
    let leg = [
        v(U / 2, 4 * U),
        v(-U / 2, 4 * U),
        v(U / 2, 2 * U),
        v(-U / 2, 2 * U),
        v(U / 2, 0),
        v(-U / 2, 0),
    ];
    assert!(
        close(&item(&g, 0).points, &leg, 2),
        "{:?}",
        item(&g, 0).points
    );
    let patch = [v(-U, 5 * U), v(U, 5 * U), v(-U, 3 * U)];
    assert!(close(&item(&g, 1).points, &patch, 0));
    // Half a second in: the shin has turned 45 degrees and the patch's deform is halfway.
    let (_, g) = bent(30, false);
    let points = &item(&g, 0).points;
    assert!(close(&points[..2], &leg[..2], 2));
    // Vertex 2 is half the thigh's (0.5, 2) and half the shin's (0.3536, 2.3536); vertex 4 is the shin's
    // (2.5 * 0.7071, 2 - 1.5 * 0.7071).
    assert!(
        close(
            &[points[2], points[4]],
            &[v(27969, 142656), v(115852, 61561)],
            8
        ),
        "{points:?}"
    );
    let patch = [v(-U, 5 * U + U / 2), v(U, 5 * U + U / 2), v(-U, 3 * U)];
    assert!(close(&item(&g, 1).points, &patch, 0));
    // At the end the shin points along +x from (0, 2).
    let (_, g) = bent(60, false);
    let points = &item(&g, 0).points;
    assert!(close(
        &[points[4], points[5]],
        &[v(2 * U, 2 * U + U / 2), v(2 * U, 2 * U - U / 2)],
        2
    ));
}

#[test]
fn regions_are_quads_and_colours_multiply() {
    let (_, g) = bent(0, false);
    let hat = item(&g, 2);
    let quad = [v(-U, 5 * U), v(U, 5 * U), v(U, 6 * U), v(-U, 6 * U)];
    assert!(close(&hat.points, &quad, 0), "{:?}", hat.points);
    assert_eq!(hat.triangles, vec![[0, 1, 2], [0, 2, 3]]);
    assert_eq!(
        hat.uvs,
        vec![[0, 65535], [65535, 65535], [65535, 0], [0, 0]]
    );
    let patch = item(&g, 1);
    assert_eq!((patch.color.r, patch.color.g, patch.color.b), (255, 128, 0));
    let order: Vec<u16> = g.items.iter().map(|i| i.slot).collect();
    assert_eq!(
        order,
        vec![0, 1, 2],
        "bounding boxes and points are not drawn"
    );
}

#[test]
fn flips_mirror_bones_and_geometry_alike() {
    for tick in [0, 30, 60] {
        let (_, plain) = bent(tick, false);
        let (_, flipped) = bent(tick, true);
        for (a, b) in plain.items.iter().zip(&flipped.items) {
            let mirrored: Vec<Vec2Fx> = a.points.iter().map(|p| v(-p.x.raw(), p.y.raw())).collect();
            assert!(
                close(&b.points, &mirrored, 1),
                "slot {} at tick {tick}",
                a.slot
            );
        }
    }
    // A hat on a NoRotation bone under a turned parent mirrors with the body.
    let mut data = weighted();
    data.bones[0].setup.rotation = Fx(30 * U);
    data.bones[1].inherit = Inherit::NoRotation;
    let id = SkeletonId::leak(data);
    let mut sk = Skeleton::new(id, 0, 60, 0);
    let plain = sk.pose().geometry(&sk);
    sk.set_flip(true, false);
    let pose = sk.pose();
    let flipped = pose.geometry(&sk);
    let mirror = |p: &Vec2Fx| v(-p.x.raw(), p.y.raw());
    let hat: Vec<Vec2Fx> = item(&plain, 2).points.iter().map(mirror).collect();
    assert!(close(&item(&flipped, 2).points, &hat, 1));
    let unflipped = Skeleton::new(id, 0, 60, 0).pose();
    let f = sk.flip();
    let expect: Vec<Affine> = unflipped.bones.iter().map(|b| f.then(*b)).collect();
    assert_eq!(pose.bones, expect);
}

#[test]
fn ik_under_a_flip_mirrors_the_bend() {
    let id = SkeletonId::leak(ik_arm());
    let data = id.data();
    let lower = data.bone("lower").expect("lower").index();
    let upper = data.bone("upper").expect("upper").index();
    let mut sk = Skeleton::new(id, 0, 60, 0);
    sk.set_flip(true, false);
    let pose = sk.pose();
    let tip = pose.bones[lower].apply(Vec2Fx::new(data.bones[lower].length, Fx::ZERO));
    assert!(close(&[tip], &[v(-3 * U, U)], 4 * U / 256), "{tip:?}");
    let rel = Angle(
        pose.bones[lower]
            .rotation()
            .0
            .wrapping_sub(pose.bones[upper].rotation().0),
    );
    assert!(rel.to_degrees_fx().raw() < 0, "the bend mirrors");
    // A game target is given in flipped space.
    sk.set_ik_target(
        data.ik_constraint("reach").expect("reach"),
        Some(v(-U, 3 * U)),
    );
    let pose = sk.pose();
    let tip = pose.bones[lower].apply(Vec2Fx::new(data.bones[lower].length, Fx::ZERO));
    assert!(close(&[tip], &[v(-U, 3 * U)], 4 * U / 256), "{tip:?}");
}

#[test]
fn skins_and_overrides_choose_what_is_drawn() {
    let mut data = layered();
    let body = data.slot("body").expect("body").index() as u16;
    if let Some(skel::Attachment::Region { frame, .. }) = data.skins[1]
        .attachments
        .get_mut(&(body, "body".to_string()))
    {
        *frame = 3;
    }
    let id = SkeletonId::leak(data);
    let data = id.data();
    let head = data.slot("head").expect("head");
    let mut sk = Skeleton::new(id, 0, 60, 0);
    let frame_of = |sk: &Skeleton, slot: u16| {
        let g = sk.pose().geometry(sk);
        g.items.iter().find(|i| i.slot == slot).map(|i| i.frame)
    };
    assert_eq!(frame_of(&sk, body), Some(0));
    sk.set_skins(&[data.skin("armor").expect("armor")]);
    assert_eq!(frame_of(&sk, body), Some(3), "the armor skin's body wins");
    assert_eq!(sk.skin_indices(), vec![1]);
    sk.set_attachment(head, None);
    assert_eq!(frame_of(&sk, head.index() as u16), None);
    sk.set_attachment(head, Some("head_hurt"));
    assert_eq!(
        sk.pose().slots[head.index()].attachment.as_deref(),
        Some("head_hurt")
    );
    sk.clear_attachment(head);
    assert_eq!(
        sk.pose().slots[head.index()].attachment.as_deref(),
        Some("head")
    );
}
