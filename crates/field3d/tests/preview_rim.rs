//! Along the rim of a dig, where the ground and the hole meet in one cell, a preview is not under the ground.

use field3d::{CellSize3, Field3, FieldDef3, FieldEdit3, Shape3};
use fixed::{Fx, Vec3Fx, WorldPos3};

#[test]
fn no_point_of_a_hole_is_less_than_a_cell_deep_but_not_on_the_ground() {
    let m = Fx::from_int;
    let ground = Field3::new(FieldDef3 {
        cell: CellSize3::Quarter,
        samples: [64, 32, 64],
        origin: WorldPos3::from_units(m(-8), m(-4), m(-8)),
        base: Shape3::ground(Fx::ratio(1, 9)),
        edited_chunks: 500,
    })
    .unwrap();
    let hole = Shape3::ball(m(2)).at(Vec3Fx::new(Fx::ratio(1, 7), m(1), Fx::ratio(2, 7)));
    let preview = ground.preview(&FieldEdit3::carve(hole)).unwrap();
    // The surface of the ground is in the cells from 0 to 1/4.
    let near = preview.points.iter().filter(|p| p.y >= Fx::ZERO);
    let depths: Vec<_> = near.map(|p| ground.distance(*p).abs()).collect();
    assert!(depths.len() > 100);
    assert!(depths.iter().all(|d| *d < Fx::ratio(1, 200)), "{depths:?}");
}
