//! Config-driven event audio, AudioPlayer, and NullBackend tests.

use audio::{AudioConfig, AudioError, AudioPlayer, Bus, NullBackend};
use game::Event;
use game::replay::EventRecord;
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
fn config_validates_missing_sound_references_and_unknown_fields() {
    let bad_ev = r#"{"sounds":{},"events":{"hit":{"sound":"missing"}}}"#;
    assert!(matches!(
        AudioConfig::from_json(bad_ev).unwrap_err(),
        AudioError::Config(_)
    ));

    let bad_music = r#"{"sounds":{},"music":{"sound":"missing"}}"#;
    assert!(matches!(
        AudioConfig::from_json(bad_music).unwrap_err(),
        AudioError::Config(_)
    ));

    let bad_vol = r#"{"volumes":{"master":1.5,"music":1.0,"sfx":1.0}}"#;
    assert!(matches!(
        AudioConfig::from_json(bad_vol).unwrap_err(),
        AudioError::Config(_)
    ));

    let unknown = r#"{"extra_key":true}"#;
    let err = AudioConfig::from_json(unknown).unwrap_err();
    assert!(matches!(err, AudioError::Config(_)), "{err:?}");
    assert!(err.to_string().contains("extra_key"), "{err}");
}

#[test]
fn events_trigger_configured_sounds_with_pan_by_id_and_override_pos() {
    let cfg = AudioConfig::from_json(
        r#"{
            "sounds": {"paddle_hit": "paddle_hit.wav"},
            "events": {
                "paddle_hit": {
                    "sound": "paddle_hit",
                    "bus": "sfx",
                    "volume": 0.8,
                    "pan_by_id": {"0": -15.0, "1": 15.0}
                }
            }
        }"#,
    )
    .unwrap();

    let mut player = AudioPlayer::new(NullBackend::recording(), cfg);
    player.load_sound_bytes("paddle_hit", &tiny_wav()).unwrap();

    let events = [
        Event {
            kind: "paddle_hit",
            id: 0,
            value: 0,
        },
        Event {
            kind: "paddle_hit",
            id: 1,
            value: 0,
        },
    ];
    player.handle_events(&events, 0.0, 16.0);
    let rec = player.backend().recorded();
    assert_eq!(rec.len(), 2);
    assert_eq!(rec[0].sound, "paddle_hit");
    assert_eq!(rec[0].bus, Bus::Sfx);
    assert!((rec[0].pan - (-15.0 / 16.0)).abs() < 1e-5, "{:?}", rec[0]);
    assert!((rec[1].pan - (15.0 / 16.0)).abs() < 1e-5, "{:?}", rec[1]);

    player.backend_mut().clear_recorded();
    player.handle_events_with_pos(&events[..1], 0.0, 16.0, |_| Some(8.0));
    let rec = player.backend().recorded();
    assert_eq!(rec.len(), 1);
    assert!((rec[0].pan - 0.5).abs() < 1e-5, "{:?}", rec[0]);
}

#[test]
fn replay_event_records_reproduce_identical_audio() {
    let cfg = AudioConfig::from_json(
        r#"{
            "sounds": {"paddle_hit": "paddle_hit.wav"},
            "events": {
                "paddle_hit": {
                    "sound": "paddle_hit",
                    "pan_by_id": {"0": -15.0, "1": 15.0}
                }
            }
        }"#,
    )
    .unwrap();
    let wav = tiny_wav();
    let events = [
        Event {
            kind: "paddle_hit",
            id: 0,
            value: 1,
        },
        Event {
            kind: "paddle_hit",
            id: 1,
            value: 2,
        },
    ];
    let records: Vec<EventRecord> = events.iter().map(EventRecord::from).collect();

    let mut live = AudioPlayer::new(NullBackend::recording(), cfg.clone());
    live.load_sound_bytes("paddle_hit", &wav).unwrap();
    live.handle_events(&events, 0.0, 16.0);

    let mut replayed = AudioPlayer::new(NullBackend::recording(), cfg);
    replayed.load_sound_bytes("paddle_hit", &wav).unwrap();
    replayed.handle_event_records(&records, 0.0, 16.0);

    assert_eq!(replayed.backend().recorded(), live.backend().recorded());
}

#[test]
fn unmapped_events_are_ignored_and_music_starts_on_music_bus() {
    let cfg = AudioConfig::from_json(
        r#"{
            "sounds": {"theme": "theme.wav"},
            "music": {"sound": "theme", "volume": 0.6}
        }"#,
    )
    .unwrap();
    let mut player = AudioPlayer::new(NullBackend::recording(), cfg);
    player.load_sound_bytes("theme", &tiny_wav()).unwrap();

    player.handle_events(
        &[Event {
            kind: "other",
            id: 0,
            value: 0,
        }],
        0.0,
        16.0,
    );
    assert!(player.backend().recorded().is_empty());

    player.start_configured_music();
    assert_eq!(player.backend().music_playing(), Some("theme"));
    let rec = player.backend().recorded();
    assert_eq!(rec.len(), 1);
    assert_eq!(rec[0].sound, "theme");
    assert_eq!(rec[0].bus, Bus::Music);
    assert!(rec[0].looping);
    assert!((rec[0].volume - 0.6).abs() < 1e-5);

    player.stop_music();
    assert_eq!(player.backend().music_playing(), None);
}
