//! Which crossing a path takes between two polygons that share several, in any order and direction.

use fixed::{Fx, Vec2Fx};
use nav::{NavLimits, NavMesh, NavPolygon, Portal};

fn p(x: i32, y: i32) -> Vec2Fx {
    Vec2Fx::new(Fx::from_int(x), Fx::from_int(y))
}

/// Three rooms in a row, numbered 1, 2, 0 from the left, joined by the crossings given as (from room, to room, x, first
/// y, second y).
fn rooms(crossings: &[(u32, u32, i32, i32, i32)]) -> NavMesh {
    let mut vertices = Vec::new();
    let mut polygons = Vec::new();
    for (left, neighbors) in [
        (20, vec![None, None, None, Some(2)]),
        (0, vec![None, Some(2), None, None]),
        (10, vec![None, Some(0), None, Some(1)]),
    ] {
        let first = vertices.len() as u32;
        vertices.extend([p(left, 0), p(left + 10, 0), p(left + 10, 10), p(left, 10)]);
        polygons.push(NavPolygon {
            vertices: (first..first + 4).collect(),
            neighbors,
        });
    }
    let mut portals = Vec::new();
    for &(from_polygon, to_polygon, x, a, b) in crossings {
        let from = vertices.len() as u32;
        vertices.extend([p(x, a), p(x, b)]);
        portals.push(Portal {
            from_polygon,
            to_polygon,
            from,
            to: from + 1,
        });
    }
    NavMesh {
        vertices,
        polygons,
        portals,
    }
}

fn path(mesh: &NavMesh, start: Vec2Fx, goal: Vec2Fx) -> Vec<Vec2Fx> {
    let found = mesh.find_path(start, goal, NavLimits { max_nodes: 16 });
    found.unwrap().points
}

#[test]
fn the_first_of_the_longest_crossings_is_taken_in_both_directions() {
    // The crossings of the second step come first, and each step has a shorter one and a later one as long.
    let mesh = rooms(&[
        (0, 2, 20, 2, 0),
        (0, 2, 20, 9, 4),
        (0, 1, 20, 10, 0),
        (1, 2, 10, 0, 2),
        (0, 2, 20, 5, 0),
        (1, 2, 10, 4, 9),
        (1, 2, 10, 0, 5),
    ]);
    let mut expected = vec![p(5, 1), p(10, 4), p(20, 4), p(25, 1)];
    assert_eq!(path(&mesh, p(5, 1), p(25, 1)), expected);
    expected.reverse();
    assert_eq!(path(&mesh, p(25, 1), p(5, 1)), expected);
}

#[test]
fn a_step_without_a_crossing_heads_for_the_end() {
    let mesh = rooms(&[(1, 2, 10, 4, 9)]);
    let expected = vec![p(5, 1), p(10, 4), p(25, 1)];
    assert_eq!(path(&mesh, p(5, 1), p(25, 1)), expected);
}

#[test]
fn repeated_indexed_crossings_match_scans_including_ties_and_missing_edges() {
    for second in [true, false] {
        let mut crossings = vec![(2, 1, 10, 9, 4), (1, 2, 10, 0, 5), (1, 2, 10, 0, 1)];
        if second {
            crossings.push((0, 2, 20, 9, 4));
        }
        crossings.extend([(0, 1, 20, 10, 0); 40]);
        let mesh = rooms(&crossings);
        let mut q = mesh.queries();
        for (a, b) in [(5, 25), (25, 5), (5, 15), (5, 5)] {
            for max_nodes in 1..=3 {
                let limits = NavLimits { max_nodes };
                assert_eq!(
                    q.find_path(p(a, 1), p(b, 1), limits),
                    mesh.find_path(p(a, 1), p(b, 1), limits)
                );
            }
        }
    }
}
