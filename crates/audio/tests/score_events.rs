use audio::{AudioCommand, AudioConfig, AudioPlayer, NullBackend, ScoreMode};
use game::Event;
#[test]
fn unsupported_backend_crossfades_first_stem() {
    let config=AudioConfig::from_json(r#"{"sounds":{"a":"a","b":"b"},"score":{"bpm":60,"beats_per_bar":2,"start":"a","sections":{"a":{"bars":1,"layers":[{"sound":"a"}]},"b":{"bars":1,"layers":[{"sound":"b"}]}},"cues":{"win":{"section":"b","when":"bar"}}}}"#).unwrap();
    let mut p = AudioPlayer::new(NullBackend::recording(), config);
    let mut bytes = std::io::Cursor::new(Vec::new());
    let mut writer = hound::WavWriter::new(
        &mut bytes,
        hound::WavSpec {
            channels: 1,
            sample_rate: 8000,
            bits_per_sample: 16,
            sample_format: hound::SampleFormat::Int,
        },
    )
    .unwrap();
    writer.write_sample(120i16).unwrap();
    writer.finalize().unwrap();
    for name in ["a", "b"] {
        p.load_sound_bytes(name, bytes.get_ref()).unwrap();
    }
    p.start_configured_music();
    assert_eq!(p.score_mode(), Some(ScoreMode::Crossfade));
    assert_eq!(p.backend().music_playing(), Some("a"));
    p.handle_events(
        &[Event {
            kind: "win",
            id: 0,
            value: 0,
        }],
        0.,
        1.,
    );
    assert_eq!(
        p.backend().commands().last(),
        Some(&AudioCommand::CrossfadeMusic {
            sound: "b".into(),
            seconds: 0.25
        })
    );
    p.stop_music();
    assert_eq!(p.score_mode(), None);
}
