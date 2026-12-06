use fixed::Fx;
use nav::{NavError, point_in_polygon, polygon_area2, triangulate_simple};

fn p(x: i32, y: i32) -> fixed::Vec2Fx {
    fixed::Vec2Fx::new(Fx::from_int(x), Fx::from_int(y))
}

fn check_triangles(outer: &[fixed::Vec2Fx]) {
    let mesh = triangulate_simple(outer).unwrap();
    let mut total: i128 = 0;
    for triangle in &mesh.triangles {
        let a = mesh.vertices[triangle[0] as usize];
        let b = mesh.vertices[triangle[1] as usize];
        let c = mesh.vertices[triangle[2] as usize];
        let area2 = (i128::from(b.x.raw()) - i128::from(a.x.raw()))
            * (i128::from(c.y.raw()) - i128::from(a.y.raw()))
            - (i128::from(b.y.raw()) - i128::from(a.y.raw()))
                * (i128::from(c.x.raw()) - i128::from(a.x.raw()));
        assert!(area2 > 0, "triangle must wind counterclockwise");
        total += area2;
        let centroid = fixed::Vec2Fx::new(
            Fx(((i64::from(a.x.raw()) + i64::from(b.x.raw()) + i64::from(c.x.raw())) / 3) as i32),
            Fx(((i64::from(a.y.raw()) + i64::from(b.y.raw()) + i64::from(c.y.raw())) / 3) as i32),
        );
        assert!(point_in_polygon(outer, centroid));
    }
    assert_eq!(total, polygon_area2(outer).abs());
}

#[test]
fn triangulates_a_convex_square() {
    let outer = [p(0, 0), p(8, 0), p(8, 8), p(0, 8)];
    check_triangles(&outer);
}

#[test]
fn triangulates_a_concave_l_shape() {
    let outer = [p(0, 0), p(8, 0), p(8, 3), p(3, 3), p(3, 8), p(0, 8)];
    check_triangles(&outer);
}

#[test]
fn accepts_clockwise_input_without_changing_area() {
    let outer = [p(0, 0), p(0, 8), p(8, 8), p(8, 0)];
    check_triangles(&outer);
}

#[test]
fn rejects_a_self_intersecting_loop() {
    let outer = [p(0, 0), p(8, 8), p(8, 0), p(0, 8)];
    assert_eq!(triangulate_simple(&outer), Err(NavError::SelfIntersecting));
}

#[test]
fn rejects_a_collinear_loop() {
    let outer = [p(0, 0), p(4, 0), p(8, 0)];
    assert_eq!(triangulate_simple(&outer), Err(NavError::Degenerate));
}
