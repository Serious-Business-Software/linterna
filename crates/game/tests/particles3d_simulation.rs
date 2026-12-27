//! A 3D emitter is part of the simulation: the same seed makes the same particles, and it spawns, moves and removes
//! them as its config says.

use fixed::{Fx, Vec3Fx, WorldPos3};
use game::d3::{Emitter3d, Emitter3dConfig, Particle3d};
use game::particles::MAX_PARTICLES;

fn s(text: &str) -> String {
    text.to_string()
}

fn still(spawn_rate: &str) -> Emitter3dConfig {
    Emitter3dConfig {
        spawn_rate: s(spawn_rate),
        lifetime: [10, 10],
        speed: [s("0"), s("0")],
        ..Emitter3dConfig::default()
    }
}

fn run(seed: u32, id: u32) -> Vec<Particle3d> {
    let mut emitter = Emitter3d::new(Emitter3dConfig::default(), WorldPos3::ORIGIN).unwrap();
    for tick in 0..90 {
        if tick == 60 {
            emitter.burst(40);
        }
        emitter.tick(seed, tick, id);
    }
    emitter.particles().to_vec()
}

#[test]
fn the_same_seed_makes_the_same_particles() {
    assert!(run(7, 1).len() > 40);
    assert_eq!(run(7, 1), run(7, 1));
    assert_ne!(run(7, 1), run(8, 1), "another seed");
    assert_ne!(run(7, 1), run(7, 2), "another emitter");
}

#[test]
fn the_rate_is_exact_and_lives_end_on_time() {
    let mut emitter = Emitter3d::new(still("0.25"), WorldPos3::ORIGIN).unwrap();
    let mut counts = Vec::new();
    for tick in 0..40 {
        emitter.tick(1, tick, 0);
        counts.push(emitter.len());
    }
    assert_eq!(counts[..12], [0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2, 3]);
    // Ten ticks of life at one every four ticks: two or three alive.
    assert!(counts[12..].iter().all(|n| (2..=3).contains(n)));
    emitter.set_continuous(false);
    for tick in 40..50 {
        assert!(!emitter.is_idle());
        emitter.tick(1, tick, 0);
    }
    assert!(emitter.is_idle());
}

#[test]
fn a_burst_of_the_largest_cap_fits_and_no_more() {
    let config = Emitter3dConfig {
        cap: MAX_PARTICLES,
        ..still("0")
    };
    let mut emitter = Emitter3d::new(config, WorldPos3::ORIGIN).unwrap();
    emitter.burst(u32::MAX);
    emitter.burst(5);
    emitter.tick(1, 0, 0);
    assert_eq!(emitter.len(), MAX_PARTICLES as usize);
    let serials: Vec<u64> = emitter.particles().iter().map(|p| p.serial).collect();
    assert!(serials.windows(2).all(|w| w[0] < w[1]), "oldest first");
}

#[test]
fn a_particle_moves_from_where_in_the_tick_it_was_born() {
    let config = Emitter3dConfig {
        speed: [s("0.5"), s("0.5")],
        direction: [s("3"), s("0"), s("0")],
        ..still("0")
    };
    let mut emitter = Emitter3d::new(config, WorldPos3::ORIGIN).unwrap();
    emitter.burst(50);
    emitter.tick(1, 0, 0);
    let half = Fx::ratio(1, 2);
    for p in emitter.particles() {
        assert_eq!(p.velocity, Vec3Fx::new(half, Fx::ZERO, Fx::ZERO));
        let moved = WorldPos3::ORIGIN.delta_to(p.position);
        assert_eq!(moved.x, Fx::ONE.sub(p.birth()).mul(half));
    }
    let births = || emitter.particles().iter().map(Particle3d::birth);
    assert!(births().min() < Some(Fx::ratio(1, 10)) && births().max() > Some(Fx::ratio(9, 10)));
    let first = emitter.particles()[0];
    emitter.tick(1, 1, 0);
    let next = emitter.particles()[0].position;
    assert_eq!(next, first.position.offset(first.velocity));
}

#[test]
fn a_bad_config_is_refused_by_field() {
    let cases: [(&str, Emitter3dConfig); 7] = [
        ("spawn_rate", still("-1")),
        (
            "lifetime",
            Emitter3dConfig {
                lifetime: [0, 4],
                ..still("1")
            },
        ),
        (
            "lifetime",
            Emitter3dConfig {
                lifetime: [5, 4],
                ..still("1")
            },
        ),
        (
            "speed",
            Emitter3dConfig {
                speed: [s("2"), s("1")],
                ..still("1")
            },
        ),
        (
            "direction",
            Emitter3dConfig {
                direction: [s("0"), s("0"), s("0")],
                ..still("1")
            },
        ),
        (
            "cap",
            Emitter3dConfig {
                cap: 0,
                ..still("1")
            },
        ),
        (
            "cap",
            Emitter3dConfig {
                cap: MAX_PARTICLES + 1,
                ..still("1")
            },
        ),
    ];
    for (field, config) in cases {
        let error = config.validate().unwrap_err().to_string();
        assert!(error.contains(field), "{field}: {error}");
    }
    assert!(Emitter3dConfig::default().validate().is_ok());
}

#[test]
fn extreme_numbers_saturate() {
    let config = Emitter3dConfig {
        speed: [s("32767"), s("32767")],
        ..still("1")
    };
    let far = WorldPos3 {
        chunk: [i32::MAX, i32::MIN, 0],
        local: [Fx(i32::MAX); 3],
    };
    let mut emitter = Emitter3d::new(config, far).unwrap();
    for tick in 0..30 {
        emitter.tick(u32::MAX, tick, u32::MAX);
    }
    assert_eq!(emitter.len(), 10);
}
