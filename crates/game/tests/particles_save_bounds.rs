//! An emitter's size is bounded, and a save is checked against its config before anything is allocated from it,
//! so a hostile or corrupt save cannot ask for a huge slot array.

use fixed::{Fx, WorldPos};
use game::particles::{Emitter, EmitterConfig, MAX_PARTICLES};

fn origin() -> WorldPos {
    WorldPos::from_units(Fx::ZERO, Fx::ZERO)
}

#[test]
fn the_cap_has_an_upper_bound() {
    let mut config = EmitterConfig {
        cap: MAX_PARTICLES,
        ..EmitterConfig::default()
    };
    assert!(config.validate().is_ok());
    config.cap = MAX_PARTICLES + 1;
    assert!(config.validate().is_err());
    assert!(Emitter::new(&config, origin()).is_err());
}

#[test]
fn a_save_asking_for_a_huge_cap_is_refused_before_allocating() {
    let config = EmitterConfig {
        cap: 2,
        ..EmitterConfig::default()
    };
    let emitter = Emitter::new(config, origin()).unwrap();
    let mut json = serde_json::to_value(&emitter).unwrap();
    json["config"]["cap"] = u32::MAX.into();
    let error = serde_json::from_value::<Emitter>(json).unwrap_err();
    assert!(error.to_string().contains("cap"), "{error}");

    let mut json = serde_json::to_value(&emitter).unwrap();
    json["config"]["cap"] = MAX_PARTICLES.into();
    let error = serde_json::from_value::<Emitter>(json).unwrap_err();
    assert!(error.to_string().contains("slots"), "{error}");
}

#[test]
fn a_save_restores_from_its_own_slots() {
    let config = EmitterConfig {
        cap: 3,
        spawn_rate: "0".into(),
        ..EmitterConfig::default()
    };
    let mut emitter = Emitter::new(config, origin()).unwrap();
    emitter.burst(2);
    emitter.tick(1, 0, 0);
    let json = serde_json::to_value(&emitter).unwrap();
    let restored: Emitter = serde_json::from_value(json).unwrap();
    assert_eq!(restored.live(), 2);
    assert_eq!(restored.slots(), emitter.slots());
    assert_eq!(restored.slots().len(), 3);
}
