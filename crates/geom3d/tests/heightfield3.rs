use fixed::{Fx, QuatFx, Ray3, Vec3Fx};
use geom3d::{Convex3, Geom3dError, HeightField3};

#[test]
fn heightfield3_raycast_and_sphere_contact_match_cell_elevation() {
    let hf = HeightField3::new(3, 3, Fx::from_int(2), vec![Fx::ONE; 9]).unwrap();
    let ray = Ray3::new(
        Vec3Fx::new(Fx::from_int(2), Fx::from_int(5), Fx::from_int(-2)),
        Vec3Fx::new(Fx::ZERO, Fx::ONE.neg(), Fx::ZERO),
        Fx::from_int(10),
    )
    .unwrap();
    let hit = hf.raycast(ray).expect("vertical ray hits flat heightfield");
    assert_eq!(hit.toi, Fx::from_int(4));
    assert_eq!(hit.normal, Vec3Fx::Y);

    // Angled DDA traversal across cells hits elevated ridge in far cell.
    let mut ridge_h = vec![Fx::ZERO; 9];
    ridge_h[2 * 3 + 2] = Fx::from_int(3);
    ridge_h[2 * 3 + 1] = Fx::from_int(3);
    ridge_h[3 + 2] = Fx::from_int(3);
    let ridge = HeightField3::new(3, 3, Fx::from_int(2), ridge_h).unwrap();
    let angled = Ray3::new(
        Vec3Fx::new(Fx::ratio(1, 2), Fx::from_int(1), Fx::ratio(-1, 2)),
        Vec3Fx::new(Fx::ONE, Fx::ZERO, Fx::ONE.neg()),
        Fx::from_int(10),
    )
    .unwrap();
    let rhit = ridge.raycast(angled).expect("angled ray hits raised cell");
    assert!(rhit.toi > Fx::ONE && rhit.toi < Fx::from_int(5));

    // Sphere resting across shared internal diagonal seam reports +Y normal and exact depth.
    let sphere = Convex3::Sphere {
        radius: Fx::ratio(1, 2),
    };
    let mut contacts = Vec::new();
    hf.contacts_convex(
        &sphere,
        Vec3Fx::new(Fx::from_int(2), Fx::ratio(5, 4), Fx::from_int(-2)),
        QuatFx::IDENTITY,
        &mut contacts,
    );
    assert!(!contacts.is_empty());
    for c in contacts {
        assert_eq!(c.normal, Vec3Fx::Y);
        assert_eq!(c.depth, Fx::ratio(1, 4));
    }

    assert_eq!(
        HeightField3::new(1, 3, Fx::ONE, vec![Fx::ZERO; 3]).unwrap_err(),
        Geom3dError::InvalidGrid
    );
    assert_eq!(
        HeightField3::new(3, 3, Fx::ZERO, vec![Fx::ZERO; 9]).unwrap_err(),
        Geom3dError::InvalidGrid
    );
}
