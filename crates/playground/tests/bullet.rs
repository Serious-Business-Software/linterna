use game::{ConfigError, Game};
use playground::{BULLET_OMITTED, Playground, PlaygroundConfig, Scene};

#[test]
fn the_bullet_scene_is_left_out_for_the_tile_map_reason() {
    let config = PlaygroundConfig {
        scene: Scene::Bullet,
        ..PlaygroundConfig::default()
    };
    if let Err(ConfigError::Invalid { field, problem }) = Playground::init(&config, 1) {
        assert_eq!(field, "scene");
        assert_eq!(problem, BULLET_OMITTED);
        assert!(problem.contains("tile maps"));
    } else {
        panic!("the bullet scene must not be playable");
    }
}
