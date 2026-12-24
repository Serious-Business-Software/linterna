use fixed::{Fx, QuatFx, Vec3Fx};
use geom3d::{
    Convex3, TriMesh3, capsule_vs_triangle, cast_against_trimesh3, cast_convex3, convex_vs_triangle,
};

#[test]
fn capsule_vs_triangle_catches_interior_piercing_and_large_triangles() {
    let tri = [
        Vec3Fx::new(Fx::from_int(-5), Fx::ZERO, Fx::from_int(-5)),
        Vec3Fx::new(Fx::from_int(5), Fx::ZERO, Fx::from_int(-5)),
        Vec3Fx::new(Fx::ZERO, Fx::ZERO, Fx::from_int(5)),
    ];
    let hit = capsule_vs_triangle(
        Vec3Fx::new(Fx::ZERO, Fx::ratio(1, 2), Fx::ZERO),
        QuatFx::from_axis_angle(Vec3Fx::Z, fixed::Angle::from_degrees(25)),
        Fx::from_int(1),
        Fx::ratio(2, 5),
        tri,
        Vec3Fx::Y,
        [false; 3],
    )
    .expect("tilted capsule piercing large triangle interior must collide");
    assert_eq!(hit.normal, Vec3Fx::Y);
    assert!(hit.depth >= Fx::ratio(2, 5));

    let big_tri = [
        Vec3Fx::new(Fx::from_int(-600), Fx::ZERO, Fx::from_int(-600)),
        Vec3Fx::new(Fx::from_int(600), Fx::ZERO, Fx::from_int(-600)),
        Vec3Fx::new(Fx::ZERO, Fx::ZERO, Fx::from_int(600)),
    ];
    let big_hit = capsule_vs_triangle(
        Vec3Fx::new(Fx::from_int(20), Fx::ratio(1, 5), Fx::ZERO),
        QuatFx::IDENTITY,
        Fx::ratio(1, 2),
        Fx::ratio(2, 5),
        big_tri,
        Vec3Fx::Y,
        [false; 3],
    );
    assert!(big_hit.is_some());
}

#[test]
fn outer_boundary_edge_of_trimesh_is_not_clamped_to_face_normal() {
    let mesh = TriMesh3::build(
        vec![
            Vec3Fx::new(Fx::ZERO, Fx::ZERO, Fx::ZERO),
            Vec3Fx::new(Fx::from_int(4), Fx::ZERO, Fx::ZERO),
            Vec3Fx::new(Fx::from_int(4), Fx::ZERO, Fx::from_int(4)),
            Vec3Fx::new(Fx::ZERO, Fx::ZERO, Fx::from_int(4)),
        ],
        vec![[0, 2, 1], [0, 3, 2]],
    )
    .expect("valid quad trimesh");

    let box3 = Convex3::Box3 {
        half_extents: Vec3Fx::splat(Fx::ratio(1, 2)),
    };
    let mut contacts = Vec::new();
    mesh.contacts_convex(
        &box3,
        Vec3Fx::new(Fx::ratio(-2, 5), Fx::ratio(1, 4), Fx::from_int(2)),
        QuatFx::IDENTITY,
        &mut contacts,
    );
    assert!(!contacts.is_empty());
    assert!(
        contacts.iter().any(|c| c.normal.x < Fx::ratio(-9, 10)),
        "expected outward -X normal on outer edge x=0, got {contacts:?}"
    );

    let cast_hit = cast_against_trimesh3(
        &box3,
        Vec3Fx::new(Fx::from_int(-1), Fx::ratio(1, 4), Fx::from_int(2)),
        QuatFx::IDENTITY,
        Vec3Fx::new(Fx::from_int(1), Fx::ZERO, Fx::ZERO),
        &mesh,
    )
    .expect("horizontal cast into outer edge must hit");
    assert!(cast_hit.normal.x < Fx::ratio(-9, 10));

    let single_tri = [
        Vec3Fx::ZERO,
        Vec3Fx::new(Fx::from_int(4), Fx::ZERO, Fx::from_int(4)),
        Vec3Fx::new(Fx::ZERO, Fx::ZERO, Fx::from_int(4)),
    ];
    let c = convex_vs_triangle(
        &box3,
        Vec3Fx::new(Fx::ratio(-2, 5), Fx::ratio(1, 4), Fx::from_int(2)),
        QuatFx::IDENTITY,
        single_tri,
        Vec3Fx::Y,
        [true, false, false],
    )
    .expect("box hitting outer edge of tri with another shared edge must collide");
    assert!(c.normal.x < Fx::ratio(-9, 10));
}

#[test]
fn cast_convex3_hits_20m_floor_misses_1cm_past_wide_box_and_handles_large_shapes() {
    let cap = Convex3::CapsuleY {
        half_height: Fx::ratio(1, 2),
        radius: Fx::ratio(2, 5),
    };
    let floor = Convex3::Box3 {
        half_extents: Vec3Fx::new(Fx::from_int(10), Fx::ratio(1, 2), Fx::from_int(6)),
    };
    let hit = cast_convex3(
        &cap,
        Vec3Fx::new(Fx::from_int(12), Fx(125_029), Fx(1_081_344)),
        QuatFx::IDENTITY,
        Vec3Fx::new(Fx::ZERO, Fx(-3_276), Fx::ZERO),
        &floor,
        Vec3Fx::new(Fx::from_int(12), Fx::ratio(1, 2), Fx::from_int(16)),
        QuatFx::IDENTITY,
    )
    .expect("vertical cast onto 20m floor slab at z=16.5 must hit");
    assert!(hit.normal.y > Fx::ratio(95, 100));

    let near_miss = cast_convex3(
        &cap,
        Vec3Fx::new(Fx::from_int(5), Fx::ratio(191, 100), Fx::from_int(12)),
        QuatFx::IDENTITY,
        Vec3Fx::new(Fx::from_int(10), Fx::ZERO, Fx::ZERO),
        &floor,
        Vec3Fx::new(Fx::from_int(12), Fx::ratio(1, 2), Fx::from_int(16)),
        QuatFx::IDENTITY,
    );
    assert!(
        near_miss.is_none(),
        "1cm clearance sweep above 20m box must miss cleanly, got {near_miss:?}"
    );

    let big_box = Convex3::Box3 {
        half_extents: Vec3Fx::new(Fx::from_int(500), Fx::from_int(2), Fx::from_int(500)),
    };
    let big_hit = cast_convex3(
        &cap,
        Vec3Fx::new(Fx::from_int(100), Fx::from_int(5), Fx::from_int(100)),
        QuatFx::IDENTITY,
        Vec3Fx::new(Fx::ZERO, Fx::from_int(-4), Fx::ZERO),
        &big_box,
        Vec3Fx::ZERO,
        QuatFx::IDENTITY,
    )
    .expect("cast onto 500m box must not overflow simplex_closest");
    assert!(big_hit.normal.y > Fx::ratio(9, 10));
}
