use fixed::{Fx, QuatFx, Ray3, Vec3Fx};
use geom3d::{Convex3, Geom3dError, HeightField3};

#[test]
fn positive_z_heightfield_uses_the_drawn_triangle_diagonal() {
    // A nonplanar first cell exposes both the row order and the diagonal.
    let grid =
        HeightField3::new_positive_z(2, 3, Fx::ONE, [0, 0, 0, 4, 1, 4].map(Fx::from_int).to_vec())
            .unwrap();
    assert_eq!(grid.bounds().min, Vec3Fx::ZERO);
    assert_eq!(
        grid.bounds().max,
        Vec3Fx::new(Fx::ONE, Fx::from_int(4), Fx::from_int(2))
    );

    for (x, z) in [(3, 1), (1, 3)] {
        let ray = Ray3::new(
            Vec3Fx::new(Fx::ratio(x, 4), Fx::from_int(5), Fx::ratio(z, 4)),
            Vec3Fx::Y.neg(),
            Fx::from_int(10),
        )
        .unwrap();
        let hit = grid.raycast(ray).expect("hit the drawn cell");
        assert_eq!(hit.toi, Fx::from_int(4));
        assert!(hit.normal.y > Fx::ZERO);
    }
}

#[test]
fn positive_z_heightfield_checks_contacts_in_later_rows() {
    let grid = HeightField3::new_positive_z(2, 3, Fx::ONE, vec![Fx::ONE; 6]).unwrap();
    let mut contacts = Vec::new();
    grid.contacts_convex(
        &Convex3::Sphere {
            radius: Fx::ratio(1, 2),
        },
        Vec3Fx::new(Fx::ratio(1, 2), Fx::ratio(5, 4), Fx::ratio(3, 2)),
        QuatFx::IDENTITY,
        &mut contacts,
    );
    assert!(!contacts.is_empty());
    assert!(
        contacts
            .iter()
            .all(|c| c.normal == Vec3Fx::Y && c.depth == Fx::ratio(1, 4))
    );
}

#[test]
fn positive_z_heightfield_rejects_unrepresentable_extents() {
    assert_eq!(
        HeightField3::new_positive_z(2, 3, Fx(i32::MAX), vec![Fx::ZERO; 6]),
        Err(Geom3dError::InvalidGrid)
    );
}

#[test]
fn positive_z_heightfield_ray_walks_rows_from_either_end() {
    let heights = [0, 0, 1, 0, 0]
        .into_iter()
        .flat_map(|y| [Fx::from_int(y); 2])
        .collect();
    let grid = HeightField3::new_positive_z(2, 5, Fx::ONE, heights).unwrap();
    for (z, dir) in [(-1, Fx::ONE), (5, Fx::ONE.neg())] {
        let ray = Ray3::new(
            Vec3Fx::new(Fx::ratio(1, 2), Fx::ratio(1, 2), Fx::from_int(z)),
            Vec3Fx::new(Fx::ZERO, Fx::ZERO, dir),
            Fx::from_int(6),
        )
        .unwrap();
        let hit = grid
            .raycast(ray)
            .expect("hit the ridge after crossing a flat row");
        assert_eq!(hit.toi, Fx::ratio(5, 2));
        assert!(hit.normal.z.mul_sat(dir) < Fx::ZERO);
    }
}
