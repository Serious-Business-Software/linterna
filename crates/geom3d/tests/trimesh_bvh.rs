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

#[test]
fn layered_rays_choose_the_nearest_face_from_either_side() {
    let mut vertices = vec![];
    let mut triangles = vec![];
    for i in 0..128 {
        let p = |x, y| Vec3Fx::new(Fx::from_int(x), Fx::from_int(y), Fx::from_int(i));
        vertices.extend([p(-1, -1), p(1, -1), p(0, 1)]);
        let k = i as u32 * 3;
        triangles.push([k, k + 1, k + 2]);
    }
    let m = TriMesh3::build(vertices, triangles).unwrap();
    for (z, dir, id) in [(-1, 1, 0), (128, -1, 127), (63, 1, 63), (63, -1, 63)] {
        let axis = |a| Vec3Fx::new(Fx::ZERO, Fx::ZERO, Fx::from_int(a));
        let ray = Ray3::new(axis(z), axis(dir), Fx::from_int(130)).unwrap();
        let (found, hit) = m.raycast(ray).unwrap();
        assert_eq!(found, id);
        assert_eq!(hit.point, axis(id as i32));
    }
}

#[test]
fn equal_time_hits_keep_left_first_priority_even_when_right_box_is_nearer() {
    let mut vertices = vec![];
    let mut triangles = vec![];
    for (i, z) in [-6, -5, -4, 0, 0, 4, 5, 6].into_iter().enumerate() {
        let p = |x, y, z| Vec3Fx::new(Fx::from_int(x), Fx::from_int(y), Fx::from_int(z));
        let tilt = i32::from(i == 4);
        vertices.extend([p(-1, -1, z - tilt), p(1, -1, z - tilt), p(0, 1, z + tilt)]);
        let k = i as u32 * 3;
        triangles.push([k, k + 1, k + 2]);
    }
    let mesh = TriMesh3::build(vertices, triangles).unwrap();
    let ray = Ray3::new(
        Vec3Fx::Z.scale(Fx::from_int(2)),
        Vec3Fx::Z.scale(Fx::from_int(-1)),
        Fx::from_int(10),
    )
    .unwrap();
    assert_eq!(mesh.raycast(ray).unwrap().0, 3);
}
