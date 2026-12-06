use fixed::{Fx, Vec2Fx};
use nav::NavMesh;

fn p(x: i32, y: i32) -> Vec2Fx {
    Vec2Fx::new(Fx::from_int(x), Fx::from_int(y))
}

fn distance_to_rect(point: Vec2Fx, min: Vec2Fx, max: Vec2Fx) -> i64 {
    let dx = if point.x.raw() < min.x.raw() {
        i64::from(min.x.raw()) - i64::from(point.x.raw())
    } else if point.x.raw() > max.x.raw() {
        i64::from(point.x.raw()) - i64::from(max.x.raw())
    } else {
        0
    };
    let dy = if point.y.raw() < min.y.raw() {
        i64::from(min.y.raw()) - i64::from(point.y.raw())
    } else if point.y.raw() > max.y.raw() {
        i64::from(point.y.raw()) - i64::from(max.y.raw())
    } else {
        0
    };
    (dx * dx + dy * dy).isqrt()
}

#[test]
fn a_hole_expands_by_the_agent_radius() {
    let outer = [p(0, 0), p(20, 0), p(20, 20), p(0, 20)];
    let hole = vec![p(6, 6), p(14, 6), p(14, 14), p(6, 14)];
    let mesh =
        NavMesh::from_polygons_with_radius(&outer, std::slice::from_ref(&hole), Fx::from_int(2))
            .unwrap();
    let radius = Fx::from_int(2).raw() as i64;
    let (min, max) = (p(6, 6), p(14, 14));
    for vertex in &mesh.vertices {
        let distance = distance_to_rect(*vertex, min, max);
        assert!(
            distance >= radius,
            "vertex {vertex:?} is too close to the hole"
        );
    }
}

#[test]
fn the_outer_boundary_shrinks_by_the_agent_radius() {
    let outer = [p(0, 0), p(20, 0), p(20, 20), p(0, 20)];
    let mesh = NavMesh::from_polygons_with_radius(&outer, &[], Fx::from_int(3)).unwrap();
    let r = Fx::from_int(3).raw();
    for vertex in &mesh.vertices {
        assert!(vertex.x.raw() >= r);
        assert!(vertex.x.raw() <= Fx::from_int(20).raw() - r);
        assert!(vertex.y.raw() >= r);
        assert!(vertex.y.raw() <= Fx::from_int(20).raw() - r);
    }
    assert_eq!(mesh.polygon_count(), 1);
}

#[test]
fn zero_radius_matches_the_base_mesh() {
    let outer = [p(0, 0), p(10, 0), p(10, 10), p(0, 10)];
    let base = NavMesh::from_polygons(&outer, &[]).unwrap();
    let same = NavMesh::from_polygons_with_radius(&outer, &[], Fx::ZERO).unwrap();
    assert_eq!(base, same);
}

#[test]
fn a_radius_larger_than_the_room_is_rejected() {
    let outer = [p(0, 0), p(10, 0), p(10, 10), p(0, 10)];
    assert_eq!(
        NavMesh::from_polygons_with_radius(&outer, &[], Fx::from_int(6)),
        Err(nav::NavError::RadiusTooLarge)
    );
}

#[test]
fn a_zero_radius_on_a_clockwise_hole_is_normalized() {
    let outer = [p(0, 0), p(10, 0), p(10, 10), p(0, 10)];
    let hole = vec![p(3, 3), p(3, 7), p(7, 7), p(7, 3)];
    let mesh = NavMesh::from_polygons_with_radius(&outer, &[hole], Fx::ZERO).unwrap();
    let unit = 65536i128 * 65536;
    assert_eq!(
        mesh.polygon_areas2().iter().sum::<i128>(),
        (200 - 32) * unit
    );
}
