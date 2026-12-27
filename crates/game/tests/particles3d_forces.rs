//! Turbulence stirs without seams, swirl turns particles around the emitter, and the floor stops or removes them.

use fixed::{Fx, Vec3Fx, WorldPos3};
use game::StateHasher;
use game::d3::{EmitShape3d, Emitter3d, Emitter3dConfig, Floor3d, FloorHit3d};

fn s(text: &str) -> String {
    text.to_string()
}

fn still() -> Emitter3dConfig {
    Emitter3dConfig {
        spawn_rate: s("0"),
        lifetime: [1000, 1000],
        speed: [s("0"), s("0")],
        ..Emitter3dConfig::default()
    }
}

fn at(x: Fx, y: Fx, z: Fx) -> WorldPos3 {
    WorldPos3::from_units(x, y, z)
}

fn one(config: &Emitter3dConfig, position: WorldPos3) -> Emitter3d {
    let mut emitter = Emitter3d::new(config, position).unwrap();
    emitter.burst(1);
    emitter.tick(1, 0, 0);
    emitter
}

#[test]
fn turbulence_pushes_up_to_its_strength_and_varies() {
    let config = Emitter3dConfig {
        turbulence: s("0.5"),
        shape: EmitShape3d::Box {
            half: [s("20"), s("20"), s("20")],
        },
        cap: 2000,
        ..still()
    };
    let mut emitter = Emitter3d::new(config, WorldPos3::ORIGIN).unwrap();
    emitter.burst(2000);
    emitter.tick(1, 0, 0);
    emitter.tick(1, 1, 0);
    let half = Fx::ratio(1, 2);
    let mut sum = [0i64; 3];
    let mut strong = 0;
    for p in emitter.particles() {
        for (n, v) in [p.velocity.x, p.velocity.y, p.velocity.z]
            .into_iter()
            .enumerate()
        {
            assert!(v.abs() <= half);
            strong += usize::from(v.abs() > Fx::ratio(1, 4));
            sum[n] += i64::from(v.0);
        }
    }
    assert!(strong > 1000, "{strong} of 6000 pushes are strong");
    // No wind: over many waves the pushes cancel.
    assert!(sum.iter().all(|v| (v / 2000).abs() < 3000), "{sum:?}");
}

#[test]
fn turbulence_has_no_seam_between_chunks() {
    let config = Emitter3dConfig {
        turbulence: s("1"),
        turbulence_size: s("3"),
        ..still()
    };
    let push = |x: Fx, chunk: i32| {
        let mut place = at(x, Fx::ONE, Fx::ONE);
        place.chunk[0] += chunk;
        let mut emitter = one(&config, place);
        emitter.tick(1, 1, 0);
        emitter.particles()[0].velocity
    };
    let edge = Fx::from_int(1024);
    for chunk in [-1, 0, 5] {
        let (before, after) = (
            push(edge.sub(Fx(300)), chunk),
            push(edge.add(Fx(300)), chunk),
        );
        assert!(
            before.sub(after).length() < Fx::ratio(3, 100),
            "{before:?} {after:?}"
        );
    }
}

#[test]
fn swirl_turns_particles_around_the_emitter() {
    let config = Emitter3dConfig {
        swirl: s("3"),
        shape: EmitShape3d::Disc {
            radius: s("4"),
            inner: s("4"),
        },
        ..still()
    };
    let mut emitter = one(&config, WorldPos3::ORIGIN);
    let arm = |e: &Emitter3d| WorldPos3::ORIGIN.delta_to(e.particles()[0].position);
    let start = arm(&emitter);
    for tick in 1..=30 {
        emitter.tick(1, tick, 0);
    }
    // Three degrees for thirty ticks is a quarter turn, to about a hundredth of a unit.
    let turned = arm(&emitter);
    assert!(start.dot(turned).abs() < Fx::ratio(1, 10));
    assert!(turned.length().sub(Fx::from_int(4)).abs() < Fx::ratio(1, 50));
    for tick in 31..=120 {
        emitter.tick(1, tick, 0);
    }
    assert!(
        arm(&emitter).sub(start).length() < Fx::ratio(1, 20),
        "a full turn"
    );
}

fn falling(floor: Floor3d) -> Emitter3dConfig {
    Emitter3dConfig {
        gravity: [s("0"), s("-0.02"), s("0")],
        speed: [s("0.1"), s("0.1")],
        direction: [s("1"), s("0"), s("0")],
        floor: Some(floor),
        ..still()
    }
}

#[test]
fn particles_bounce_lower_each_time_and_come_to_rest() {
    let floor = Floor3d {
        height: s("-2"),
        bounce: s("0.5"),
        ..Floor3d::default()
    };
    let mut emitter = one(&falling(floor), WorldPos3::ORIGIN);
    let mut heights = Vec::new();
    for tick in 1..200 {
        emitter.tick(1, tick, 0);
        heights.push(
            WorldPos3::ORIGIN
                .delta_to(emitter.particles()[0].position)
                .y,
        );
    }
    let floor = Fx::from_int(-2);
    assert!(heights.iter().all(|&y| y >= floor));
    let first = heights.iter().position(|&y| y == floor).unwrap();
    let again = heights[first..].iter().max().unwrap();
    assert!(
        *again > Fx::ratio(-19, 10) && *again < Fx::from_int(-1),
        "{again:?}"
    );
    assert!(heights[150..].iter().all(|&y| y == floor), "at rest");
    assert_eq!(
        emitter.particles()[0].velocity.x,
        Fx::ZERO,
        "friction stops it"
    );
}

#[test]
fn a_floor_can_remove_particles_and_can_move() {
    let floor = Floor3d {
        hit: FloorHit3d::Die,
        ..Floor3d::default()
    };
    let high = at(Fx::ZERO, Fx::from_int(4), Fx::ZERO);
    let ticks = |height: Option<Fx>| {
        let mut emitter = one(&falling(floor.clone()), high);
        if let Some(height) = height {
            emitter.set_floor_height(height);
        }
        (1..100)
            .take_while(|&tick| {
                emitter.tick(1, tick, 0);
                !emitter.is_empty()
            })
            .count()
    };
    // Four units at 0.02 a tick each tick take twenty ticks, and one unit takes ten.
    assert!((18..=20).contains(&ticks(None)), "{}", ticks(None));
    let raised = ticks(Some(Fx::from_int(3)));
    assert!((8..=10).contains(&raised), "{raised}");
}

#[test]
fn a_floor_works_far_from_the_origin() {
    let floor = Floor3d {
        height: s("5000"),
        hit: FloorHit3d::Die,
        ..Floor3d::default()
    };
    let above = at(Fx::ZERO, Fx::from_int(5010), Fx::ZERO);
    let mut emitter = one(&falling(floor), above);
    emitter.tick(1, 1, 0);
    assert_eq!(emitter.len(), 1);
    for tick in 2..60 {
        emitter.tick(1, tick, 0);
    }
    assert!(emitter.is_empty());
}

#[test]
fn forces_are_in_the_hash_and_are_checked() {
    let hash = |config: &Emitter3dConfig| {
        let mut h = StateHasher::new();
        Emitter3d::new(config, WorldPos3::ORIGIN)
            .unwrap()
            .hash(&mut h);
        h.finish()
    };
    let changes: [fn(&mut Emitter3dConfig); 5] = [
        |_| {},
        |c| c.turbulence = s("0.1"),
        |c| c.turbulence_size = s("5"),
        |c| c.swirl = s("1"),
        |c| c.floor = Some(Floor3d::default()),
    ];
    let hashes = changes.map(|change| {
        let mut config = still();
        change(&mut config);
        hash(&config)
    });
    for (n, a) in hashes.iter().enumerate() {
        assert!(hashes[n + 1..].iter().all(|b| a != b), "change {n}");
    }
    let bad = |change: fn(&mut Emitter3dConfig)| {
        let mut config = still();
        change(&mut config);
        config.validate().unwrap_err().to_string()
    };
    assert!(bad(|c| c.turbulence = s("-1")).contains("turbulence"));
    assert!(bad(|c| c.turbulence_size = s("0")).contains("turbulence_size"));
    let bouncy = |c: &mut Emitter3dConfig| {
        c.floor = Some(Floor3d {
            bounce: s("2"),
            ..Floor3d::default()
        });
    };
    assert!(bad(bouncy).contains("floor.bounce"));
}

#[test]
fn extreme_forces_do_not_overflow() {
    let config = Emitter3dConfig {
        turbulence: s("32767"),
        turbulence_size: s("0.0001"),
        swirl: s("-179.9"),
        gravity: [s("0"), s("-32767"), s("0")],
        floor: Some(Floor3d {
            height: s("32767"),
            bounce: s("1"),
            ..Floor3d::default()
        }),
        ..still()
    };
    let far = WorldPos3 {
        chunk: [i32::MIN, i32::MIN, i32::MAX],
        local: [Fx::ZERO; 3],
    };
    let mut emitter = Emitter3d::new(config, far).unwrap();
    emitter.burst(20);
    for tick in 0..50u32 {
        emitter.set_position(far.offset(Vec3Fx::X.scale(Fx::from_int(tick as i32))));
        emitter.tick(1, tick.wrapping_mul(90_000_000), 0);
    }
    assert_eq!(emitter.len(), 20);
}
