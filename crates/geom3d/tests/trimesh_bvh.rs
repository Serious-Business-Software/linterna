use fixed::{Affine3, Fx, QuatFx, Ray3, Vec3Fx};
use geom3d::{Convex3, Geom3dError, TriMesh3};

#[test]
fn trimesh3_internal_seam_does_not_snag_sliding_capsule() {
    let floor = TriMesh3::build(
        vec![
            Vec3Fx::new(Fx::from_int(-4), Fx::ZERO, Fx::from_int(-4)),
            Vec3Fx::new(Fx::from_int(4), Fx::ZERO, Fx::from_int(-4)),
            Vec3Fx::new(Fx::from_int(4), Fx::ZERO, Fx::from_int(4)),
            Vec3Fx::new(Fx::from_int(-4), Fx::ZERO, Fx::from_int(4)),
        ],
        vec![[0, 2, 1], [0, 3, 2]],
    )
    .unwrap();
    let cap = Convex3::CapsuleY {
        half_height: Fx::ratio(1, 2),
        radius: Fx::ratio(1, 2),
    };
    let mut contacts = Vec::new();
    floor.contacts_convex(
        &cap,
        Vec3Fx::new(Fx::ZERO, Fx::ratio(95, 100), Fx::ZERO),
        QuatFx::IDENTITY,
        &mut contacts,
    );
    assert!(!contacts.is_empty());
    for c in contacts {
        assert_eq!(c.normal, Vec3Fx::Y);
        assert!(c.depth > Fx::ZERO && c.depth <= Fx::ratio(1, 16));
    }

    // Raycast hits closest triangle across BVH and misses when directed away.
    let down = Ray3::new(
        Vec3Fx::new(Fx::ONE, Fx::from_int(3), Fx::from_int(-1)),
        Vec3Fx::new(Fx::ZERO, Fx::ONE.neg(), Fx::ZERO),
        Fx::from_int(10),
    )
    .unwrap();
    let (tri_id, hit) = floor.raycast(down).expect("ray hits floor");
    assert_eq!(tri_id, 0);
    assert_eq!(hit.toi, Fx::from_int(3));
    assert_eq!(hit.normal, Vec3Fx::Y);

    let up = Ray3::new(
        Vec3Fx::new(Fx::ONE, Fx::from_int(3), Fx::from_int(-1)),
        Vec3Fx::Y,
        Fx::from_int(10),
    )
    .unwrap();
    assert!(floor.raycast(up).is_none());

    // Box contact via general GJK/EPA + internal seam clamp works cleanly too.
    let bx = Convex3::Box3 {
        half_extents: Vec3Fx::splat(Fx::ratio(1, 2)),
    };
    let mut box_contacts = Vec::new();
    floor.contacts_convex(
        &bx,
        Vec3Fx::new(Fx::ZERO, Fx::ratio(9, 20), Fx::ZERO),
        QuatFx::IDENTITY,
        &mut box_contacts,
    );
    assert!(!box_contacts.is_empty());
    assert!(box_contacts.iter().all(|c| c.normal == Vec3Fx::Y));

    // Error paths reject empty, out-of-bounds, and degenerate triangles.
    assert_eq!(
        TriMesh3::build(vec![], vec![]).unwrap_err(),
        Geom3dError::EmptyMesh
    );
    assert_eq!(
        TriMesh3::build(vec![Vec3Fx::ZERO], vec![[0, 1, 0]]).unwrap_err(),
        Geom3dError::IndexOutOfBounds
    );
    assert_eq!(
        TriMesh3::build(
            vec![Vec3Fx::ZERO, Vec3Fx::X, Vec3Fx::X.scale(Fx::from_int(2))],
            vec![[0, 1, 2]]
        )
        .unwrap_err(),
        Geom3dError::DegenerateTriangle
    );
    let _ = Affine3::IDENTITY;
}
