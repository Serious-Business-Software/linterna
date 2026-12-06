use fixed::{Fx, Vec2Fx};
use nav::{SteeringAgent, arrive, avoid, flee, follow_path, seek, separation};

fn p(x: i32, y: i32) -> Vec2Fx {
    Vec2Fx::new(Fx::from_int(x), Fx::from_int(y))
}

fn v(x: i32, y: i32) -> Vec2Fx {
    Vec2Fx::new(Fx::from_int(x), Fx::from_int(y))
}

#[test]
fn seek_points_at_the_target_with_the_speed_limit() {
    let velocity = seek(p(1, 2), p(4, 6), Fx::from_int(3));
    assert_eq!(velocity, v(3, 4).normalize_or_zero().scale(Fx::from_int(3)));
    assert!(velocity.length_raw() <= Fx::from_int(3).raw() as u32 + 2);
}

#[test]
fn flee_points_away_from_the_threat() {
    let velocity = flee(p(0, 0), p(5, 0), Fx::from_int(2));
    assert!(velocity.x.raw() < 0);
    assert_eq!(velocity.y, Fx::ZERO);
}

#[test]
fn arrive_slows_near_the_target_and_stops_inside_the_stop_radius() {
    let slow = arrive(
        p(7, 0),
        p(10, 0),
        Fx::from_int(2),
        Fx::from_int(5),
        Fx::from_int(1),
    );
    assert!(slow.x.raw() > 0);
    assert!(slow.length_raw() < Fx::from_int(2).raw() as u32 + 2);
    let stopped = arrive(
        p(19, 0),
        p(20, 0),
        Fx::from_int(2),
        Fx::from_int(5),
        Fx::from_int(2),
    );
    assert_eq!(stopped, Vec2Fx::ZERO);
}

#[test]
fn follow_path_skips_reached_waypoints_and_arrives_at_the_last() {
    let path = [p(2, 0), p(5, 0)];
    let (velocity, index) = follow_path(
        p(2, 0),
        &path,
        0,
        Fx::from_int(2),
        Fx::from_int(1),
        Fx::from_int(4),
        Fx::from_int(1),
    );
    assert_eq!(index, 1);
    assert!(velocity.x.raw() > 0);
    let (done, index) = follow_path(
        p(5, 0),
        &path,
        1,
        Fx::from_int(2),
        Fx::from_int(1),
        Fx::from_int(4),
        Fx::from_int(1),
    );
    assert_eq!(done, Vec2Fx::ZERO);
    assert_eq!(index, 2);
}

#[test]
fn symmetric_neighbours_cancel_their_separation() {
    let neighbors = [
        SteeringAgent {
            position: p(-1, 0),
            velocity: Vec2Fx::ZERO,
            radius: Fx::ONE,
        },
        SteeringAgent {
            position: p(1, 0),
            velocity: Vec2Fx::ZERO,
            radius: Fx::ONE,
        },
    ];
    let force = separation(p(0, 0), &neighbors, Fx::from_int(2), Fx::from_int(3));
    assert_eq!(force, Vec2Fx::ZERO);
}

#[test]
fn coincident_neighbours_separate_deterministically() {
    let neighbors = [SteeringAgent {
        position: p(3, 3),
        velocity: Vec2Fx::ZERO,
        radius: Fx::ONE,
    }];
    let a = separation(p(3, 3), &neighbors, Fx::from_int(2), Fx::from_int(3));
    let b = separation(p(3, 3), &neighbors, Fx::from_int(2), Fx::from_int(3));
    assert_eq!(a, b);
    assert!(a.length_raw() > 0);
}

#[test]
fn head_on_agents_avoid_to_opposite_sides() {
    let a = SteeringAgent {
        position: p(0, 0),
        velocity: v(2, 0),
        radius: Fx::ONE,
    };
    let b = SteeringAgent {
        position: p(4, 0),
        velocity: v(-2, 0),
        radius: Fx::ONE,
    };
    let left = avoid(
        p(0, 0),
        v(2, 0),
        &[b],
        Fx::ONE,
        Fx::from_int(5),
        Fx::from_int(2),
    );
    let right = avoid(
        p(4, 0),
        v(-2, 0),
        &[a],
        Fx::ONE,
        Fx::from_int(5),
        Fx::from_int(2),
    );
    assert!(left.length_raw() > 0);
    assert!(right.length_raw() > 0);
    assert_eq!(left.y.raw().signum(), -right.y.raw().signum());
}

#[test]
fn repeated_steering_queries_are_identical() {
    let neighbors = [SteeringAgent {
        position: p(2, 2),
        velocity: v(-1, 0),
        radius: Fx::ONE,
    }];
    let first = avoid(
        p(0, 0),
        v(1, 0),
        &neighbors,
        Fx::ONE,
        Fx::from_int(4),
        Fx::from_int(2),
    );
    let second = avoid(
        p(0, 0),
        v(1, 0),
        &neighbors,
        Fx::ONE,
        Fx::from_int(4),
        Fx::from_int(2),
    );
    assert_eq!(first, second);
}
