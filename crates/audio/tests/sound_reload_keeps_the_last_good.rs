//! Reloading a sound (QW2-3c): bytes that do not decode leave the loaded sound playing, so a half-saved file during
//! hot reload never silences it.

use audio::{AudioConfig, AudioPlayer, NullBackend};
use game::Event;
use std::io::Cursor;

fn tiny_wav() -> Vec<u8> {
    let mut buf = Vec::new();
    let spec = hound::WavSpec {
        channels: 1,
        sample_rate: 22_050,
        bits_per_sample: 16,
        sample_format: hound::SampleFormat::Int,
    };
    let mut w = hound::WavWriter::new(Cursor::new(&mut buf), spec).unwrap();
    for s in [0i16, 16_000, -16_000, 0] {
        w.write_sample(s).unwrap();
    }
    w.finalize().unwrap();
    buf
}

#[test]
fn bytes_that_do_not_decode_keep_the_loaded_sound() {
    let config = r#"{"sounds": {"hit": "hit.wav"}, "events": {"hit": {"sound": "hit"}}}"#;
    let mut player = AudioPlayer::new(
        NullBackend::recording(),
        AudioConfig::from_json(config).unwrap(),
    );
    player.load_sound_bytes("hit", &tiny_wav()).unwrap();
    let half_saved = &tiny_wav()[..10];
    assert!(player.load_sound_bytes("hit", half_saved).is_err());
    assert!(player.load_sound_bytes("hit", b"OggS and nothing").is_err());
    let hit = Event {
        kind: "hit",
        id: 0,
        value: 0,
    };
    player.handle_events(&[hit], 0.0, 16.0);
    let played: Vec<&str> = (player.backend().recorded().iter())
        .map(|c| c.sound.as_str())
        .collect();
    assert_eq!(played, ["hit"]);
}
