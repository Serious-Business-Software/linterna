use fixed::{Angle, Fx, QuatFx, Vec3Fx, WorldPos3};
use game::StateHasher;
use scene3d::{Scene3d, Scene3dError, Transform3d};

#[test]
fn parent_child_trs_matches_affine_then_and_pose() {
    let origin = WorldPos3::from_units(Fx::from_int(10), Fx::ZERO, Fx::from_int(-4));
    let mut scene = Scene3d::new(origin);

    let root_t = Transform3d {
        pos: Vec3Fx::new(Fx::from_int(2), Fx::ZERO, Fx::ZERO),
        rot: QuatFx::from_axis_angle(Vec3Fx::Y, Angle::from_degrees(90)),
        scale: Vec3Fx::splat(Fx::from_int(2)),
    };
    let child_t = Transform3d {
        pos: Vec3Fx::new(Fx::from_int(3), Fx::from_int(1), Fx::ZERO),
        rot: QuatFx::from_axis_angle(Vec3Fx::Y, Angle::from_degrees(90)),
        scale: Vec3Fx::splat(Fx::ratio(1, 2)),
    };

    let root = scene.spawn("root", root_t).expect("spawn root");
    let child = scene
        .spawn_child(root, "child", child_t)
        .expect("spawn child");

    let expected_affine = root_t.to_affine().then(child_t.to_affine());
    assert_eq!(scene.world_affine(child), Some(expected_affine));

    let (pos, rot, scale) = scene.world_pose(child).expect("world pose");
    assert_eq!(pos, origin.offset(expected_affine.translation));
    assert_eq!(rot, root_t.rot * child_t.rot);
    assert_eq!(scale, Vec3Fx::ONE);
}

#[test]
fn reparent_rejects_cycles_and_self_parenting() {
    let mut scene = Scene3d::default();
    let a = scene.spawn("a", Transform3d::IDENTITY).unwrap();
    let b = scene.spawn_child(a, "b", Transform3d::IDENTITY).unwrap();
    let c = scene.spawn_child(b, "c", Transform3d::IDENTITY).unwrap();

    assert_eq!(
        scene.reparent(a, Some(a)),
        Err(Scene3dError::Cycle { node: a, parent: a })
    );
    assert_eq!(
        scene.reparent(a, Some(c)),
        Err(Scene3dError::Cycle { node: a, parent: c })
    );
    assert_eq!(scene.node(a).unwrap().parent, None);

    assert_eq!(
        scene.spawn("a", Transform3d::IDENTITY),
        Err(Scene3dError::DuplicateName("a".to_string()))
    );
    assert_eq!(
        scene.spawn("bad/name", Transform3d::IDENTITY),
        Err(Scene3dError::InvalidName("bad/name".to_string()))
    );

    assert_eq!(scene.despawn_subtree(b), Ok(2));
    assert_eq!(scene.len(), 1);
    assert_eq!(scene.node(a).unwrap().children, vec![]);
    assert!(scene.node_by_name("c").is_none());
}

#[test]
fn hash_into_is_deterministic_across_equivalent_constructions() {
    let t1 = Transform3d {
        pos: Vec3Fx::new(Fx::from_int(1), Fx::from_int(2), Fx::from_int(3)),
        rot: QuatFx::from_axis_angle(Vec3Fx::Y, Angle::from_degrees(45)),
        scale: Vec3Fx::ONE,
    };
    let t2 = Transform3d {
        pos: Vec3Fx::new(Fx::from_int(-2), Fx::ZERO, Fx::from_int(4)),
        ..Transform3d::IDENTITY
    };

    let mut s_a = Scene3d::default();
    let r_a = s_a.spawn("root", t1).unwrap();
    let _c_a = s_a.spawn_child(r_a, "child", t2).unwrap();

    let mut s_b = Scene3d::default();
    let tmp = s_b.spawn("scratch", Transform3d::IDENTITY).unwrap();
    s_b.despawn_subtree(tmp).unwrap();
    let c_b = s_b.spawn("child", t2).unwrap();
    let r_b = s_b.spawn("root", t1).unwrap();
    s_b.reparent(c_b, Some(r_b)).unwrap();

    let hash_scene = |s: &Scene3d| {
        let mut h = StateHasher::new();
        s.hash_into(&mut h);
        h.finish()
    };
    assert_eq!(hash_scene(&s_a), hash_scene(&s_b));
}

#[test]
fn cached_descendants_follow_edits_reparenting_and_origin_changes() {
    let mut scene = Scene3d::default();
    let shift = |x| Transform3d {
        pos: Vec3Fx::new(Fx::from_int(x), Fx::ZERO, Fx::ZERO),
        ..Transform3d::IDENTITY
    };
    let a = scene.spawn("a", shift(1)).unwrap();
    let b = scene.spawn_child(a, "b", shift(2)).unwrap();
    let c = scene.spawn_child(b, "c", shift(3)).unwrap();
    let later = scene.spawn("later", shift(8)).unwrap();
    let cold = scene.clone();
    assert_eq!(scene.world_affine(c).unwrap().translation, shift(6).pos);
    assert_eq!(scene, cold);
    scene.set_transform(a, shift(5)).unwrap();
    scene.set_transform(a, shift(6)).unwrap();
    assert_eq!(scene.world_affine(c).unwrap().translation, shift(11).pos);
    scene.reparent(b, Some(later)).unwrap();
    assert_eq!(scene.world_affine(c).unwrap().translation, shift(13).pos);
    scene.origin = WorldPos3::ORIGIN.offset(shift(9).pos);
    assert_eq!(
        scene.world_pose(c).unwrap().0,
        WorldPos3::ORIGIN.offset(shift(22).pos)
    );
    scene.despawn_subtree(later).unwrap();
    assert!(scene.world_pose(c).is_none());
}
