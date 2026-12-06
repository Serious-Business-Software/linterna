//! Verifies `play` opens an audio backend only when an audio config is present and unmuted.

use app::game_cmd::build_play_audio;
use app::registry::pong_audio_player;
use audio::{AudioBackend, NullBackend};
use std::cell::Cell;
use std::path::Path;

#[test]
fn play_opens_audio_device_only_when_configured_and_unmuted() {
    let opens = Cell::new(0usize);
    let opener = || -> Box<dyn AudioBackend> {
        opens.set(opens.get() + 1);
        Box::new(NullBackend::silent())
    };

    // No explicit audio file and no default game audio: must not open any device.
    let none = build_play_audio(None, None, false, opener).unwrap();
    assert!(none.is_none());
    assert_eq!(opens.get(), 0);

    // Muted with default game audio: must use silent backend without opening any device.
    let muted = build_play_audio(None, Some(pong_audio_player), true, opener).unwrap();
    assert!(muted.is_some());
    assert_eq!(opens.get(), 0);

    // Unreadable explicit audio config: must fail before opening any device.
    let missing = build_play_audio(
        Some(Path::new("/nonexistent/linterna_audio_missing.json")),
        None,
        false,
        opener,
    );
    assert!(missing.is_err());
    assert_eq!(opens.get(), 0);

    // Unmuted with a default game audio config: opens the backend once.
    let active = build_play_audio(None, Some(pong_audio_player), false, opener).unwrap();
    assert!(active.is_some());
    assert_eq!(opens.get(), 1);
}
