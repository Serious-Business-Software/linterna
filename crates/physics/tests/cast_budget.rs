//! Cast budget exhaustion reports a conservative hit instead of passing through.

use physics::*;

fn v(x: i32, y: i32) -> Vec2Fx {
    Vec2Fx::new(Fx::from_int(x), Fx::from_int(y))
}

fn half() -> Fx {
    Fx::ONE.div(Fx::from_int(2))
}

fn point(center: Vec2Fx) -> Convex {
    place_shape(
        &ConvexShape::Circle { radius: Fx::ZERO },
        center,
        Angle(0),
        LocalPose::default(),
    )
}

fn boxed(half_extents: Vec2Fx, center: Vec2Fx) -> Convex {
    place_shape(
        &ConvexShape::Box { half_extents },
        center,
        Angle(0),
        LocalPose::default(),
    )
}

fn target() -> Convex {
    boxed(Vec2Fx::new(half(), half()), v(1, 0))
}

#[test]
fn a_shallow_grazing_approach_exhausts_the_budget_with_a_safe_hit() {
    // The mover starts two units above a wide box top and travels right at a one percent
    // slope. The exact impact is at half of the displacement, after about 100 units of travel.
    // Conservative advancement closes only one percent of the remaining gap per step, so the
    // old fixed budget of 64 steps ran out well before the top face and reported a miss.
    let wide = boxed(Vec2Fx::new(Fx::from_int(128), Fx::ONE), v(0, 0));
    let moving = point(v(0, 2));
    let delta = Vec2Fx::new(Fx::from_int(200), Fx::from_int(-2));
    let hit = cast(&moving, &wide, delta).expect("budget exhaustion holds the mover");
    assert!(hit.toi > Fx::ZERO, "{}", hit.toi.raw());
    assert!(hit.toi <= half(), "{}", hit.toi.raw());
    assert_eq!(hit.normal.expect("surface hit has a normal").y, Fx::ONE);
}

#[test]
fn ordinary_casts_keep_their_reported_times() {
    let free = point(v(0, 0));
    let endpoint = cast(&free, &target(), Vec2Fx::new(half(), Fx::ZERO)).expect("endpoint hit");
    assert_eq!(endpoint.toi, Fx::ONE);
    assert_eq!(endpoint.normal, Some(v(-1, 0)));

    let face = cast(&free, &target(), v(1, 0)).expect("face hit");
    assert_eq!(face.toi, half());
    assert_eq!(face.normal, Some(v(-1, 0)));

    let tilted = place_shape(
        &ConvexShape::Box {
            half_extents: Vec2Fx::new(Fx::ONE, half()),
        },
        v(1, 0),
        Angle(1 << 30),
        LocalPose::default(),
    );
    let rotated = cast(&point(v(-1, 0)), &tilted, v(3, 0)).expect("rotated face hit");
    assert_eq!(rotated.toi, half());
    assert_eq!(rotated.normal, Some(v(-1, 0)));
}
