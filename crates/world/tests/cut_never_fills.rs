//! SA-16b (shapes and maps contract, fixed rule 8): a cut never adds material. A wedge whose apex
//! meets a hole's corner would make repair drop the hole as an orphan and fill it in, so the cut
//! is refused with `CutDegenerate` and the layer is unchanged.

use fixed::{Fx, Vec2Fx, WorldPos};
use world::shapes::*;

fn w(x: i32, y: i32) -> WorldPos {
    WorldPos::from_units(Fx::from_int(x), Fx::from_int(y))
}

fn v(x: i32, y: i32) -> Vec2Fx {
    Vec2Fx::new(Fx::from_int(x), Fx::from_int(y))
}

#[test]
fn cut_refuses_to_fill_a_hole() {
    let ring = |points: &[(i32, i32)]| points.iter().map(|&(x, y)| w(x, y)).collect();
    let geometry = WorldGeometry::Filled {
        outer: ring(&[(0, 0), (10, 0), (10, 10), (0, 10)]),
        holes: vec![ring(&[(4, 4), (4, 6), (6, 6), (6, 4)])],
    };
    let holed = Shape::from_world(ShapeClass(1), ShapeFlags::SOLID, 0, geometry).unwrap();
    let mut layer = ShapeLayer::new();
    let (id, _) = layer.insert(holed).unwrap();
    let before = layer.clone();
    let wedge = Cutter::Convex(vec![v(-12, -1), v(6, -1), v(4, 4), v(-12, 4)]);
    assert_eq!(
        layer.cut(&wedge, w(0, 0), &ShapeFilter::ALL, 0),
        Err(ShapeError::CutDegenerate(id))
    );
    assert_eq!(layer, before);
    assert_eq!(layer.revision(), before.revision());
}
