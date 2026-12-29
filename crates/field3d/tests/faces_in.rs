//! `faces_in` finds what `triangles_in` finds, in the same order, and leaves the shared sides out.

use field3d::{CellSize3, Field3, FieldDef3, FieldTri3, Shape3};
use fixed::{Aabb3, Fx, Rng, Vec3Fx, WorldPos3};

#[test]
fn it_finds_the_same_triangles() {
    let m = Fx::from_int;
    let field = Field3::new(FieldDef3 {
        cell: CellSize3::Quarter,
        samples: [64, 64, 64],
        origin: WorldPos3::from_units(m(-8), m(-8), m(-8)),
        base: Shape3::ground(Fx::ZERO).union(Shape3::ball(m(4)), m(1)),
        edited_chunks: 0,
    })
    .unwrap();
    let (mut r, mut found) = (Rng::new(4), 0);
    for _ in 0..50 {
        let mut at = |most: i32| Fx(r.range(-(most << 16), most << 16));
        let center = Vec3Fx::new(at(8), at(4), at(8));
        let half = Vec3Fx::new(at(4).abs(), at(4).abs(), at(4).abs());
        let bounds = Aabb3::from_center_half_extents(center, half);
        let (mut all, mut faces) = (Vec::<FieldTri3>::new(), Vec::new());
        field.triangles_in(bounds, &mut all);
        field.faces_in(bounds, &mut faces);
        all.iter_mut().for_each(|t| t.shared = [false; 3]);
        assert!(faces == all, "{bounds:?}");
        found += all.len();
    }
    assert!(found > 5_000, "{found}");
}
