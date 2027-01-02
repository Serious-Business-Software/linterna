use audio::{AudioConfig, AudioPlayer, NullBackend, ScoreMode};
use game::Event;
#[test]
fn fallback_uses_an_audible_stem_at_start_and_on_change() {
    let cfg = AudioConfig::from_json(
        r#"{"sounds":{"a":"a","b":"b"},"score":{"bpm":120,"beats_per_bar":4,"start":"a","sections":{
"a":{"bars":1,"layers":[{"sound":"a","gain":[0,1]},{"sound":"b","gain":[0.4,0.2]}]},
"b":{"bars":1,"layers":[{"sound":"a","gain":[0,0.6]}]}},"cues":{"change":{"section":"b"}}}}"#,
    )
    .unwrap();
    let mut p = AudioPlayer::new(NullBackend::recording(), cfg);
    let mut bytes = std::io::Cursor::new(Vec::new());
    let mut w = hound::WavWriter::new(
        &mut bytes,
        hound::WavSpec {
            channels: 1,
            sample_rate: 8000,
            bits_per_sample: 16,
            sample_format: hound::SampleFormat::Int,
        },
    )
    .unwrap();
    w.write_sample(1000i16).unwrap();
    w.finalize().unwrap();
    for name in ["a", "b"] {
        p.load_sound_bytes(name, bytes.get_ref()).unwrap();
    }
    assert_eq!(p.start_score().unwrap(), ScoreMode::Crossfade);
    assert_eq!(p.backend().music_playing(), Some("b"));
    assert_eq!(p.backend().recorded().last().unwrap().volume, 0.4);
    p.handle_events(
        &[Event {
            kind: "change",
            id: 0,
            value: 0,
        }],
        0.,
        1.,
    );
    assert_eq!(p.backend().music_playing(), Some("a"));
    assert_eq!(p.backend().recorded().last().unwrap().volume, 0.6);
}
