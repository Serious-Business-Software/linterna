//! What moves a 3D emitter's particles: spread, gravity, drag and the emitter's own movement. All of it is in the hash.

use fixed::{Fx, Vec3Fx, WorldPos3};
use game::StateHasher;
use game::d3::{Emitter3d, Emitter3dConfig, Particle3d};

fn s(text: &str) -> String {
    text.to_string()
}

fn still(spawn_rate: &str) -> Emitter3dConfig {
    Emitter3dConfig {
        spawn_rate: s(spawn_rate),
        lifetime: [10, 10],
        speed: [s("0"), s("0")],
        spread: s("0"),
        drag: s("1"),
        ..Emitter3dConfig::default()
    }
}

fn units(x: i32, y: i32, z: i32) -> WorldPos3 {
    WorldPos3::from_units(Fx::from_int(x), Fx::from_int(y), Fx::from_int(z))
}

fn hash(emitter: &Emitter3d) -> String {
    let mut h = StateHasher::new();
    emitter.hash(&mut h);
    h.finish().to_hex()
}

#[test]
fn the_hash_follows_the_simulation() {
    let run = |seed: u32, id: u32| {
        let mut emitter = Emitter3d::new(Emitter3dConfig::default(), units(0, 0, 0)).unwrap();
        let step = |tick| {
            emitter.tick(seed, tick, id);
            hash(&emitter)
        };
        (0..60).map(step).collect::<Vec<String>>()
    };
    assert_eq!(run(7, 1), run(7, 1));
    assert_ne!(run(7, 1), run(8, 1));
    let base = Emitter3d::new(Emitter3dConfig::default(), units(0, 0, 0)).unwrap();
    let changes: [fn(&mut Emitter3d); 5] = [
        |e| e.burst(1),
        |e| e.set_continuous(false),
        |e| e.set_position(WorldPos3::from_units(Fx::ONE, Fx::ZERO, Fx::ZERO)),
        |e| e.set_direction(Vec3Fx::X),
        |e| e.tick(0, 0, 0),
    ];
    for (n, change) in changes.into_iter().enumerate() {
        let mut changed = base.clone();
        change(&mut changed);
        assert_ne!(hash(&base), hash(&changed), "change {n}");
    }
    let gravity = Emitter3dConfig {
        gravity: [s("0"), s("-0.01"), s("0")],
        ..Emitter3dConfig::default()
    };
    let heavy = Emitter3d::new(gravity, units(0, 0, 0)).unwrap();
    assert_ne!(hash(&base), hash(&heavy));
}

#[test]
fn gravity_and_drag_change_the_velocity() {
    let config = Emitter3dConfig {
        speed: [s("0.5"), s("0.5")],
        direction: [s("3"), s("0"), s("0")],
        gravity: [s("0"), s("-0.25"), s("0")],
        drag: s("0.5"),
        ..still("0")
    };
    let mut emitter = Emitter3d::new(config, units(0, 0, 0)).unwrap();
    emitter.burst(1);
    emitter.tick(1, 0, 0);
    let born = emitter.particles()[0];
    emitter.tick(1, 1, 0);
    let next = emitter.particles()[0];
    let expected = Vec3Fx::new(Fx::ratio(1, 4), Fx::ratio(-1, 8), Fx::ZERO);
    assert_eq!(next.velocity, expected);
    assert_eq!(born.position.offset(expected), next.position);
}

#[test]
fn spread_goes_from_a_line_to_everywhere() {
    let headings = |spread: &str| {
        let config = Emitter3dConfig {
            speed: [s("1"), s("1")],
            spread: s(spread),
            ..still("0")
        };
        let mut emitter = Emitter3d::new(config, units(0, 0, 0)).unwrap();
        emitter.burst(500);
        emitter.tick(3, 0, 0);
        let up = |p: &Particle3d| p.velocity.y;
        emitter.particles().iter().map(up).collect::<Vec<Fx>>()
    };
    assert!(headings("0").iter().all(|&y| y == Fx::ONE));
    assert!(headings("0.3").iter().all(|&y| y > Fx::ratio(9, 10)));
    let wide = headings("8");
    let down = wide.iter().filter(|&&y| y < Fx::ZERO).count();
    assert!((150..300).contains(&down), "{down} of 500 go down");
}

/// How far along `X` each particle is, and its velocity along `X`, after the emitter moved 10 units.
fn after_moving(config: Emitter3dConfig, go: fn(&mut Emitter3d, WorldPos3)) -> Vec<(Fx, Fx)> {
    let mut emitter = Emitter3d::new(config, units(0, 0, 0)).unwrap();
    go(&mut emitter, units(10, 0, 0));
    emitter.tick(1, 0, 0);
    let along = |p: &Particle3d| (units(0, 0, 0).delta_to(p.position).x, p.velocity.x);
    emitter.particles().iter().map(along).collect()
}

#[test]
fn a_moving_emitter_leaves_a_line_and_a_teleport_does_not() {
    let ten = Fx::from_int(10);
    let line = after_moving(still("200"), Emitter3d::set_position);
    assert_eq!(line.len(), 200);
    for part in 0..10 {
        let part = Fx::from_int(part)..Fx::from_int(part + 1);
        assert!(
            line.iter().any(|(x, _)| part.contains(x)),
            "none in {part:?}"
        );
    }
    let jumped = after_moving(still("200"), Emitter3d::teleport);
    assert!(jumped.iter().all(|&(x, _)| x == ten));
    let burst = after_moving(still("0"), |emitter, to| {
        emitter.set_position(to);
        emitter.burst(50);
    });
    assert_eq!(burst.len(), 50);
    assert!(
        burst.iter().all(|&(x, _)| x == ten),
        "a burst is at the new place"
    );
}

#[test]
fn new_particles_can_keep_the_emitters_movement() {
    let config = Emitter3dConfig {
        inherit_velocity: s("0.5"),
        ..still("20")
    };
    for (_, speed) in after_moving(config.clone(), Emitter3d::set_position) {
        assert_eq!(speed, Fx::from_int(5));
    }
    for (_, speed) in after_moving(config, Emitter3d::teleport) {
        assert_eq!(speed, Fx::ZERO);
    }
}

#[test]
fn a_turned_emitter_sends_new_particles_the_new_way() {
    let config = Emitter3dConfig {
        speed: [s("1"), s("1")],
        ..still("0")
    };
    let mut emitter = Emitter3d::new(config, units(0, 0, 0)).unwrap();
    emitter.set_direction(Vec3Fx::X.scale(Fx::from_int(9)));
    emitter.set_direction(Vec3Fx::ZERO);
    assert_eq!(emitter.direction(), Vec3Fx::X);
    emitter.burst(3);
    emitter.tick(1, 0, 0);
    assert!(emitter.particles().iter().all(|p| p.velocity == Vec3Fx::X));
}

#[test]
fn shares_and_lengths_out_of_range_are_refused() {
    let bad = |change: fn(&mut Emitter3dConfig)| {
        let mut config = still("1");
        change(&mut config);
        config.validate().unwrap_err().to_string()
    };
    assert!(bad(|c| c.spread = s("-1")).contains("spread"));
    assert!(bad(|c| c.drag = s("1.5")).contains("drag"));
    assert!(bad(|c| c.inherit_velocity = s("-0.5")).contains("inherit_velocity"));
    assert!(bad(|c| c.gravity[1] = s("down")).contains("gravity"));
}
