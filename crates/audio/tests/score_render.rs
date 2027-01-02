use audio::{AudioConfig, AudioPlayer, RenderBackend, ScoreMode};
use game::{Event, replay::EventRecord};
#[test]
fn live_and_replay_render_identical_changes() {
    let cfg=AudioConfig::from_json(r#"{"sounds":{"tone":"tone.wav"},"score":{"bpm":120,"beats_per_bar":2,"start":"a","intensity":"danger","fade_seconds":0.25,"sections":{"a":{"bars":1,"layers":[{"sound":"tone","gain":[0,1]}]},"b":{"bars":1,"layers":[{"sound":"tone","gain":[0.25,0.25]}]}},"cues":{"change":{"section":"b","when":"bar"}}}}"#).unwrap();
    let mut wav = std::io::Cursor::new(Vec::new());
    let mut w = hound::WavWriter::new(
        &mut wav,
        hound::WavSpec {
            channels: 1,
            sample_rate: 8,
            bits_per_sample: 16,
            sample_format: hound::SampleFormat::Int,
        },
    )
    .unwrap();
    for _ in 0..8 {
        w.write_sample(16384i16).unwrap();
    }
    w.finalize().unwrap();
    let events = [
        Event {
            kind: "danger",
            id: 0,
            value: 80,
        },
        Event {
            kind: "change",
            id: 1,
            value: 0,
        },
    ];
    let render = |replay: bool| {
        let mut p = AudioPlayer::new(RenderBackend::new(8), cfg.clone());
        p.load_sound_bytes("tone", wav.get_ref()).unwrap();
        assert_eq!(p.start_score().unwrap(), ScoreMode::Synchronized);
        let mut out = [0.; 24];
        p.backend_mut().render_stereo(&mut out[..4]);
        if replay {
            p.handle_event_records(
                &events.iter().map(EventRecord::from).collect::<Vec<_>>(),
                0.,
                1.,
            );
        } else {
            p.handle_events(&events, 0., 1.);
        }
        p.backend_mut().render_stereo(&mut out[4..]);
        out
    };
    let out = render(false);
    assert_eq!(out, render(true));
    assert_eq!(out[..6], [0.; 6]);
    assert!((out[6] / out[8] - 0.5).abs() < 1e-5);
    assert!((out[14] / out[16] - 3.2).abs() < 1e-5);
    assert!(out[16] > 0.);
}
