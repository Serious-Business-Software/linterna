use fixed::{Fx, QuatFx, Ray3, Vec3Fx};
use geom3d::{
    Geom3dError, capsule_vs_triangle, closest_on_triangle, ray_triangle, sphere_vs_triangle,
};

#[test]
fn triangle_raycast_and_shared_edge_clamping_work_exactly() {
    let tri = [
        Vec3Fx::new(Fx::from_int(-2), Fx::ZERO, Fx::from_int(-2)),
        Vec3Fx::new(Fx::from_int(2), Fx::ZERO, Fx::from_int(2)),
        Vec3Fx::new(Fx::from_int(2), Fx::ZERO, Fx::from_int(-2)),
    ];
    let (cl, on_shared) = closest_on_triangle(
        Vec3Fx::new(Fx::ZERO, Fx::ratio(1, 2), Fx::ZERO),
        tri,
        [true, false, false],
    );
    assert_eq!(cl, Vec3Fx::ZERO);
    assert!(on_shared);

    let sc = sphere_vs_triangle(
        Vec3Fx::new(Fx::ZERO, Fx::ratio(1, 4), Fx::ZERO),
        Fx::ratio(1, 2),
        tri,
        Vec3Fx::Y,
        [true, false, false],
    )
    .expect("sphere penetrates triangle");
    assert_eq!(sc.normal, Vec3Fx::Y);
    assert_eq!(sc.depth, Fx::ratio(1, 4));

    let cc = capsule_vs_triangle(
        Vec3Fx::new(Fx::ZERO, Fx::ratio(3, 4), Fx::ZERO),
        QuatFx::IDENTITY,
        Fx::ratio(1, 2),
        Fx::ratio(1, 2),
        tri,
        Vec3Fx::Y,
        [true, false, false],
    )
    .expect("capsule penetrates shared edge");
    assert_eq!(cc.normal, Vec3Fx::Y);
    assert_eq!(cc.depth, Fx::ratio(1, 4));

    let down = Ray3::new(
        Vec3Fx::new(Fx::ONE, Fx::from_int(3), Fx::ZERO),
        Vec3Fx::new(Fx::ZERO, Fx::ONE.neg(), Fx::ZERO),
        Fx::from_int(10),
    )
    .unwrap();
    let hit = ray_triangle(down, tri, Vec3Fx::Y).expect("ray hits triangle");
    assert_eq!(hit.toi, Fx::from_int(3));
    assert_eq!(hit.normal, Vec3Fx::Y);
    let _ = Geom3dError::EmptyMesh;
}
