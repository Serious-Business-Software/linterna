#![allow(clippy::field_reassign_with_default)]

use fixed::{Fx, Vec2Fx, WorldPos};
use game::{Color, Emitter, EmitterConfig, StateHasher};

fn at(x: i32, y: i32) -> WorldPos {
    WorldPos::from_units(Fx::from_int(x), Fx::from_int(y))
}

fn text(value: &str) -> String {
    value.to_string()
}

fn plain() -> EmitterConfig {
    let mut config = EmitterConfig::default();
    config.spawn_rate = text("0");
    config.lifetime = [100, 100];
    config.speed = [text("0"), text("0")];
    config.direction = [text("1"), text("0")];
    config.spread = text("0");
    config.gravity = [text("0"), text("0")];
    config.drag = text("1");
    config.size = [text("1"), text("1")];
    config.colors = vec![Color::White];
    config.cap = 8;
    config
}

fn hash(emitter: &Emitter) -> String {
    let mut hasher = StateHasher::new();
    emitter.hash(&mut hasher);
    hasher.finish().to_hex()
}

#[test]
fn spawn_rate_accumulates_exactly_and_caps_at_the_slot_count() {
    let mut config = plain();
    config.spawn_rate = text("0.25");
    config.cap = 100;
    let mut emitter = Emitter::new(config, at(0, 0)).unwrap();
    for tick in 0..100 {
        emitter.tick(7, tick, 3);
    }
    assert_eq!(emitter.len(), 25);
    assert_eq!(emitter.live(), 25);
}

#[test]
fn lifetime_expiry_frees_slots_in_the_same_order() {
    let mut config = plain();
    config.lifetime = [2, 2];
    let mut emitter = Emitter::new(config, at(0, 0)).unwrap();
    emitter.set_continuous(false);
    emitter.burst(3);
    emitter.tick(1, 0, 5);
    assert_eq!(emitter.len(), 3);
    emitter.tick(1, 1, 5);
    assert_eq!(emitter.len(), 3);
    emitter.tick(1, 2, 5);
    assert_eq!(emitter.len(), 0);
    assert!(emitter.is_idle());
}

#[test]
fn drag_and_gravity_follow_hand_computed_fixed_values() {
    let mut drag = plain();
    drag.speed = [text("2"), text("2")];
    drag.drag = text("0.5");
    let mut emitter = Emitter::new(drag, at(0, 0)).unwrap();
    emitter.set_continuous(false);
    emitter.burst(1);
    emitter.tick(2, 0, 1);
    assert_eq!(emitter.particle(0).unwrap().position, at(0, 0));
    emitter.tick(2, 1, 1);
    assert_eq!(
        emitter.particle(0).unwrap().position,
        WorldPos::from_units(Fx::parse("1").unwrap(), Fx::ZERO)
    );
    emitter.tick(2, 2, 1);
    assert_eq!(
        emitter.particle(0).unwrap().position,
        WorldPos::from_units(Fx::parse("1.5").unwrap(), Fx::ZERO)
    );
    emitter.tick(2, 3, 1);
    assert_eq!(
        emitter.particle(0).unwrap().position,
        WorldPos::from_units(Fx::parse("1.75").unwrap(), Fx::ZERO)
    );

    let mut gravity = plain();
    gravity.gravity = [text("1"), text("0")];
    let mut emitter = Emitter::new(gravity, at(4, 4)).unwrap();
    emitter.set_continuous(false);
    emitter.burst(1);
    for tick in 0..4 {
        emitter.tick(2, tick, 1);
    }
    assert_eq!(
        emitter.particle(0).unwrap().position,
        WorldPos::from_units(Fx::from_int(10), Fx::from_int(4))
    );
    assert_eq!(
        emitter.particle(0).unwrap().velocity,
        Vec2Fx::new(Fx::from_int(3), Fx::ZERO)
    );
}

#[test]
fn the_cap_drops_extras_and_burst_is_queued_for_the_next_tick() {
    let mut config = plain();
    config.cap = 2;
    let mut emitter = Emitter::new(config, at(0, 0)).unwrap();
    emitter.set_continuous(false);
    emitter.burst(5);
    assert_eq!(emitter.len(), 0);
    emitter.tick(3, 0, 8);
    assert_eq!(emitter.len(), 2);
    emitter.burst(1);
    emitter.tick(3, 1, 8);
    assert_eq!(emitter.len(), 2);
}

#[test]
fn the_same_seed_tick_and_id_replay_and_another_id_diverges() {
    let mut config = plain();
    config.spawn_rate = text("1");
    config.lifetime = [3, 9];
    config.speed = [text("1"), text("3")];
    config.spread = text("1");
    config.cap = 32;
    let mut a = Emitter::new(config.clone(), at(10, -4)).unwrap();
    let mut b = Emitter::new(config.clone(), at(10, -4)).unwrap();
    let mut c = Emitter::new(config, at(10, -4)).unwrap();
    for tick in 0..12 {
        a.tick(42, tick, 9);
        b.tick(42, tick, 9);
        c.tick(42, tick, 10);
    }
    assert_eq!(hash(&a), hash(&b));
    assert_ne!(hash(&a), hash(&c));
    assert_eq!(a.len(), b.len());
}

#[test]
fn the_default_config_validates_and_moving_the_position_moves_new_particles() {
    EmitterConfig::default().validate().unwrap();
    let mut emitter = Emitter::new(EmitterConfig::default(), at(1, 2)).unwrap();
    emitter.set_continuous(false);
    emitter.burst(1);
    emitter.tick(0, 0, 1);
    assert_eq!(emitter.particle(0).unwrap().position, at(1, 2));
    emitter.set_position(at(5, 6));
    emitter.burst(1);
    emitter.tick(0, 1, 1);
    assert_eq!(emitter.particle(1).unwrap().position, at(5, 6));
    let mut config = EmitterConfig::default();
    config.lifetime = [0, 1];
    assert!(config.validate().is_err());
    config = EmitterConfig::default();
    config.colors.clear();
    assert!(config.validate().is_err());
}

#[test]
fn burst_refills_only_the_first_expired_slots_with_their_own_random_streams() {
    let mut config = plain();
    config.cap = 128;
    config.lifetime = [1, 4];
    config.speed = [text("1"), text("3")];
    let mut fresh = Emitter::new(config, at(0, 0)).unwrap();
    let mut actual = fresh.clone();
    actual.burst(128);
    actual.tick(42, 0, 5);
    let mut survivors = actual.clone();
    survivors.tick(42, 1, 5);
    fresh.burst(128);
    fresh.tick(42, 1, 5);
    actual.burst(12);
    actual.tick(42, 1, 5);
    let mut free = 0;
    for i in 0..128 {
        let expected = match survivors.particle(i) {
            None => {
                free += 1;
                if free <= 12 { fresh.particle(i) } else { None }
            }
            other => other,
        };
        assert_eq!(actual.particle(i), expected, "slot {i}");
    }
    assert!(free > 12 && free < 128);
    assert_eq!(actual.len(), survivors.len() + 12);
    actual.burst(u32::MAX);
    actual.tick(42, 2, 5);
    assert_eq!(actual.len(), 128);
}
