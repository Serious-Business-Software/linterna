//! A shape made into a mesh becomes numbers that can be drawn: hard edges, and the color of each material.

use fixed::{Fx, Vec3Fx};
use game::Color;
use game::d3::{CellSize3, Edges3, FieldLook3d, GeneratedMesh3d, MeshData3d, Shape3};

fn block() -> Shape3 {
    Shape3::block(Vec3Fx::ONE, Fx::ZERO)
}

fn data(shape: &Shape3, edges: Edges3) -> MeshData3d {
    let mesh = shape.to_mesh(CellSize3::Quarter, edges).unwrap();
    let look = FieldLook3d::colors(&[Color::Red, Color::Blue]);
    let data = MeshData3d::from_shape(&mesh, &look);
    assert_eq!(data.indices.len(), 3 * mesh.triangles.len());
    // Every corner of every triangle is where it was, and faces the way it did.
    for (i, &index) in data.indices.iter().enumerate() {
        let (triangle, corner) = (i / 3, i % 3);
        let point = mesh.triangles[triangle][corner] as usize;
        assert_eq!(data.positions[index as usize], mesh.points[point]);
        assert_eq!(data.normals[index as usize], mesh.normals[triangle][corner]);
    }
    data
}

#[test]
fn a_sharp_edge_has_a_position_for_each_side() {
    let sharp = data(&block(), Edges3::Sharp);
    let at_corner = |p: &&Vec3Fx| {
        let near = |a: Fx| (a.abs() - Fx::ONE).abs() < Fx::ratio(1, 64);
        near(p.x) && near(p.y) && near(p.z)
    };
    let corners = sharp.positions.iter().filter(at_corner).count();
    assert_eq!(corners, 24, "eight corners with three sides each");

    // Round, each place is there once.
    let round = data(&block(), Edges3::Round);
    let mut places = round.positions.clone();
    places.sort_by_key(|p| (p.x, p.y, p.z));
    places.dedup();
    assert_eq!(places.len(), round.positions.len());
}

#[test]
fn each_material_has_its_color_and_the_mesh_can_be_drawn() {
    let half = |x: i32, material| {
        let at = Vec3Fx::new(Fx::from_int(x), Fx::ZERO, Fx::ZERO);
        block().at(at).made_of(material)
    };
    let both = half(-3, 0).union(half(3, 1), Fx::ZERO);
    let data = data(&both, Edges3::Sharp);
    for (p, &color) in data.positions.iter().zip(&data.colors) {
        let wanted = if p.x < Fx::ZERO {
            Color::Red
        } else {
            Color::Blue
        };
        assert_eq!(color, wanted.rgba());
    }
    let mesh = GeneratedMesh3d::new(data).unwrap();
    let [low, high] = mesh.bounds().unwrap();
    assert!((high.x - low.x - Fx::from_int(8)).abs() < Fx::ratio(1, 32));
}
