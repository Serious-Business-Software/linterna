//! Verifies Web Audio drops one-shots while the context is suspended (not running).

use audio::web_allows_one_shot;
use std::path::Path;

#[test]
fn web_one_shots_are_dropped_unless_context_is_running() {
    assert!(!web_allows_one_shot(false));
    assert!(web_allows_one_shot(true));

    let web_src = std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("src/web.rs"))
        .expect("read audio/src/web.rs");
    assert!(
        web_src.contains("web_allows_one_shot") && web_src.contains("AudioContextState::Running"),
        "WebBackend::play_one_shot must drop one-shots when AudioContext is not Running"
    );
}
