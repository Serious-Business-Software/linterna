//! The web player runs the shared live input with every browser device adapter attached.

#[test]
fn the_player_drains_the_web_queue_into_shared_live_input() {
    let src = std::fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/player.rs"),
    )
    .expect("read web/src/player.rs");
    for needed in [
        "LiveInput",
        "DefaultResolver",
        "WebInput",
        "live_bindings",
        "WebGamepads",
        "CanvasTouch",
        "FieldListeners",
    ] {
        assert!(src.contains(needed), "player must use {needed}");
    }
    assert!(!src.contains("InputState"), "player must leave InputState");
    assert!(
        !src.contains("input_state"),
        "player must not import the legacy input module"
    );
}
