//! VP-39: a registered game with clips and no sounds of its own still gets an audio player for them.

use audio::NullBackend;
use samples::video_demo::VideoDemo;
use web::{GameEntry, register, registered_audio_player};

#[test]
fn a_video_game_without_sounds_has_a_player() {
    register(GameEntry::new::<VideoDemo>("registered_clips", "{}"));
    let backend = Box::new(NullBackend::default());
    let player = registered_audio_player("registered_clips", backend);
    assert!(player.expect("clips have sound").is_ok());
}
