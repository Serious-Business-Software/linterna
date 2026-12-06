use fixed::Fx;
use nav::triangulate::triangulate;
use nav::{NavError, point_in_polygon, polygon_area2};

fn p(x: i32, y: i32) -> fixed::Vec2Fx {
    fixed::Vec2Fx::new(Fx::from_int(x), Fx::from_int(y))
}

fn check(outer: &[fixed::Vec2Fx], holes: &[Vec<fixed::Vec2Fx>]) {
    let mesh = triangulate(outer, holes).unwrap();
    let mut total: i128 = 0;
    for triangle in &mesh.triangles {
        let a = mesh.vertices[triangle[0] as usize];
        let b = mesh.vertices[triangle[1] as usize];
        let c = mesh.vertices[triangle[2] as usize];
        let area2 = (i128::from(b.x.raw()) - i128::from(a.x.raw()))
            * (i128::from(c.y.raw()) - i128::from(a.y.raw()))
            - (i128::from(b.y.raw()) - i128::from(a.y.raw()))
                * (i128::from(c.x.raw()) - i128::from(a.x.raw()));
        assert!(area2 > 0);
        total += area2;
        let centroid = fixed::Vec2Fx::new(
            Fx(((i64::from(a.x.raw()) + i64::from(b.x.raw()) + i64::from(c.x.raw())) / 3) as i32),
            Fx(((i64::from(a.y.raw()) + i64::from(b.y.raw()) + i64::from(c.y.raw())) / 3) as i32),
        );
        assert!(point_in_polygon(outer, centroid));
        for hole in holes {
            assert!(!point_in_polygon(hole, centroid));
        }
    }
    let expected =
        polygon_area2(outer).abs() - holes.iter().map(|h| polygon_area2(h).abs()).sum::<i128>();
    assert_eq!(total, expected);
}

#[test]
fn a_square_with_one_hole_keeps_its_area() {
    let outer = [p(0, 0), p(10, 0), p(10, 10), p(0, 10)];
    let holes = vec![vec![p(3, 3), p(7, 3), p(7, 7), p(3, 7)]];
    check(&outer, &holes);
}

#[test]
fn a_square_with_two_holes_keeps_its_area() {
    let outer = [p(0, 0), p(12, 0), p(12, 10), p(0, 10)];
    let holes = vec![
        vec![p(2, 2), p(4, 2), p(4, 4), p(2, 4)],
        vec![p(7, 5), p(10, 5), p(10, 8), p(7, 8)],
    ];
    check(&outer, &holes);
}

#[test]
fn an_uneven_hole_in_a_concave_loop_is_bridged() {
    let outer = [p(0, 0), p(12, 0), p(12, 4), p(6, 4), p(6, 12), p(0, 12)];
    let holes = vec![vec![p(2, 2), p(4, 2), p(4, 8), p(2, 8)]];
    check(&outer, &holes);
}

#[test]
fn clockwise_holes_are_normalized() {
    let outer = [p(0, 0), p(10, 0), p(10, 10), p(0, 10)];
    let holes = vec![vec![p(3, 3), p(3, 7), p(7, 7), p(7, 3)]];
    check(&outer, &holes);
}

#[test]
fn overlapping_holes_are_rejected() {
    let outer = [p(0, 0), p(12, 0), p(12, 12), p(0, 12)];
    let holes = vec![
        vec![p(2, 2), p(7, 2), p(7, 7), p(2, 7)],
        vec![p(5, 5), p(9, 5), p(9, 9), p(5, 9)],
    ];
    assert_eq!(triangulate(&outer, &holes), Err(NavError::SelfIntersecting));
}
