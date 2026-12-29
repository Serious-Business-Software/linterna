use linterna::d3::{DrawItem3d, DrawList3d};
use linterna::game::Game;
use samples::arena_3d::{Arena3d, Arena3dConfig};

#[test]
fn arena_draws_billboards_in_its_scene_config() {
    let mut config: serde_json::Value =
        serde_json::from_str(include_str!("../arena_3d.json")).unwrap();
    config["scene"]["nodes"]["billboard"] = serde_json::json!({
        "payload": { "kind": "Billboard", "sprite": "hero" }
    });
    let config: Arena3dConfig = serde_json::from_value(config).unwrap();
    let state = Arena3d::init(&config, 1).unwrap();
    let mut draws = DrawList3d::new();
    Arena3d::draw_3d(&state, &mut draws);

    assert_eq!(
        draws.items().iter().any(|(_, _, item)| {
            matches!(item, DrawItem3d::Billboard { sprite, .. } if sprite.name() == "hero")
        }),
        cfg!(feature = "d3"),
        "the configured billboard is drawn when Arena uses Scene3d"
    );
}
