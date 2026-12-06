//! Circle and box shape casts: time of impact, endpoint inclusion, and reported normals.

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

fn circle(center: Vec2Fx, radius: Fx) -> Convex {
    place_shape(
        &ConvexShape::Circle { radius },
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

fn normal_of(hit: CastHit) -> Vec2Fx {
    hit.normal.expect("surface hit has a normal")
}

#[test]
fn rays_stop_at_the_endpoint_and_report_the_outward_normal() {
    let free = point(v(0, 0));
    let hit = cast(&free, &target(), Vec2Fx::new(half(), Fx::ZERO)).expect("endpoint hit");
    assert_eq!(hit.toi, Fx::ONE);
    assert_eq!(normal_of(hit), v(-1, 0));

    let hit = cast(&free, &target(), v(1, 0)).expect("face hit");
    assert_eq!(hit.toi, half());
    assert_eq!(normal_of(hit), v(-1, 0));

    let short = cast(&free, &target(), Vec2Fx::new(Fx(16_384), Fx::ZERO));
    assert_eq!(short, None);
}

#[test]
fn a_start_inside_the_target_reports_time_zero_without_a_normal() {
    let inside = point(v(1, 0));
    assert_eq!(
        cast(&inside, &target(), v(1, 0)),
        Some(CastHit {
            toi: Fx::ZERO,
            normal: None
        })
    );
    assert_eq!(
        cast(&inside, &target(), Vec2Fx::ZERO),
        Some(CastHit {
            toi: Fx::ZERO,
            normal: None
        })
    );
    let clear = point(v(-2, 0));
    assert_eq!(cast(&clear, &target(), Vec2Fx::ZERO), None);
}

#[test]
fn a_boundary_start_follows_the_direction_of_travel() {
    let boundary = point(Vec2Fx::new(half(), Fx::ZERO));
    let into = cast(&boundary, &target(), v(1, 0)).expect("inward start");
    assert_eq!(into.toi, Fx::ZERO);
    assert_eq!(normal_of(into), v(-1, 0));
    let along = cast(&boundary, &target(), v(0, 1)).expect("sliding start");
    assert_eq!(along.toi, Fx::ZERO);
    assert_eq!(normal_of(along), v(-1, 0));
    assert_eq!(cast(&boundary, &target(), v(-1, 0)), None);
}

#[test]
fn a_circle_cast_stops_a_radius_short_of_the_face() {
    let moving = circle(v(-1, 0), half());
    let hit = cast(&moving, &target(), v(1, 0)).expect("circle reaches the face");
    assert_eq!(hit.toi, Fx::ONE);
    assert_eq!(normal_of(hit), v(-1, 0));

    let far = circle(v(-2, 0), half());
    let hit = cast(&far, &target(), v(3, 0)).expect("circle crosses the gap");
    assert!(hit.toi.raw().abs_diff(43_690) <= 2, "{}", hit.toi.raw());
    assert_eq!(normal_of(hit), v(-1, 0));
    // Quantized toward the start, so the reported position never enters the target.
    let stopped = far.translate(v(3, 0).scale(hit.toi));
    assert!(cast(&stopped, &target(), v(1, 0)).is_some());
}

#[test]
fn a_box_cast_reports_the_face_it_meets() {
    let moving = boxed(Vec2Fx::new(half(), half()), v(-2, 0));
    let hit = cast(&moving, &target(), v(3, 0)).expect("box meets the face");
    assert!(hit.toi.raw().abs_diff(43_690) <= 2, "{}", hit.toi.raw());
    assert_eq!(normal_of(hit), v(-1, 0));

    let overhead = boxed(
        Vec2Fx::new(half(), half()),
        Vec2Fx::new(Fx::from_int(1), Fx(65_536)),
    );
    let under = boxed(Vec2Fx::new(half(), half()), v(1, 0));
    let hit =
        cast(&under, &overhead, Vec2Fx::new(Fx::ZERO, Fx::ONE)).expect("box hits the ceiling");
    assert_eq!(hit.toi, Fx::ZERO);
    assert_eq!(normal_of(hit), v(0, -1));
}

#[test]
fn a_rotated_target_reports_its_rotated_face() {
    let tilted = place_shape(
        &ConvexShape::Box {
            half_extents: Vec2Fx::new(Fx::ONE, half()),
        },
        v(1, 0),
        Angle(1 << 30),
        LocalPose::default(),
    );
    let free = point(v(-1, 0));
    let hit = cast(&free, &tilted, v(3, 0)).expect("ray meets the rotated box");
    assert_eq!(hit.toi, half());
    assert_eq!(normal_of(hit), v(-1, 0));
}

#[test]
fn a_touching_start_that_moves_away_is_a_miss() {
    let boundary = point(Vec2Fx::new(half(), Fx::ZERO));
    assert_eq!(
        cast(&boundary, &target(), Vec2Fx::ZERO),
        Some(CastHit {
            toi: Fx::ZERO,
            normal: Some(v(-1, 0))
        })
    );
    let away = Vec2Fx::new(Fx(-32_768), Fx(32_768));
    assert_eq!(cast(&boundary, &target(), away), None);
    let sliding = Vec2Fx::new(Fx::ZERO, Fx(65_536));
    let hit = cast(&boundary, &target(), sliding).expect("sliding stays in contact");
    assert_eq!(hit.toi, Fx::ZERO);
}
