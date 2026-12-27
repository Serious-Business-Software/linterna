//! The ready-made effects: each is a good config that keeps going, stays under its cap and fits where it is meant to.

use fixed::{Fx, WorldPos3};
use game::StateHasher;
use game::d3::{DrawItem3d, DrawList3d, Emitter3d, Emitter3dConfig, ParticleCloud3d};

fn steady() -> [(&'static str, Emitter3dConfig); 7] {
    [
        ("fire", Emitter3dConfig::fire()),
        ("smoke", Emitter3dConfig::smoke()),
        ("sparks", Emitter3dConfig::sparks()),
        ("magic", Emitter3dConfig::magic()),
        ("dust", Emitter3dConfig::dust()),
        ("rain", Emitter3dConfig::rain()),
        ("snow", Emitter3dConfig::snow()),
    ]
}

fn above(config: &Emitter3dConfig, height: i32) -> Emitter3d {
    let place = WorldPos3::from_units(Fx::ZERO, Fx::from_int(height), Fx::ZERO);
    Emitter3d::new(config, place).unwrap()
}

fn cloud(emitter: &Emitter3d) -> ParticleCloud3d {
    let mut list = DrawList3d::new();
    emitter.draw(&mut list, 1);
    match list.items() {
        [(1, _, DrawItem3d::Particles { cloud })] => cloud.clone(),
        other => panic!("{other:?}"),
    }
}

#[test]
fn steady_effects_never_run_into_their_cap() {
    for (name, config) in steady() {
        let weather = name == "rain" || name == "snow";
        let mut emitter = above(&config, if weather { 7 } else { 0 });
        let mut most = 0;
        for tick in 0..900 {
            emitter.tick(3, tick, 0);
            most = most.max(emitter.len());
        }
        let cap = config.cap as usize;
        assert!(most < cap, "{name}: {most} of {cap}");
        assert!(
            most * 10 > cap * 3,
            "{name}: {most} of {cap} is far too much"
        );
        let half = cloud(&emitter).bounds().unwrap().1;
        let reach = Fx::from_int(if weather { 9 } else { 5 });
        assert!(
            half.x < reach && half.y < reach && half.z < reach,
            "{name}: {half:?}"
        );
    }
}

#[test]
fn an_explosion_bursts_once_and_ends() {
    for config in Emitter3dConfig::explosion() {
        let mut emitter = above(&config, 1);
        emitter.tick(3, 0, 0);
        assert!(emitter.is_empty(), "nothing before the burst");
        emitter.burst(config.cap);
        emitter.tick(3, 1, 0);
        assert_eq!(emitter.len(), config.cap as usize);
        for tick in 2..2 + config.lifetime[1] {
            emitter.tick(3, tick, 0);
        }
        assert!(emitter.is_empty());
    }
}

#[test]
fn a_preset_survives_json_and_plays_the_same() {
    let configs = steady().into_iter().map(|(_, config)| config);
    for config in configs.chain(Emitter3dConfig::explosion()) {
        let text = serde_json::to_string(&config).unwrap();
        let again: Emitter3dConfig = serde_json::from_str(&text).unwrap();
        assert_eq!(again, config);
        let hash = |config| {
            let mut emitter = above(config, 1);
            emitter.burst(20);
            for tick in 0..30 {
                emitter.tick(9, tick, 0);
            }
            let mut h = StateHasher::new();
            emitter.hash(&mut h);
            h.finish()
        };
        assert_eq!(hash(&again), hash(&config));
    }
}
