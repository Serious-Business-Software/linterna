//! A game switches music and stops sounds from `tick` with ordinary events: `music_events` crossfade to a track,
//! `stop_events` stop a sound or fade out a bus, and both work from a replay's event records too.

use audio::{AudioCommand, AudioConfig, AudioError, AudioPlayer, Bus, NullBackend};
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

const CONFIG: &str = r#"{
  "sounds": { "title": "t.wav", "caves": "c.wav", "lost": "l.wav", "hum": "h.wav" },
  "music": { "sound": "title" },
  "events": { "lost": { "sound": "lost" } },
  "music_events": { "enter_caves": { "sound": "caves", "volume": 0.6, "fade": 1.5 } },
  "stop_events": {
    "lost": { "bus": "music", "fade": 0.5 },
    "quiet": { "sound": "hum" }
  }
}"#;

fn player() -> AudioPlayer<NullBackend> {
    let config = AudioConfig::from_json(CONFIG).unwrap();
    let mut player = AudioPlayer::new(NullBackend::recording(), config);
    for name in ["title", "caves", "lost", "hum"] {
        player.load_sound_bytes(name, &tiny_wav()).unwrap();
    }
    player.start_configured_music();
    player
}

fn event(kind: &'static str) -> Event {
    Event {
        kind,
        id: 0,
        value: 0,
    }
}

#[test]
fn an_event_crossfades_to_another_track() {
    let mut player = player();
    assert_eq!(player.backend().music_playing(), Some("title"));
    player.handle_events(&[event("enter_caves")], 0.0, 10.0);
    assert_eq!(player.backend().music_playing(), Some("caves"));
    let last = player.backend().recorded().last().unwrap().clone();
    assert_eq!((last.sound.as_str(), last.bus), ("caves", Bus::Music));
    assert!(last.looping && (last.volume - 0.6).abs() < 1e-6);
    assert_eq!(
        player.backend().commands(),
        [AudioCommand::CrossfadeMusic {
            sound: "caves".into(),
            seconds: 1.5
        }]
    );
}

#[test]
fn an_event_fades_the_music_bus_before_its_own_sound_plays() {
    let mut player = player();
    player.handle_events(&[event("lost")], 0.0, 10.0);
    assert_eq!(player.backend().music_playing(), None);
    assert_eq!(
        player.backend().commands(),
        [AudioCommand::FadeBus {
            bus: Bus::Music,
            seconds: 0.5
        }]
    );
    assert_eq!(player.backend().recorded().last().unwrap().sound, "lost");
}

#[test]
fn an_event_stops_one_sound_and_replays_obey_the_same_events() {
    let mut player = player();
    let records = [EventRecord {
        kind: "quiet".into(),
        id: 0,
        value: 0,
    }];
    player.handle_event_records(&records, 0.0, 10.0);
    assert_eq!(
        player.backend().commands(),
        [AudioCommand::StopSound {
            sound: "hum".into()
        }]
    );
    player.stop_sound("not loaded");
    player.crossfade_music("not loaded", 1.0, 1.0);
    assert_eq!(player.backend().commands().len(), 1);
}

#[test]
fn music_and_stop_events_are_checked() {
    let bad = [
        r#"{"music_events":{"x":{"sound":"missing"}}}"#,
        r#"{"sounds":{"a":"a.wav"},"music_events":{"x":{"sound":"a","fade":-1}}}"#,
        r#"{"sounds":{"a":"a.wav"},"music_events":{"x":{"sound":"a","volume":2}}}"#,
        r#"{"stop_events":{"x":{}}}"#,
        r#"{"sounds":{"a":"a.wav"},"stop_events":{"x":{"sound":"a","bus":"music"}}}"#,
        r#"{"stop_events":{"x":{"sound":"missing"}}}"#,
        r#"{"stop_events":{"x":{"bus":"sfx","fade":"slow"}}}"#,
    ];
    for text in bad {
        assert!(
            matches!(AudioConfig::from_json(text), Err(AudioError::Config(_))),
            "{text}"
        );
    }
    let good = AudioConfig::from_json(r#"{"stop_events":{"x":{"bus":"sfx"}}}"#).unwrap();
    assert_eq!(good.stop_events["x"].fade, 0.0);
}
