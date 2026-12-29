//! Where a shape passes through samples, the points of cells side by side fall on one place. They have one normal and one
//! material there, whichever cell and whichever block they come from, so that light and colors have no hard line.

use field3d::{CellSize3, Field3, FieldDef3, FieldEdit3, Shape3};
use fixed::{Fx, Vec3Fx, WorldPos3};
use std::collections::BTreeMap;

fn m(v: i32) -> Fx {
    Fx::from_int(v)
}

/// Ground with ore in it and a level tunnel 2.5 metres wide that passes exactly through samples.
fn tunnel(cell: CellSize3) -> Field3 {
    let ore = Shape3::ball(m(3)).at(Vec3Fx::new(m(1), m(2), m(0)));
    let mut field = Field3::new(FieldDef3 {
        cell,
        samples: [96, 96, 96],
        origin: WorldPos3::from_units(m(-6), m(-4), m(-6)),
        base: Shape3::ground(m(6)).inlay(ore.made_of(1)),
        edited_chunks: 200,
    })
    .unwrap();
    let end = |z: i32| Vec3Fx::new(Fx::ZERO, Fx::ratio(5, 2), m(z));
    let hole = Shape3::capsule(end(-4), end(4), Fx::ratio(5, 4));
    field.edit(&FieldEdit3::carve(hole)).unwrap();
    field
}

type Point = (Vec3Fx, Vec3Fx, u8);

fn points(field: &Field3) -> Vec<Point> {
    let [nx, ny, nz] = field.blocks();
    (0..nx * ny * nz)
        .flat_map(|i| {
            let block = [i % nx, i / nx % ny, i / nx / ny];
            let (corner, surface) = (field.block_corner(block), field.surface(block));
            let made = surface.normals.into_iter().zip(surface.materials);
            let points = surface.points.into_iter().zip(made);
            points.map(move |(p, (normal, material))| (corner.add(p), normal, material))
        })
        .collect()
}

#[test]
fn points_that_fall_together_are_the_same() {
    for cell in [CellSize3::Eighth, CellSize3::Quarter] {
        let mut places: BTreeMap<[i32; 3], Vec<(Vec3Fx, u8)>> = BTreeMap::new();
        for (p, normal, material) in points(&tunnel(cell)) {
            let place = places.entry([p.x.0, p.y.0, p.z.0]).or_default();
            place.push((normal, material));
        }
        let together = places.values().filter(|all| all.len() > 1).count();
        assert!(together > 100, "{together} places with more than one point");
        let apart = places
            .values()
            .filter(|all| all.iter().any(|one| *one != all[0]))
            .count();
        assert_eq!(apart, 0, "{cell:?}: places with two normals or materials");
    }
}
