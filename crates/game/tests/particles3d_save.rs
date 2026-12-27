//! A 3D emitter saved in the middle of an effect plays on exactly, and a save that no emitter could have written is
//! refused.

use fixed::{Fx, Vec3Fx, WorldPos3};
use game::StateHasher;
use game::d3::{EmitShape3d, Emitter3d, Emitter3dConfig, Floor3d};
use serde_json::{Value, json};

fn s(text: &str) -> String {
    text.to_string()
}

fn config() -> Emitter3dConfig {
    Emitter3dConfig {
        spawn_rate: s("1.3"),
        shape: EmitShape3d::Sphere {
            radius: s("1"),
            shell: true,
        },
        spread: s("0.5"),
        gravity: [s("0"), s("-0.01"), s("0")],
        drag: s("0.97"),
        turbulence: s("0.01"),
        swirl: s("2"),
        floor: Some(Floor3d::default()),
        inherit_velocity: s("0.5"),
        ..Emitter3dConfig::default()
    }
}

fn hash(emitter: &Emitter3d) -> String {
    let mut h = StateHasher::new();
    emitter.hash(&mut h);
    h.finish().to_hex()
}

/// One tick of a game that moves, turns and fires its emitter.
fn step(emitter: &mut Emitter3d, tick: u32) {
    let along = Fx::from_int(tick as i32).mul(Fx::ratio(1, 5));
    emitter.set_position(WorldPos3::from_units(along, Fx::ONE, Fx::ZERO));
    if tick % 16 == 5 {
        emitter.burst(12);
        emitter.set_direction(Vec3Fx::new(along, Fx::ONE, Fx::ONE));
        emitter.set_floor_height(along.mul(Fx::ratio(1, 50)));
    }
    emitter.tick(9, tick, 4);
}

fn at_tick(ticks: u32) -> Emitter3d {
    let mut emitter = Emitter3d::new(config(), WorldPos3::ORIGIN).unwrap();
    (0..ticks).for_each(|tick| step(&mut emitter, tick));
    emitter
}

fn saved(emitter: &Emitter3d) -> Value {
    serde_json::to_value(emitter).unwrap()
}

#[test]
fn a_restored_emitter_plays_on_exactly() {
    for ticks in [0, 1, 47] {
        let mut original = at_tick(ticks);
        original.burst(3);
        let text = serde_json::to_string(&original).unwrap();
        let mut restored: Emitter3d = serde_json::from_str(&text).unwrap();
        for tick in ticks..ticks + 80 {
            assert_eq!(hash(&original), hash(&restored), "tick {tick}");
            step(&mut original, tick);
            step(&mut restored, tick);
        }
        assert_eq!(original.particles(), restored.particles());
        assert_eq!(saved(&original), saved(&restored));
    }
}

#[test]
fn a_save_no_emitter_could_have_written_is_refused() {
    let good = saved(&at_tick(40));
    assert!(serde_json::from_value::<Emitter3d>(good.clone()).is_ok());
    let first = good["particles"][0].clone();
    let cases: [(&str, Value, &str); 14] = [
        ("/config/cap", json!(3), "cap"),
        ("/config/cap", json!(4_000_000_000u32), "cap"),
        ("/config/drag", json!("9"), "drag"),
        ("/particles/0/age", json!(60), "outlived"),
        ("/particles/0/age", json!(u32::MAX), "outlived"),
        ("/particles/0/lifetime", json!(u32::MAX), "outlived"),
        ("/particles/1", first, "serials"),
        ("/particles/0/serial", json!(u64::MAX), "serials"),
        ("/next_serial", json!(0), "serials"),
        ("/next_serial", json!(u64::MAX), "serials"),
        ("/spawn_credit", json!(65_536), "spawn_credit"),
        ("/spawn_credit", json!(-1), "invalid value"),
        ("/direction", json!([0, 0, 0]), "direction"),
        ("/direction", json!([i32::MAX, i32::MIN, 0]), "direction"),
    ];
    for (place, value, says) in cases {
        let mut bad = good.clone();
        *bad.pointer_mut(place).unwrap() = value;
        let error = serde_json::from_value::<Emitter3d>(bad)
            .unwrap_err()
            .to_string();
        assert!(error.contains(says), "{place}: {error}");
    }
    let mut extra = good;
    extra["owner"] = json!("me");
    assert!(serde_json::from_value::<Emitter3d>(extra).is_err());
}

#[test]
fn extreme_places_and_speeds_in_a_save_do_not_panic() {
    let mut wild = saved(&at_tick(40));
    let far = json!({ "chunk": [i32::MAX, i32::MIN, 7], "local": [i32::MAX, i32::MIN, -1] });
    wild["particles"][0]["position"] = far.clone();
    wild["particles"][1]["velocity"] = json!([i32::MIN, i32::MAX, i32::MIN]);
    wild["position"] = far;
    wild["floor_height"] = json!(i32::MIN);
    wild["burst_pending"] = json!(u32::MAX);
    let mut emitter: Emitter3d = serde_json::from_value(wild).unwrap();
    for tick in 0..100 {
        emitter.tick(1, tick, 0);
    }
    assert!(emitter.len() <= 512);
}
