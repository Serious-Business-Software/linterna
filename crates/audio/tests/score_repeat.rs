use audio::{AudioConfig, AudioPlayer, NullBackend, SoundData, score::ScorePlayer};
use game::Event;
fn config() -> AudioConfig {
    AudioConfig::from_json(r#"{"sounds":{"a":"a","b":"b","c":"c"},"score":{"start":"a","bpm":60,"beats_per_bar":2,
"sections":{"a":{"bars":1,"layers":[{"sound":"a"}]},"b":{"bars":1,"layers":[{"sound":"b"}]},"c":{"bars":1,"layers":[{"sound":"c"}]}},
"cues":{"stay":{"section":"a"},"go":{"section":"b","bridge":"c"},"direct":{"section":"b"},"ping":{"section":"a","stinger":"c"}}}}"#).unwrap()
}
fn player() -> ScorePlayer {
    let bank = [("a", 0.1), ("b", 0.3), ("c", 0.5)]
        .into_iter()
        .map(|(s, x)| {
            (
                s.to_owned(),
                SoundData::from_mono(4, vec![x, x, x, x, x + 0.05, x, x, x])
                    .unwrap()
                    .into(),
            )
        })
        .collect();
    ScorePlayer::new(&config().score.unwrap(), &bank).unwrap()
}
#[test]
fn repeated_cue_does_not_restart_bridge_or_destination() {
    let mut p = player();
    for expected in [0.1, 0.5, 0.55, 0.3, 0.35, 0.3, 0.35] {
        p.cue("go");
        let mut out = [0.; 8];
        p.mix(&mut out, 4, 1.);
        assert!((out[0] - expected).abs() < 1e-6, "{out:?}");
    }
}
#[test]
fn current_destination_cancels_pending_but_keeps_stinger() {
    let mut p = player();
    p.cue("direct");
    p.cue("ping");
    let mut out = [0.; 10];
    p.mix(&mut out, 4, 1.);
    assert!((out[8] - 0.65).abs() < 1e-6);
}
#[test]
fn fallback_switches_once_per_destination() {
    let mut p = AudioPlayer::new(NullBackend::recording(), config());
    let mut buf = std::io::Cursor::new(Vec::new());
    let mut wav = hound::WavWriter::new(
        &mut buf,
        hound::WavSpec {
            channels: 1,
            sample_rate: 8000,
            bits_per_sample: 16,
            sample_format: hound::SampleFormat::Int,
        },
    )
    .unwrap();
    wav.write_sample(100i16).unwrap();
    wav.finalize().unwrap();
    for s in ["a", "b", "c"] {
        p.load_sound_bytes(s, buf.get_ref()).unwrap();
    }
    p.start_score().unwrap();
    for kind in ["stay", "go", "go", "direct", "stay", "stay"] {
        p.handle_events(
            &[Event {
                kind,
                id: 0,
                value: 0,
            }],
            0.,
            1.,
        );
    }
    assert_eq!(p.backend().commands().len(), 2);
}
