//! Circle contacts: the normal, depth, and contact-point conventions of the collision kernel.

use physics::*;

fn v(x: i32, y: i32) -> Vec2Fx {
    Vec2Fx::new(Fx::from_int(x), Fx::from_int(y))
}

fn circle(center: Vec2Fx, radius: Fx) -> Convex {
    place_shape(
        &ConvexShape::Circle { radius },
        center,
        Angle(0),
        LocalPose::default(),
    )
}

fn boxed(half_x: Fx, half_y: Fx, center: Vec2Fx, rotation: Angle) -> Convex {
    let shape = ConvexShape::Box {
        half_extents: Vec2Fx::new(half_x, half_y),
    };
    place_shape(&shape, center, rotation, LocalPose::default())
}

fn half() -> Fx {
    Fx::ONE.div(Fx::from_int(2))
}

fn unit(normal: Vec2Fx) -> bool {
    normal.length_raw().abs_diff(Fx::ONE.raw() as u32) <= 2
}

#[test]
fn circles_report_the_shallow_normal_and_a_shared_surface_point() {
    let a = circle(v(0, 0), Fx::ONE);
    let b = circle(v(1, 0), Fx::ONE);
    let hit = contact(&a, &b).expect("overlapping circles");
    assert_eq!(hit.normal, v(-1, 0));
    assert_eq!(hit.depth, Fx::ONE);
    assert_eq!(hit.point, Vec2Fx::new(half(), Fx::ZERO));

    let apart = circle(v(3, 0), Fx::ONE);
    assert_eq!(contact(&a, &apart), None);
    let touching = circle(v(2, 0), Fx::ONE);
    assert_eq!(contact(&a, &touching).unwrap().depth, Fx::ZERO);
    let same = circle(v(0, 0), Fx::ONE);
    let hit = contact(&a, &same).expect("coincident circles");
    assert_eq!(hit.normal, v(1, 0));
    assert_eq!(hit.depth, Fx::from_int(2));
}

#[test]
fn a_circle_outside_a_box_contacts_the_nearest_face() {
    let fixed = boxed(Fx::ONE, half(), v(0, 0), Angle(0));
    let above = circle(Vec2Fx::new(Fx::ZERO, Fx(49_152)), half());
    let hit = contact(&above, &fixed).expect("circle above the box");
    assert_eq!(hit.normal, v(0, 1));
    assert_eq!(hit.depth, Fx(16_384));
    assert_eq!(hit.point, Vec2Fx::new(Fx::ZERO, Fx(24_576)));
    assert!(unit(hit.normal));
    let flipped = contact(&fixed, &above).expect("flipped contact");
    assert_eq!(flipped.normal, v(0, -1));
    assert_eq!(flipped.depth, hit.depth);
}

#[test]
fn a_circle_inside_a_box_leaves_through_the_nearest_face() {
    let fixed = boxed(Fx::from_int(2), Fx::ONE, v(0, 0), Angle(0));
    let inside = circle(Vec2Fx::new(Fx(98_304), Fx(13_107)), Fx(16_384));
    let hit = contact(&inside, &fixed).expect("circle inside the box");
    assert_eq!(hit.normal, v(1, 0));
    assert_eq!(hit.depth, Fx(49_152));
    assert_eq!(hit.point.x, Fx(114_688));
    assert!(hit.point.y.raw().abs_diff(13_107) <= 1);
}

#[test]
fn a_circle_near_a_corner_keeps_the_diagonal_normal() {
    let fixed = boxed(Fx::ONE, Fx::ONE, v(0, 0), Angle(0));
    let corner = circle(Vec2Fx::new(Fx(98_304), Fx(98_304)), Fx::ONE);
    let hit = contact(&corner, &fixed).expect("circle over the corner");
    assert_eq!(hit.normal.x, hit.normal.y);
    assert!(hit.normal.x > Fx::ZERO);
    assert!(unit(hit.normal));
    assert_eq!(hit.depth, Fx(19_196));
    assert!(hit.point.x > Fx::ZERO && hit.point.y > Fx::ZERO);
    let far = circle(Vec2Fx::new(Fx(131_072), Fx(131_072)), Fx::ONE);
    assert_eq!(contact(&far, &fixed), None);
}

#[test]
fn a_rotated_box_contacts_on_its_rotated_axes() {
    let rotated = boxed(Fx::ONE, half(), v(0, 0), Angle(1 << 30));
    let above = circle(Vec2Fx::new(Fx::ZERO, Fx(81_920)), half());
    let hit = contact(&above, &rotated).expect("circle above the rotated box");
    assert_eq!(hit.normal, v(0, 1));
    assert_eq!(hit.depth, Fx(16_384));
    let right = circle(Vec2Fx::new(Fx(49_152), Fx::ZERO), half());
    let hit = contact(&right, &rotated).expect("circle beside the rotated box");
    assert_eq!(hit.normal, v(1, 0));
    assert_eq!(hit.depth, Fx(16_384));
}

#[test]
fn circle_contacts_are_symmetric() {
    let shapes = [
        circle(Vec2Fx::new(Fx(4_096), Fx(2_000)), Fx(40_000)),
        boxed(Fx(50_000), Fx(20_000), v(0, 0), Angle(0)),
        boxed(
            Fx::ONE,
            Fx::ONE,
            Vec2Fx::new(Fx(32_768), Fx(26_214)),
            Angle(0),
        ),
        circle(Vec2Fx::new(Fx(-19_660), Fx(6_553)), Fx(19_660)),
    ];
    for (i, a) in shapes.iter().enumerate() {
        for b in &shapes[i + 1..] {
            if let Some(forward) = contact(a, b) {
                assert!(forward.depth >= Fx::ZERO);
                assert!(unit(forward.normal));
                let backward = contact(b, a).expect("symmetric contact");
                assert_eq!(forward.depth, backward.depth);
                assert_eq!(
                    forward.normal,
                    Vec2Fx::new(backward.normal.x.neg(), backward.normal.y.neg())
                );
            }
        }
    }
}
