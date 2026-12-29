//! Which side a triangle faces.

use fixed::{Fx, Vec3Fx};
use geom3d::{HeightField3, triangle_normal};

fn v(x: i32, y: i32, z: i32) -> Vec3Fx {
    Vec3Fx::new(Fx(x), Fx(y), Fx(z))
}

#[test]
fn a_triangle_faces_the_side_from_which_it_goes_round_counterclockwise() {
    let one = 1 << 16;
    let (a, b, c) = (v(0, 0, 0), v(0, 0, one), v(one, 0, 0));
    assert_eq!(triangle_normal([a, b, c]), Some(Vec3Fx::Y));
    assert_eq!(triangle_normal([a, c, b]), Some(Vec3Fx::Y.neg()));
    // Tiny and huge ones alike.
    assert_eq!(
        triangle_normal([a, v(0, 0, 1), v(1, 0, 0)]),
        Some(Vec3Fx::Y)
    );
    let far = i32::MAX;
    assert_eq!(
        triangle_normal([v(-far, 0, 0), v(0, 0, far), v(far, 0, 0)]),
        Some(Vec3Fx::Y)
    );
}

#[test]
fn a_triangle_without_an_area_faces_nowhere() {
    let p = v(5, 6, 7);
    assert_eq!(triangle_normal([p, p, p]), None);
    assert_eq!(triangle_normal([v(0, 0, 0), v(1, 1, 1), v(3, 3, 3)]), None);
}

#[test]
fn a_height_field_answers_with_the_same_normal() {
    let heights = [0, 1, 2, 1].map(|h| Fx::ratio(h, 2)).to_vec();
    let grid = HeightField3::new(2, 2, Fx::ONE, heights).unwrap();
    let down = Vec3Fx::Y.neg();
    let from = Vec3Fx::new(Fx::ratio(3, 4), Fx::from_int(5), Fx::ratio(-1, 4));
    let ray = fixed::Ray3::new(from, down, Fx::from_int(9)).unwrap();
    let hit = grid.raycast(ray).unwrap();
    let (half, one) = (1 << 15, 1 << 16);
    let tri = [v(0, 0, 0), v(one, half, 0), v(one, half, -one)];
    assert_eq!(Some(hit.normal), triangle_normal(tri));
}
