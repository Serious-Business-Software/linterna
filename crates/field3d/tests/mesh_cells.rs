//! How large a mesh of a shape would be, and which shapes cannot be one.

use field3d::{CellSize3, Shape3, ShapeError3};
use fixed::{Fx, Vec3Fx};

fn v(x: i32, y: i32, z: i32) -> Vec3Fx {
    let [x, y, z] = [x, y, z].map(Fx::from_int);
    Vec3Fx::new(x, y, z)
}

#[test]
fn a_shape_knows_how_many_cells_its_mesh_takes() {
    let block = Shape3::block(v(1, 2, 3), Fx::ZERO).at(v(-9, 4, 70));
    // One more on each side, and one for a side that lies on the last cell's end.
    assert_eq!(block.mesh_cells(CellSize3::One), Ok([5, 7, 9]));
    assert_eq!(block.mesh_cells(CellSize3::Quarter), Ok([11, 19, 27]));
}

#[test]
fn shapes_that_cannot_be_a_mesh_say_why() {
    let cells = |s: Shape3| s.mesh_cells(CellSize3::One);
    let ground = Shape3::ground(Fx::ZERO);
    assert_eq!(cells(ground.clone()), Err(ShapeError3::Endless));
    assert_eq!(
        cells(ground.intersect(Shape3::ball(Fx::ONE), Fx::ZERO)),
        Ok([5; 3])
    );
    let far = Shape3::ball(Fx::ONE).at(v(0, -16_384, 0));
    assert_eq!(cells(far), Err(ShapeError3::TooFar));
    let long = Shape3::block(v(200, 1, 1), Fx::ZERO);
    let refused = cells(long).unwrap_err();
    assert_eq!(refused, ShapeError3::TooLarge([403, 5, 5]));
    assert!(
        refused
            .to_string()
            .contains("[403, 5, 5] cells, at most 256")
    );
}
