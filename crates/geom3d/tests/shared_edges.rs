use fixed::{Fx, QuatFx, Vec3Fx};
use geom3d::{Convex3, TriMesh3, sphere_vs_triangle};
#[test]
fn nonmanifold_edge_smooths_only_compatible_faces() {
    let v = |x, y| Vec3Fx::new(Fx::from_int(x), Fx::from_int(y), Fx::ZERO);
    let mesh = TriMesh3::build(
        vec![v(0, 0), v(1, 0), v(0, 1), v(0, -1), v(1, -1)],
        vec![[0, 1, 2], [3, 1, 0], [1, 4, 0]],
    )
    .unwrap();
    for (y, z) in [(-1, 1), (1, 1), (1, -1)] {
        let pos = Vec3Fx::new(Fx::ratio(1, 2), Fx::ratio(y, 8), Fx::ratio(z, 8));
        let mut contacts = Vec::new();
        mesh.contacts_convex(
            &Convex3::Sphere { radius: Fx::ONE },
            pos,
            QuatFx::IDENTITY,
            &mut contacts,
        );
        let flags = [
            [true, false, false],
            [false, true, false],
            [false, false, false],
        ];
        let expected = mesh
            .triangles()
            .iter()
            .enumerate()
            .map(|(i, t)| {
                let normal = Vec3Fx::new(
                    Fx::ZERO,
                    Fx::ZERO,
                    Fx::from_int(if i == 2 { -1 } else { 1 }),
                );
                sphere_vs_triangle(
                    pos,
                    Fx::ONE,
                    t.map(|j| mesh.vertices()[j as usize]),
                    normal,
                    flags[i],
                )
                .unwrap()
            })
            .collect::<Vec<_>>();
        assert_eq!(contacts, expected);
    }
}
