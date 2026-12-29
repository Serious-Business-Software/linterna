//! Bodies and ground are in one picture, also when the physics world is measured from a place of its own.

mod on_ground;

use field3d::{FieldEdit3, Shape3};
use fixed::{QuatFx, WorldPos3};
use on_ground::*;
use physics3d::{BodyKind3d, FixedPhysics3d, Physics3dConfig, Pose3};

#[test]
fn a_crate_is_where_its_ground_is() {
    let far = WorldPos3::ORIGIN.offset(at(100_000, 20_000, 0));
    let mut w = FixedPhysics3d::new(Physics3dConfig::standard(60, far));
    let mut soil = flat();
    let dig = FieldEdit3::carve(Shape3::ball(m(1)).at(at(4000, 0, 0)));
    soil.edit(&dig).unwrap();
    w.add_field(soil, mm(600)).unwrap();
    let pose = Pose3 {
        position: WorldPos3::ORIGIN.offset(at(40, 500, 0)),
        rotation: QuatFx::IDENTITY,
    };
    body(&mut w, BodyKind3d::Static, cube(500), pose);
    body(&mut w, BodyKind3d::Static, block(), pose);
    let mut list = game::d3::SpatialWorld3d::new();
    w.describe_spatial(&mut list);
    assert_eq!(list.bodies.len(), 2);
    for shown in &list.bodies {
        near(shown.shape.bounds().center(), at(40, 500, 0), 2);
    }
}

/// A shape that the picture has as its box alone.
fn block() -> geom3d::Convex3 {
    let corner = |i: i32| {
        let side = |bit: i32| if i >> bit & 1 == 0 { -500 } else { 500 };
        at(side(0), side(1), side(2))
    };
    geom3d::Convex3::Hull {
        points: (0..8).map(corner).collect(),
    }
}
