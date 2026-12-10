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

/// A backend that plays into a `Mixer` rendered by hand, the way the desktop backend's callback does.
struct MixerBackend(audio::Mixer);

impl audio::AudioBackend for MixerBackend {
    fn play_one_shot(
        &mut self,
        _: &str,
        sound: &std::sync::Arc<audio::SoundData>,
        p: audio::PlayParams,
    ) {
        self.0.play_one_shot(std::sync::Arc::clone(sound), p);
    }
    fn play_music(&mut self, _: &str, sound: &std::sync::Arc<audio::SoundData>, volume: f32) {
        self.0.play_music(std::sync::Arc::clone(sound), volume);
    }
    fn stop_music(&mut self) {
        self.0.stop_music();
    }
    fn set_volume(&mut self, bus: Bus, volume: f32) {
        self.0.set_volume(bus, volume);
    }
    fn volume(&self, bus: Bus) -> f32 {
        self.0.volume(bus)
    }
    fn stop_sound(&mut self, _: &str, sound: &std::sync::Arc<audio::SoundData>) {
        self.0.stop_sound(sound);
    }
    fn fade_sound(&mut self, _: &str, sound: &std::sync::Arc<audio::SoundData>, seconds: f32) {
        self.0.fade_sound(sound, seconds);
    }
    fn fade_bus(&mut self, bus: Bus, seconds: f32) {
        self.0.fade_bus(bus, seconds);
    }
}

#[test]
fn a_looping_event_plays_until_an_event_stops_it() {
    let config = AudioConfig::from_json(
        r#"{
  "sounds": { "hum": "h.wav", "lost": "l.wav" },
  "events": {
    "hum": { "sound": "hum", "looping": true, "stop_on": ["quiet", "lost"] },
    "lost": { "sound": "lost" }
  }
}"#,
    )
    .unwrap();
    assert!(config.events["hum"].looping && !config.events["lost"].looping);
    let mut player = AudioPlayer::new(MixerBackend(audio::Mixer::new(22_050)), config);
    for name in ["hum", "lost"] {
        player.load_sound_bytes(name, &tiny_wav()).unwrap();
    }
    let mut out = vec![0.0; 2 * 64];
    player.handle_events(&[event("hum")], 0.0, 10.0);
    player.handle_events(&[event("hum")], 0.0, 10.0);
    player.backend_mut().0.render_stereo(&mut out);
    // The sound is four frames long: a one-shot would be over, the loop goes on, and the event again restarts it.
    assert_eq!(player.backend().0.active_voices(), 1);
    player.handle_events(&[event("lost")], 0.0, 10.0);
    player.backend_mut().0.render_stereo(&mut out);
    assert_eq!(player.backend().0.active_voices(), 0, "lost stops the hum");
    player.handle_events(&[event("hum")], 0.0, 10.0);
    player.handle_event_records(
        &[EventRecord {
            kind: "quiet".into(),
            id: 0,
            value: 0,
        }],
        0.0,
        10.0,
    );
    assert_eq!(
        player.backend().0.active_voices(),
        0,
        "so does a replayed quiet"
    );
    let mut recorder = AudioPlayer::new(
        NullBackend::recording(),
        AudioConfig::from_json(
            r#"{"sounds":{"hum":"h.wav"},"events":{"hum":{"sound":"hum","looping":true}}}"#,
        )
        .unwrap(),
    );
    recorder.load_sound_bytes("hum", &tiny_wav()).unwrap();
    recorder.handle_events(&[event("hum")], 0.0, 10.0);
    assert!(recorder.backend().recorded()[0].looping);
}

/// Loudest sample of `frames` frames of output.
fn peak(player: &mut AudioPlayer<MixerBackend>, frames: usize) -> f32 {
    let mut out = vec![0.0; 2 * frames];
    player.backend_mut().0.render_stereo(&mut out);
    out.iter().fold(0.0, |m, s| m.max(s.abs()))
}

#[test]
fn a_stop_event_fades_one_track_and_leaves_the_rest_of_the_music_bus() {
    let config = AudioConfig::from_json(
        r#"{
  "sounds": { "title": "t.wav", "sting": "s.wav" },
  "music": { "sound": "title" },
  "events": { "sting": { "sound": "sting", "bus": "music", "looping": true } },
  "stop_events": { "stage": { "sound": "title", "fade": 0.01 } }
}"#,
    )
    .unwrap();
    let mut player = AudioPlayer::new(MixerBackend(audio::Mixer::new(22_050)), config);
    for name in ["title", "sting"] {
        player.load_sound_bytes(name, &tiny_wav()).unwrap();
    }
    player.start_configured_music();
    player.handle_events(&[event("sting")], 0.0, 10.0);
    assert_eq!(
        player.backend().0.active_voices(),
        2,
        "the music and the sting"
    );
    player.handle_events(&[event("stage")], 0.0, 10.0);
    // A tenth of the fade in, the title still sounds; after it (220 frames), only the sting is left, at full level.
    let _ = peak(&mut player, 20);
    assert_eq!(player.backend().0.active_voices(), 2);
    let _ = peak(&mut player, 400);
    assert_eq!(player.backend().0.active_voices(), 1);
    assert!(peak(&mut player, 8) > 0.2, "the sting was not faded");
    let mut recorder = AudioPlayer::new(
        NullBackend::recording(),
        AudioConfig::from_json(
            r#"{"sounds":{"hum":"h.wav"},"stop_events":{"x":{"sound":"hum","fade":0.5}}}"#,
        )
        .unwrap(),
    );
    recorder.load_sound_bytes("hum", &tiny_wav()).unwrap();
    recorder.handle_events(&[event("x")], 0.0, 10.0);
    assert_eq!(
        recorder.backend().commands(),
        [AudioCommand::FadeSound {
            sound: "hum".into(),
            seconds: 0.5
        }]
    );
}
