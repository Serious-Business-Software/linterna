use game::Game;
use physics::{FIXED_REVISION_LATEST, fixed_backend_id, fixed_backend_id_latest};
use playground::{Playground, PlaygroundConfig, Scene};

const SCENES: [Scene; 6] = [
    Scene::Drop,
    Scene::Bounce,
    Scene::Slide,
    Scene::Stack,
    Scene::Bullet,
    Scene::Walker,
];

fn config(scene: Scene, physics_revision: u32) -> PlaygroundConfig {
    PlaygroundConfig {
        scene,
        physics_revision,
        ..PlaygroundConfig::default()
    }
}

#[test]
fn new_playground_worlds_run_on_the_latest_fixed_revision() {
    let default = PlaygroundConfig::default();
    assert_eq!(default.physics_revision, FIXED_REVISION_LATEST);
    let shipped: PlaygroundConfig =
        serde_json::from_str(include_str!("../playground.json")).unwrap();
    assert_eq!(shipped.physics_revision, FIXED_REVISION_LATEST);
    for scene in SCENES {
        let state = Playground::init(&config(scene, default.physics_revision), 3).unwrap();
        assert_eq!(state.world.id(), &fixed_backend_id_latest(), "{scene:?}");
    }
}

#[test]
fn a_config_recorded_without_the_field_keeps_revision_one() {
    let recorded = r#"{"scene":"stack","gravity":10,"bounciness":60,"friction":40,"ball_speed":40,"step_height":10}"#;
    let parsed: PlaygroundConfig = serde_json::from_str(recorded).unwrap();
    assert_eq!(parsed.physics_revision, 1);
    let state = Playground::init(&parsed, 3).unwrap();
    assert_eq!(state.world.id(), &fixed_backend_id());
}

#[test]
fn unknown_physics_revisions_are_refused() {
    for revision in [0, FIXED_REVISION_LATEST + 1] {
        let err = Playground::init(&config(Scene::Drop, revision), 3)
            .err()
            .expect("an unknown revision must be refused");
        assert!(format!("{err:?}").contains("physics_revision"), "{err:?}");
    }
}
