use game::{ConfigError, Game};
use playground::{Playground, PlaygroundConfig, Scene};

fn rejected(config: &PlaygroundConfig, field: &str) -> String {
    if let Err(ConfigError::Invalid {
        field: got,
        problem,
    }) = Playground::init(config, 1)
    {
        assert_eq!(got, field);
        problem
    } else {
        panic!("expected {field} to be rejected");
    }
}

fn with(field: &str, value: i32) -> PlaygroundConfig {
    let mut config = PlaygroundConfig::default();
    match field {
        "gravity" => config.gravity = value,
        "bounciness" => config.bounciness = value,
        "friction" => config.friction = value,
        "ball_speed" => config.ball_speed = value,
        "step_height" => config.step_height = value,
        other => panic!("unknown field {other}"),
    }
    config
}

#[test]
fn the_default_json_is_the_default_config() {
    let text = include_str!("../playground.json");
    let loaded: PlaygroundConfig = serde_json::from_str(text).unwrap();
    let default = PlaygroundConfig::default();
    assert_eq!(loaded.scene, Scene::Drop);
    assert_eq!(loaded.gravity, default.gravity);
    assert_eq!(loaded.bounciness, default.bounciness);
    assert_eq!(loaded.friction, default.friction);
    assert_eq!(loaded.ball_speed, default.ball_speed);
    assert_eq!(loaded.step_height, default.step_height);
    assert_eq!(loaded.gravity, 10);
    assert_eq!(loaded.bounciness, 60);
    assert_eq!(loaded.friction, 40);
    assert_eq!(loaded.ball_speed, 40);
    assert_eq!(loaded.step_height, 10);
}

#[test]
fn every_range_bound_is_accepted_and_one_past_each_is_rejected_with_its_range() {
    for (field, min, max) in [
        ("gravity", 0, 30),
        ("bounciness", 0, 100),
        ("friction", 0, 100),
        ("ball_speed", 0, 200),
        ("step_height", 0, 20),
    ] {
        for value in [min, max] {
            let config = with(field, value);
            assert!(
                Playground::init(&config, 1).is_ok(),
                "{field} {value} should pass"
            );
        }
        for value in [min - 1, max + 1] {
            let problem = rejected(&with(field, value), field);
            assert!(problem.contains(&min.to_string()), "{problem}");
            assert!(problem.contains(&max.to_string()), "{problem}");
        }
    }
}

#[test]
fn the_bullet_scene_is_parsed_but_rejected_with_the_tile_map_reason() {
    let config = PlaygroundConfig {
        scene: Scene::Bullet,
        ..PlaygroundConfig::default()
    };
    let problem = rejected(&config, "scene");
    assert!(problem.contains("tile maps"), "{problem}");
}
