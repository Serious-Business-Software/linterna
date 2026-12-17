//! Reloading a sound stops the copies still playing its old data (QW2-6a). Backends match playing voices to a sound
//! by its data, so without this a stop or a fade by name after a reload missed the copies started before it, and a
//! looping sound kept playing until restart.

use audio::{AudioBackend, Bus, PlayParams};
use audio::{AudioConfig, AudioPlayer, SoundData};
use game::Event;
use std::io::Cursor;
use std::sync::Arc;

fn wav(sample: i16) -> Vec<u8> {
    let mut buf = Vec::new();
    let spec = hound::WavSpec {
        channels: 1,
        sample_rate: 22_050,
        bits_per_sample: 16,
        sample_format: hound::SampleFormat::Int,
    };
    let mut w = hound::WavWriter::new(Cursor::new(&mut buf), spec).unwrap();
    for _ in 0..4 {
        w.write_sample(sample).unwrap();
    }
    w.finalize().unwrap();
    buf
}

/// Records the data each call was given, as the desktop mixer matches it.
#[derive(Default)]
struct ByData {
    played: Vec<Arc<SoundData>>,
    stopped: Vec<Arc<SoundData>>,
}

impl AudioBackend for ByData {
    fn play_one_shot(&mut self, _name: &str, sound: &Arc<SoundData>, _params: PlayParams) {
        self.played.push(sound.clone());
    }
    fn play_music(&mut self, _name: &str, sound: &Arc<SoundData>, _volume: f32) {
        self.played.push(sound.clone());
    }
    fn stop_music(&mut self) {}
    fn set_volume(&mut self, _bus: Bus, _volume: f32) {}
    fn volume(&self, _bus: Bus) -> f32 {
        1.0
    }
    fn stop_sound(&mut self, _name: &str, sound: &Arc<SoundData>) {
        self.stopped.push(sound.clone());
    }
}

#[test]
fn a_reload_stops_what_the_old_data_is_playing() {
    let config = r#"{"sounds": {"hum": "hum.wav"}, "events": {"hum": {"sound": "hum"}}}"#;
    let mut player = AudioPlayer::new(ByData::default(), AudioConfig::from_json(config).unwrap());
    player.load_sound_bytes("hum", &wav(100)).unwrap();
    let hum = Event {
        kind: "hum",
        id: 0,
        value: 0,
    };
    player.handle_events(&[hum], 0.0, 16.0);
    let old = player.backend().played[0].clone();

    player.load_sound_bytes("hum", &wav(200)).unwrap();
    assert!(
        player
            .backend()
            .stopped
            .iter()
            .any(|s| Arc::ptr_eq(s, &old)),
        "the copy playing the old data was stopped"
    );

    // Bytes that do not decode change nothing: the loaded sound stays and keeps playing.
    let before = player.backend().stopped.len();
    assert!(player.load_sound_bytes("hum", b"not a sound").is_err());
    assert_eq!(player.backend().stopped.len(), before);

    // After the reload, plays and stops by name use the new data.
    player.handle_events(&[hum], 0.0, 16.0);
    let new = player.backend().played[1].clone();
    assert!(!Arc::ptr_eq(&new, &old));
    player.stop_sound("hum");
    assert!(Arc::ptr_eq(player.backend().stopped.last().unwrap(), &new));
}
