//! Verifies the web player attaches direct pointerdown/keydown canvas listeners that call resume().

use std::path::Path;
use web::AUDIO_UNLOCK_EVENTS;

#[test]
fn canvas_gesture_unlock_registers_pointerdown_and_keydown_resume() {
    assert_eq!(AUDIO_UNLOCK_EVENTS, &["pointerdown", "keydown"]);

    let src = std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("src/player.rs"))
        .expect("read web/src/player.rs");
    assert!(
        src.contains("AUDIO_UNLOCK_EVENTS")
            && src.contains("add_event_listener_with_callback")
            && src.contains("ctx.resume()"),
        "web player must attach direct pointerdown/keydown listeners on canvas calling ctx.resume()"
    );
}
