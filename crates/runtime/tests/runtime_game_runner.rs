//! The game loop's pure helpers reached through the runtime crate.

use fixed::{Fx, WorldPos};
use render::present::Camera;
use runtime::game_runner::{listener_x, title_text};

#[test]
fn the_title_shows_scores_only_when_there_are_two() {
    assert_eq!(
        title_text("pong", &serde_json::json!({"scores": [3, 5]})),
        "pong  3 : 5"
    );
    assert_eq!(title_text("pong", &serde_json::json!({"x": 1})), "pong");
    assert_eq!(
        title_text("pong", &serde_json::json!({"scores": [1]})),
        "pong"
    );
}

#[test]
fn the_listener_sits_at_the_camera_centre_in_world_units() {
    let at = |chunk: i32, local: i32| Camera {
        center: WorldPos {
            chunk: [chunk, 0],
            local: [Fx::from_int(local), Fx::ZERO],
        },
        half_extent_units: [16.0, 9.0],
    };
    assert!((listener_x(&at(0, 512)) - 512.0).abs() < 1e-4);
    assert!((listener_x(&at(1, 40)) - 1064.0).abs() < 1e-4);
}
