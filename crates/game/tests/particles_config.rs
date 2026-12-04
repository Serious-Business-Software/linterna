#![allow(clippy::field_reassign_with_default)]

use game::{Color, EmitterConfig};
use serde_json::json;

fn text(value: &str) -> String {
    value.to_string()
}

#[test]
fn the_default_config_validates_and_round_trips_as_strings() {
    let config = EmitterConfig::default();
    config.validate().unwrap();
    let value = serde_json::to_value(&config).unwrap();
    assert_eq!(value["spawn_rate"], "0.25");
    assert_eq!(value["colors"], json!(["Yellow", "Orange", "Red"]));
    let back: EmitterConfig = serde_json::from_value(value).unwrap();
    assert_eq!(back.spawn_rate, config.spawn_rate);
    assert_eq!(back.colors, config.colors);
}

#[test]
fn ranges_and_fixed_fields_are_checked() {
    let mut config = EmitterConfig::default();
    config.lifetime = [0, 1];
    assert!(config.validate().is_err());
    config = EmitterConfig::default();
    config.lifetime = [9, 3];
    assert!(config.validate().is_err());
    config = EmitterConfig::default();
    config.speed = [text("3"), text("1")];
    assert!(config.validate().is_err());
    config = EmitterConfig::default();
    config.direction = [text("0"), text("0")];
    assert!(config.validate().is_err());
    config = EmitterConfig::default();
    config.drag = text("1.5");
    assert!(config.validate().is_err());
    config = EmitterConfig::default();
    config.colors.clear();
    assert!(config.validate().is_err());
    config = EmitterConfig::default();
    config.cap = 0;
    assert!(config.validate().is_err());
    config = EmitterConfig::default();
    config.spawn_rate = text("fast");
    assert!(config.validate().is_err());
}

#[test]
fn the_size_pair_may_shrink_and_unknown_fields_are_rejected() {
    let mut config = EmitterConfig::default();
    config.size = [text("2"), text("0")];
    config.validate().unwrap();
    let value = serde_json::to_value(EmitterConfig::default()).unwrap();
    let mut object = value.as_object().unwrap().clone();
    object.insert("extra".into(), json!(1));
    assert!(serde_json::from_value::<EmitterConfig>(json!(object)).is_err());
    assert!(config.colors.contains(&Color::Red));
}
