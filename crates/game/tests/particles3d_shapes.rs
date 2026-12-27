//! Each shape puts new particles inside itself, everywhere in it, and sends them the right way.

use fixed::{Fx, Vec3Fx, WorldPos3};
use game::d3::{EmitShape3d, Emitter3d, Emitter3dConfig};

fn s(text: &str) -> String {
    text.to_string()
}

fn config(shape: EmitShape3d, outward: bool) -> Emitter3dConfig {
    Emitter3dConfig {
        spawn_rate: s("0"),
        shape,
        outward,
        speed: [s("0.001"), s("0.001")],
        cap: 1000,
        ..Emitter3dConfig::default()
    }
}

/// Where a thousand particles start, from the emitter, and the way they head.
fn starts(config: &Emitter3dConfig, direction: Vec3Fx) -> Vec<(Vec3Fx, Vec3Fx)> {
    let at = WorldPos3::from_units(Fx::from_int(1023), Fx::ZERO, Fx::from_int(-1));
    let mut emitter = Emitter3d::new(config, at).unwrap();
    emitter.set_direction(direction);
    emitter.burst(1000);
    emitter.tick(5, 0, 0);
    let start =
        |p: &game::d3::Particle3d| (at.delta_to(p.position), p.velocity.normalize_or_zero());
    emitter.particles().iter().map(start).collect()
}

fn share(starts: &[(Vec3Fx, Vec3Fx)], test: impl Fn(Vec3Fx) -> bool) -> usize {
    starts.iter().filter(|(offset, _)| test(*offset)).count()
}

/// `a` and `b` point the same way, to about five degrees.
fn alike(a: Vec3Fx, b: Vec3Fx) -> bool {
    a.dot(b) > Fx::ratio(99, 100)
}

#[test]
fn a_sphere_fills_its_ball_or_only_its_surface() {
    let ball = |shell| EmitShape3d::Sphere {
        radius: s("2"),
        shell,
    };
    let limit = Fx::ratio(201, 100);
    let filled = starts(&config(ball(false), false), Vec3Fx::Y);
    assert!(filled.iter().all(|(o, _)| o.length() <= limit));
    // Half the radius is an eighth of the ball.
    let inner = share(&filled, |o| o.length() < Fx::ONE);
    assert!((85..170).contains(&inner), "{inner}");
    let left = share(&filled, |o| o.x < Fx::ZERO);
    assert!((430..570).contains(&left), "{left}");
    assert!(filled.iter().all(|(_, way)| alike(*way, Vec3Fx::Y)));
    let shell = starts(&config(ball(true), true), Vec3Fx::Y);
    for (offset, way) in shell {
        assert!(offset.length() > Fx::ratio(199, 100));
        assert!(alike(offset.normalize_or_zero(), way), "outward");
    }
}

#[test]
fn a_box_fills_its_sides() {
    let half = [s("1"), s("2"), s("0")];
    let found = starts(&config(EmitShape3d::Box { half }, false), Vec3Fx::X);
    let near = |v: Fx, limit: i32| v.abs() <= Fx::from_int(limit).add(Fx::ratio(1, 100));
    assert!(
        found
            .iter()
            .all(|(o, _)| near(o.x, 1) && near(o.y, 2) && near(o.z, 0))
    );
    for corner in [[1, 1], [1, -1], [-1, 1], [-1, -1]] {
        let count = share(&found, |o| [o.x.signum(), o.y.signum()] == corner);
        assert!((190..310).contains(&count), "{corner:?}: {count}");
    }
}

#[test]
fn a_disc_and_a_ring_lie_across_the_direction() {
    for direction in [Vec3Fx::Y, Vec3Fx::X, Vec3Fx::ONE.normalize_or_zero()] {
        let disc = |inner: &str| EmitShape3d::Disc {
            radius: s("4"),
            inner: s(inner),
        };
        let filled = starts(&config(disc("0"), false), direction);
        let flat = |o: Vec3Fx| o.dot(direction).abs() < Fx::ratio(1, 100);
        assert_eq!(share(&filled, flat), 1000);
        let inner = share(&filled, |o| o.length() < Fx::from_int(2));
        assert!((190..310).contains(&inner), "{inner} in the inner quarter");
        for (offset, way) in starts(&config(disc("3"), true), direction) {
            let length = offset.length();
            assert!(length > Fx::ratio(299, 100) && length < Fx::ratio(401, 100));
            assert!(alike(offset.normalize_or_zero(), way));
        }
    }
}

#[test]
fn a_cone_leans_out_by_its_angle_at_the_edge() {
    let cone = |radius: &str| EmitShape3d::Cone {
        angle: s("30"),
        radius: s(radius),
    };
    let found = starts(&config(cone("1"), false), Vec3Fx::X);
    let least = found.iter().map(|(_, way)| way.x).min().unwrap();
    // The cosine of 30 degrees is 0.866.
    assert!(least > Fx::ratio(86, 100) && least < Fx::ratio(88, 100));
    for (offset, way) in &found {
        let from_axis = Vec3Fx::new(Fx::ZERO, offset.y, offset.z).length();
        let lean = Vec3Fx::new(Fx::ZERO, way.y, way.z).length();
        // Straight from the middle, and leaning more the farther out: at most the sine of 30 degrees.
        assert!(lean <= from_axis.mul(Fx::ratio(55, 100)).add(Fx::ratio(2, 100)));
    }
    let point = starts(&config(cone("0"), false), Vec3Fx::X);
    assert_eq!(share(&point, |o| o.length() < Fx::ratio(1, 100)), 1000);
    let least = point.iter().map(|(_, way)| way.x).min().unwrap();
    assert!(least < Fx::ratio(88, 100));
}

#[test]
fn a_point_can_send_particles_every_way() {
    let ways = starts(&config(EmitShape3d::Point, true), Vec3Fx::Y);
    for axis in [Vec3Fx::X, Vec3Fx::Y, Vec3Fx::Z] {
        let along = ways
            .iter()
            .filter(|(_, way)| way.dot(axis) > Fx::ZERO)
            .count();
        assert!((430..570).contains(&along), "{along} along {axis:?}");
    }
}

#[test]
fn shapes_read_from_json_and_bad_ones_are_refused() {
    let read = |json: &str| serde_json::from_str::<Emitter3dConfig>(json);
    let ring = read(r#"{ "shape": { "disc": { "radius": "2" } } }"#).unwrap();
    let disc = EmitShape3d::Disc {
        radius: s("2"),
        inner: s("0"),
    };
    assert_eq!(ring.shape, disc);
    assert_eq!(
        read(r#"{ "shape": "point" }"#).unwrap().shape,
        EmitShape3d::Point
    );
    assert!(read(r#"{ "shape": { "disc": { "width": "2" } } }"#).is_err());
    let bad = [
        EmitShape3d::Sphere {
            radius: s("-1"),
            shell: false,
        },
        EmitShape3d::Box {
            half: [s("1"), s("-1"), s("1")],
        },
        EmitShape3d::Cone {
            angle: s("91"),
            radius: s("1"),
        },
        EmitShape3d::Disc {
            radius: s("1"),
            inner: s("2"),
        },
    ];
    for shape in bad {
        let error = config(shape, false).validate().unwrap_err().to_string();
        assert!(error.contains("shape"), "{error}");
    }
}
