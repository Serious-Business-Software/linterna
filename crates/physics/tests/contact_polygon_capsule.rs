//! Convex polygon and capsule geometry for contacts and casts.

use physics::*;

fn v(x: i32, y: i32) -> Vec2Fx {
    Vec2Fx::new(Fx::from_int(x), Fx::from_int(y))
}

fn half() -> Fx {
    Fx::ONE.div(Fx::from_int(2))
}

fn unit(normal: Vec2Fx) -> bool {
    normal.length_raw().abs_diff(Fx::ONE.raw() as u32) <= 2
}

fn boxed(half_x: Fx, half_y: Fx, center: Vec2Fx, rotation: Angle) -> Convex {
    let shape = ConvexShape::Box {
        half_extents: Vec2Fx::new(half_x, half_y),
    };
    place_shape(&shape, center, rotation, LocalPose::default())
}

fn capsule(center: Vec2Fx, half_segment: Fx, radius: Fx, rotation: Angle) -> Convex {
    let shape = ConvexShape::Capsule {
        half_segment,
        radius,
    };
    place_shape(&shape, center, rotation, LocalPose::default())
}

fn polygon(vertices: &[Vec2Fx], center: Vec2Fx, rotation: Angle) -> Convex {
    let shape = ConvexShape::Polygon {
        vertices: vertices.to_vec(),
    };
    place_shape(&shape, center, rotation, LocalPose::default())
}

fn triangle() -> Vec<Vec2Fx> {
    vec![v(0, 0), v(2, 0), v(0, 2)]
}

#[test]
fn a_box_inside_a_box_pushes_out_through_the_nearest_side() {
    let small = boxed(half(), half(), v(0, 0), Angle(0));
    let large = boxed(Fx::from_int(3), Fx::from_int(2), v(0, 0), Angle(0));
    let hit = contact(&small, &large).expect("contained box");
    assert_eq!(hit.depth, Fx::from_int(2).add(half()));
    assert_eq!(hit.normal.x, Fx::ZERO);
    assert!(unit(hit.normal));
}

#[test]
fn a_capsule_across_a_thin_box_pushes_out_along_the_short_axis() {
    let lying = capsule(v(0, 0), Fx::ONE, half(), Angle(1 << 30));
    let wall = boxed(Fx(13_107), Fx::from_int(2), v(0, 0), Angle(0));
    let hit = contact(&lying, &wall).expect("capsule through the wall");
    assert_eq!(hit.depth, Fx(111_411));
    assert_eq!(hit.normal.y, Fx::ZERO);
    assert!(unit(hit.normal));
}

#[test]
fn a_capsule_rests_on_a_box_face_by_its_radius() {
    let lying = capsule(
        Vec2Fx::new(Fx::ZERO, Fx(39_322)),
        Fx::ONE,
        Fx(19_660),
        Angle(1 << 30),
    );
    let floor = boxed(Fx::from_int(2), half(), v(0, 0), Angle(0));
    let hit = contact(&lying, &floor).expect("capsule on the floor");
    assert_eq!(hit.normal, v(0, 1));
    assert!(hit.depth.raw().abs_diff(13_107) <= 1);
}

#[test]
fn a_capsule_cap_meets_a_box_corner_diagonally() {
    let lying = capsule(v(0, 0), Fx::ONE, half(), Angle(1 << 30));
    let corner = boxed(
        half(),
        half(),
        Vec2Fx::new(Fx(111_411), Fx(45_875)),
        Angle(0),
    );
    let hit = contact(&lying, &corner).expect("capsule against the corner");
    assert_eq!(hit.normal.x, hit.normal.y);
    assert!(hit.normal.x < Fx::ZERO);
    assert!(hit.depth.raw().abs_diff(14_235) <= 4, "{}", hit.depth.raw());
}

#[test]
fn two_capsules_keep_their_radii_apart() {
    let upper = capsule(
        Vec2Fx::new(Fx::ZERO, Fx(13_107)),
        Fx::ONE,
        Fx(19_660),
        Angle(1 << 30),
    );
    let lower = capsule(
        Vec2Fx::new(Fx::ZERO, Fx(-13_107)),
        Fx::ONE,
        Fx(19_660),
        Angle(1 << 30),
    );
    let hit = contact(&upper, &lower).expect("stacked capsules");
    assert_eq!(hit.normal, v(0, 1));
    assert!(hit.depth.raw().abs_diff(13_107) <= 1);
    let apart = capsule(
        Vec2Fx::new(Fx::ZERO, Fx(-98_304)),
        Fx::ONE,
        Fx(19_660),
        Angle(1 << 30),
    );
    assert_eq!(contact(&upper, &apart), None);
    assert_eq!(contact(&upper, &apart), None);
}

#[test]
fn a_triangle_contacts_a_rotated_box_on_its_face() {
    let slab = polygon(
        &[v(0, 0), v(4, 0), v(4, 2), v(0, 2)],
        Vec2Fx::ZERO,
        Angle(0),
    );
    let block = boxed(
        Fx::ONE,
        half(),
        Vec2Fx::new(Fx::from_int(2), Fx(150_733)),
        Angle(0),
    );
    let hit = contact(&block, &slab).expect("block on the polygon");
    assert_eq!(hit.normal, v(0, 1));
    assert_eq!(hit.depth, Fx(13_107));
    assert_eq!(hit.point, Vec2Fx::new(Fx::from_int(2), Fx(124_518)));
    let clear = boxed(
        Fx::ONE,
        half(),
        Vec2Fx::new(Fx::from_int(2), Fx(196_608)),
        Angle(0),
    );
    assert_eq!(contact(&clear, &slab), None);
}

#[test]
fn a_triangle_inside_a_triangle_uses_the_containment_depth() {
    let small = polygon(
        &[v(0, 0), v(1, 0), v(0, 1)],
        Vec2Fx::new(Fx(32_768), Fx(32_768)),
        Angle(0),
    );
    let large = polygon(&[v(-2, 0), v(2, 0), v(0, 4)], v(0, 0), Angle(0));
    let hit = contact(&small, &large).expect("contained triangle");
    assert!(hit.depth > Fx::ZERO);
    assert!(unit(hit.normal));
    assert!(hit.normal.y != Fx::ZERO);
}

#[test]
fn casts_meet_polygon_and_capsule_surfaces() {
    let free = place_shape(
        &ConvexShape::Circle { radius: Fx::ZERO },
        Vec2Fx::new(Fx(-196_608), Fx(32_768)),
        Angle(0),
        LocalPose::default(),
    );
    let roof = polygon(&triangle(), Vec2Fx::ZERO, Angle(0));
    let hit = cast(&free, &roof, v(4, 0)).expect("ray meets the triangle");
    assert_eq!(hit.toi, Fx(49_152));
    assert_eq!(hit.normal.expect("normal"), v(-1, 0));

    let lying = capsule(
        Vec2Fx::new(Fx(-196_608), Fx::ZERO),
        Fx::ONE,
        half(),
        Angle(1 << 30),
    );
    let wall = boxed(half(), Fx::ONE, v(0, 0), Angle(0));
    let hit = cast(&lying, &wall, v(2, 0)).expect("capsule meets the wall");
    assert_eq!(hit.normal.expect("normal"), v(-1, 0));
    assert!(hit.toi.raw().abs_diff(32_768) <= 2, "{}", hit.toi.raw());

    let corner = boxed(
        Fx::ONE,
        Fx::ONE,
        Vec2Fx::new(Fx::ZERO, Fx(65_536)),
        Angle(0),
    );
    let cap = capsule(
        Vec2Fx::new(Fx(-196_608), Fx(-16_384)),
        Fx::ONE,
        half(),
        Angle(1 << 30),
    );
    let hit = cast(&cap, &corner, v(4, 0)).expect("capsule meets the corner");
    let normal = hit.normal.expect("normal");
    assert!(normal.x < Fx::ZERO && normal.y < Fx::ZERO, "{normal:?}");
    assert!(unit(normal));
}
