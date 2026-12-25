use fixed::{Fx, Vec3Fx};
use nav3d::{
    NavPath3d, NavSteer3d, SteeringAgent3d, avoid_neighbors_3d, follow_path_3d, steer_crowd_3d,
};

#[test]
fn steering3d_separates_head_on_agents_without_vertical_launch() {
    let a = SteeringAgent3d {
        pos: Vec3Fx::ZERO,
        vel: Vec3Fx::NEG_Z,
        radius: Fx::ratio(1, 2),
        max_speed: Fx::from_int(4),
    };
    let b = SteeringAgent3d {
        pos: Vec3Fx::new(Fx::ratio(1, 10), Fx::ZERO, Fx::from_int(-1)),
        vel: Vec3Fx::Z,
        radius: Fx::ratio(1, 2),
        max_speed: Fx::from_int(4),
    };
    let steered = avoid_neighbors_3d(&a, Vec3Fx::new(Fx::ZERO, Fx::ZERO, Fx::from_int(-4)), &[b]);
    assert!(
        steered.x < Fx::ZERO,
        "expected lateral sidestep, got {steered:?}"
    );
    assert_eq!(steered.y, Fx::ZERO);
    assert!(steered.length() <= a.max_speed);
}

#[test]
fn stacked_floors_do_not_push_horizontally_and_crowd_is_deterministic() {
    let ground = SteeringAgent3d {
        pos: Vec3Fx::ZERO,
        vel: Vec3Fx::NEG_Z,
        radius: Fx::ratio(1, 2),
        max_speed: Fx::from_int(4),
    };
    let upper_floor = SteeringAgent3d {
        pos: Vec3Fx::new(Fx::ratio(1, 5), Fx::from_int(3), Fx::ZERO),
        vel: Vec3Fx::Z,
        radius: Fx::ratio(1, 2),
        max_speed: Fx::from_int(4),
    };
    let desired = Vec3Fx::new(Fx::ZERO, Fx::ZERO, Fx::from_int(-4));
    let steered = avoid_neighbors_3d(&ground, desired, &[upper_floor]);
    assert_eq!(
        steered, desired,
        "agent on upper floor should not push ground agent"
    );

    let crowd = [
        SteeringAgent3d {
            pos: Vec3Fx::ZERO,
            vel: Vec3Fx::ZERO,
            radius: Fx::ratio(1, 2),
            max_speed: Fx::from_int(3),
        },
        SteeringAgent3d {
            pos: Vec3Fx::ZERO,
            vel: Vec3Fx::ZERO,
            radius: Fx::ratio(1, 2),
            max_speed: Fx::from_int(3),
        },
        upper_floor,
    ];
    let vels = [desired, desired, Vec3Fx::Z];
    let out1 = steer_crowd_3d(&crowd, &vels, Fx::from_int(2));
    let out2 = steer_crowd_3d(&crowd, &vels, Fx::from_int(2));
    assert_eq!(out1, out2);
    assert_ne!(out1[0].x, out1[1].x);
    assert_eq!(out1[2], Vec3Fx::Z);
    for (ag, v) in crowd.iter().zip(out1.iter()) {
        assert!(v.length() <= ag.max_speed);
    }
}

#[test]
fn path_following_advances_cleanly_across_waypoints_and_stairs() {
    let path = NavPath3d {
        waypoints: vec![
            Vec3Fx::ZERO,
            Vec3Fx::new(Fx::ZERO, Fx::from_int(1), Fx::from_int(-4)),
            Vec3Fx::new(Fx::from_int(4), Fx::from_int(1), Fx::from_int(-4)),
        ],
        used_links: Vec::new(),
    };
    let wp_r = Fx::ratio(1, 2);
    let mut agent = SteeringAgent3d {
        pos: Vec3Fx::new(Fx::ZERO, Fx::ratio(95, 100), Fx::ratio(-38, 10)),
        vel: Vec3Fx::ZERO,
        radius: Fx::ratio(2, 5),
        max_speed: Fx::from_int(4),
    };
    let v_corner = follow_path_3d(&agent, &path, wp_r);
    assert!(
        v_corner.x > Fx::from_int(2),
        "should advance past wp1 toward wp2, got {v_corner:?}"
    );
    assert!(v_corner.length() <= agent.max_speed);

    let mut steer = NavSteer3d::new(wp_r, Fx::from_int(2));
    agent.pos = Vec3Fx::new(Fx::ZERO, Fx::ratio(1, 10), Fx::ratio(-1, 10));
    let v0 = steer.follow(&agent, &path);
    assert_eq!(steer.cursor, 1);
    assert!(v0.z < Fx::ZERO && v0.y > Fx::ZERO);
    agent.pos = Vec3Fx::new(Fx::ZERO, Fx::from_int(1), Fx::ratio(-37, 10));
    let v1 = steer.follow(&agent, &path);
    assert_eq!(steer.cursor, 2);
    assert!(v1.x > Fx::from_int(3));
    agent.pos = path.waypoints[2];
    assert!(steer.is_finished(agent.pos, &path));
    assert_eq!(steer.follow(&agent, &path), Vec3Fx::ZERO);
}
