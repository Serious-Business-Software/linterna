use fixed::{Fx, Vec2Fx};
use nav::NavMesh;

fn p(x: i32, y: i32) -> Vec2Fx {
    Vec2Fx::new(Fx::from_int(x), Fx::from_int(y))
}

#[test]
fn a_convex_square_merges_into_one_polygon() {
    let mesh = NavMesh::from_polygons(&[p(0, 0), p(8, 0), p(8, 8), p(0, 8)], &[]).unwrap();
    assert_eq!(mesh.polygon_count(), 1);
    assert_eq!(mesh.polygons[0].vertices.len(), 4);
    assert!(mesh.polygons[0].neighbors.iter().all(|n| n.is_none()));
    assert!(mesh.portals.is_empty());
}

#[test]
fn an_l_shape_becomes_two_convex_polygons_with_a_portal() {
    let outer = [p(0, 0), p(8, 0), p(8, 3), p(3, 3), p(3, 8), p(0, 8)];
    let mesh = NavMesh::from_polygons(&outer, &[]).unwrap();
    assert_eq!(mesh.polygon_count(), 2);
    assert_eq!(mesh.portals.len(), 1);
    let portal = mesh.portals[0];
    assert_eq!(portal.from_polygon, 0);
    assert_eq!(portal.to_polygon, 1);
    let edge = mesh.polygons[portal.from_polygon as usize]
        .neighbors
        .iter()
        .position(|n| *n == Some(portal.to_polygon))
        .unwrap();
    assert_eq!(
        mesh.neighbor(portal.from_polygon, edge as u32),
        Some(portal.to_polygon)
    );
    let unit = 65536i128 * 65536;
    assert_eq!(mesh.polygon_areas2().iter().sum::<i128>(), 78 * unit);
}

#[test]
fn every_polygon_is_convex_and_counterclockwise() {
    let outer = [
        p(0, 0),
        p(12, 0),
        p(12, 9),
        p(7, 9),
        p(7, 5),
        p(3, 5),
        p(3, 9),
        p(0, 9),
    ];
    let mesh = NavMesh::from_polygons(&outer, &[]).unwrap();
    assert!(mesh.polygon_count() >= 2);
    for (index, polygon) in mesh.polygons.iter().enumerate() {
        assert!(mesh.polygon_areas2()[index] > 0);
        for edge in 0..polygon.vertices.len() {
            let a = mesh.vertices[polygon.vertices[edge] as usize];
            let b = mesh.vertices[polygon.vertices[(edge + 1) % polygon.vertices.len()] as usize];
            let c = mesh.vertices[polygon.vertices[(edge + 2) % polygon.vertices.len()] as usize];
            let cross = (i128::from(b.x.raw()) - i128::from(a.x.raw()))
                * (i128::from(c.y.raw()) - i128::from(a.y.raw()))
                - (i128::from(b.y.raw()) - i128::from(a.y.raw()))
                    * (i128::from(c.x.raw()) - i128::from(a.x.raw()));
            assert!(cross > 0);
        }
    }
}

#[test]
fn mesh_with_a_hole_still_has_matching_portals() {
    let outer = [p(0, 0), p(12, 0), p(12, 12), p(0, 12)];
    let hole = vec![p(4, 4), p(8, 4), p(8, 8), p(4, 8)];
    let mesh = NavMesh::from_polygons(&outer, &[hole]).unwrap();
    assert!(mesh.polygon_count() >= 4);
    assert!(!mesh.portals.is_empty());
    for portal in &mesh.portals {
        assert!(portal.from_polygon < portal.to_polygon);
        assert!(
            mesh.polygons[portal.from_polygon as usize]
                .neighbors
                .contains(&Some(portal.to_polygon))
        );
        assert!(
            mesh.polygons[portal.to_polygon as usize]
                .neighbors
                .contains(&Some(portal.from_polygon))
        );
    }
}
