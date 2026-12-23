use fixed::{Aabb3, Affine3, Angle, Frustum3, Fx, Plane3, QuatFx, Ray3, Vec3Fx};

#[test]
fn ray3_hits_aabb_with_exact_face_normal_and_misses_behind() {
    let target = Aabb3::from_center_half_extents(
        Vec3Fx::new(Fx::ZERO, Fx::ZERO, Fx::from_int(-5)),
        Vec3Fx::ONE,
    );
    let ray = Ray3::new(Vec3Fx::ZERO, Vec3Fx::NEG_Z, Fx::from_int(20)).unwrap();
    let hit = ray.intersect_aabb(target).expect("front face hit");
    assert_eq!(hit.toi, Fx::from_int(4));
    assert_eq!(hit.normal, Vec3Fx::Z);
    assert_eq!(hit.point, Vec3Fx::new(Fx::ZERO, Fx::ZERO, Fx::from_int(-4)));
    let short = Ray3::new(Vec3Fx::ZERO, Vec3Fx::NEG_Z, Fx::from_int(3)).unwrap();
    assert!(short.intersect_aabb(target).is_none());
}

#[test]
fn frustum3_culls_boxes_outside_fov_and_near_far() {
    let f = Frustum3::from_perspective(
        QuatFx::IDENTITY,
        Angle::from_degrees(90),
        Fx::ONE,
        Fx::ONE,
        Fx::from_int(50),
    );
    let inside = Aabb3::from_center_half_extents(
        Vec3Fx::new(Fx::ZERO, Fx::ZERO, Fx::from_int(-10)),
        Vec3Fx::ONE,
    );
    let behind = Aabb3::from_center_half_extents(
        Vec3Fx::new(Fx::ZERO, Fx::ZERO, Fx::from_int(5)),
        Vec3Fx::ONE,
    );
    let far_left = Aabb3::from_center_half_extents(
        Vec3Fx::new(Fx::from_int(-25), Fx::ZERO, Fx::from_int(-10)),
        Vec3Fx::ONE,
    );
    assert!(f.intersects_aabb(inside));
    assert!(!f.intersects_aabb(behind));
    assert!(!f.intersects_aabb(far_left));
}

#[test]
fn aabb3_clearance_union_and_transformed_bounds() {
    assert_eq!(Aabb3::from_points(&[]), None);
    let b = Aabb3::from_points(&[
        Vec3Fx::new(Fx::from_int(3), Fx::from_int(-1), Fx::from_int(2)),
        Vec3Fx::new(Fx::from_int(-1), Fx::from_int(5), Fx::from_int(-4)),
    ])
    .unwrap();
    assert_eq!(
        b.min,
        Vec3Fx::new(Fx::from_int(-1), Fx::from_int(-1), Fx::from_int(-4))
    );
    assert_eq!(
        b.max,
        Vec3Fx::new(Fx::from_int(3), Fx::from_int(5), Fx::from_int(2))
    );
    assert_eq!(
        b.center(),
        Vec3Fx::new(Fx::ONE, Fx::from_int(2), Fx::from_int(-1))
    );
    assert_eq!(
        b.half_extents(),
        Vec3Fx::new(Fx::from_int(2), Fx::from_int(3), Fx::from_int(3))
    );
    assert!(b.contains(b.center()));
    assert!(b.overlaps(b));

    let table = Aabb3::from_center_half_extents(
        Vec3Fx::new(Fx::ZERO, Fx::ratio(5, 8), Fx::ZERO),
        Vec3Fx::new(Fx::from_int(2), Fx::ratio(5, 8), Fx::from_int(2)),
    );
    let crate_above = Aabb3::from_center_half_extents(
        Vec3Fx::new(Fx::ZERO, Fx::ratio(9, 4), Fx::ZERO),
        Vec3Fx::splat(Fx::ratio(1, 2)),
    );
    assert_eq!(crate_above.signed_clearance(table, 1), Fx::ratio(1, 2));
    assert_eq!(table.union(crate_above).max.y, crate_above.max.y);

    let xf = Affine3::from_trs(
        Vec3Fx::new(Fx::from_int(10), Fx::ZERO, Fx::ZERO),
        QuatFx::from_axis_angle(Vec3Fx::Y, Angle::QUARTER_TURN),
        Vec3Fx::new(Fx::from_int(2), Fx::ONE, Fx::ONE),
    );
    let unit = Aabb3::from_center_half_extents(Vec3Fx::ZERO, Vec3Fx::ONE);
    let tb = unit.transformed_bounds(xf);
    assert!((tb.min.x.raw() - Fx::from_int(9).raw()).abs() <= 4);
    assert!((tb.max.x.raw() - Fx::from_int(11).raw()).abs() <= 4);
    assert!((tb.min.z.raw() + Fx::from_int(2).raw()).abs() <= 4);
    assert!((tb.max.z.raw() - Fx::from_int(2).raw()).abs() <= 4);
}

#[test]
fn ray3_parallel_inside_and_ortho_rotated_frustum() {
    assert!(Ray3::new(Vec3Fx::ZERO, Vec3Fx::ZERO, Fx::ONE).is_none());
    assert!(Ray3::new(Vec3Fx::ZERO, Vec3Fx::X, Fx::from_int(-1)).is_none());

    let box3 = Aabb3::from_center_half_extents(Vec3Fx::ZERO, Vec3Fx::splat(Fx::from_int(2)));
    // Parallel ray outside X slab misses even when Y and Z overlap.
    let miss_parallel = Ray3::new(
        Vec3Fx::new(Fx::from_int(5), Fx::ZERO, Fx::from_int(5)),
        Vec3Fx::NEG_Z,
        Fx::from_int(20),
    )
    .unwrap();
    assert!(miss_parallel.intersect_aabb(box3).is_none());

    // Ray starting inside box hits at toi == 0 with opposing dominant normal.
    let inside_ray = Ray3::new(Vec3Fx::ZERO, Vec3Fx::X, Fx::from_int(5)).unwrap();
    let hit = inside_ray.intersect_aabb(box3).unwrap();
    assert_eq!(hit.toi, Fx::ZERO);
    assert_eq!(hit.point, Vec3Fx::ZERO);
    assert_eq!(hit.normal, Vec3Fx::new(-Fx::ONE, Fx::ZERO, Fx::ZERO));

    let p = Plane3 {
        normal_q30: [0, 1 << 30, 0],
        dist: Fx::from_int(-2),
    };
    assert_eq!(
        p.signed_distance(Vec3Fx::new(Fx::ZERO, Fx::from_int(5), Fx::ZERO)),
        Fx::from_int(3)
    );

    // Orthographic camera turned +90 deg around +Y looks along -X.
    let ortho = Frustum3::from_orthographic(
        QuatFx::from_axis_angle(Vec3Fx::Y, Angle::QUARTER_TURN),
        Fx::from_int(4),
        Fx::from_int(3),
        Fx::ONE,
        Fx::from_int(20),
    );
    let in_front = Aabb3::from_center_half_extents(
        Vec3Fx::new(Fx::from_int(-10), Fx::ZERO, Fx::ZERO),
        Vec3Fx::ONE,
    );
    let side_miss = Aabb3::from_center_half_extents(
        Vec3Fx::new(Fx::from_int(-10), Fx::from_int(6), Fx::ZERO),
        Vec3Fx::ONE,
    );
    assert!(ortho.intersects_aabb(in_front));
    assert!(!ortho.intersects_aabb(side_miss));
}
