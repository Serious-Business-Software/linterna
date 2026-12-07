//! Stopping, fading and crossfading reach streamed sounds too: streamed one-shots on a faded bus ramp to silence,
//! streamed music fades and crossfades both ways with decoded music, a streamed sound can be stopped, and the
//! player sends stops and crossfades for streamed sounds to the backend.

use audio::{
    AudioCommand, AudioConfig, AudioPlayer, Bus, MAX_STREAMS, Mixer, NullBackend, PlayParams,
    SoundData, StreamedSound,
};
use game::Event;
use std::num::{NonZeroU8, NonZeroU32};
use std::sync::Arc;

const RATE: u32 = 8_000;

/// A constant-level Ogg stream, `frames` long at `RATE`.
fn ogg(level: f32, frames: usize) -> Vec<u8> {
    let mut enc = vorbis_enc::EncoderBuilder::new(
        NonZeroU32::new(RATE).unwrap(),
        NonZeroU8::new(1).unwrap(),
        Vec::new(),
    )
    .stream_serial(5)
    .build()
    .unwrap();
    let tone: Vec<f32> = (0..frames)
        .map(|i| level * (i as f32 * 0.2).sin())
        .collect();
    enc.encode_audio_block(vec![tone]).unwrap();
    enc.finish().unwrap()
}

fn streamed(level: f32) -> Arc<StreamedSound> {
    Arc::new(StreamedSound::from_ogg(ogg(level, RATE as usize * 4)).unwrap())
}

fn on(bus: Bus) -> PlayParams {
    PlayParams {
        bus,
        volume: 1.0,
        pan: 0.0,
        looping: false,
    }
}

/// The loudest left sample in each tenth of `frames` rendered frames.
fn peaks(mixer: &mut Mixer, frames: usize) -> Vec<f32> {
    let mut buf = vec![0.0; frames * 2];
    mixer.render_stereo(&mut buf);
    buf.chunks(frames / 5)
        .map(|c| c.iter().step_by(2).fold(0.0f32, |m, s| m.max(s.abs())))
        .collect()
}

#[test]
fn fading_a_bus_fades_its_streamed_sounds_and_leaves_the_other_bus() {
    let (music, sfx) = (streamed(0.6), streamed(0.3));
    let mut mixer = Mixer::new(RATE);
    mixer.play_stream(music.decoder(false).unwrap(), on(Bus::Music));
    mixer.play_music_stream(music.decoder(true).unwrap(), 1.0);
    mixer.play_stream(sfx.decoder(false).unwrap(), on(Bus::Sfx));
    assert_eq!(mixer.active_streams(), 3);
    peaks(&mut mixer, 800);
    mixer.fade_bus(Bus::Music, 0.5);
    let fading = peaks(&mut mixer, 4_400);
    assert!(fading[0] > fading[6] && fading[6] > fading[9], "{fading:?}");
    let after = peaks(&mut mixer, 2_000);
    assert!(
        after.iter().all(|p| *p < 0.3),
        "only the effect is left: {after:?}"
    );
    assert!(
        after.iter().all(|p| *p > 0.1),
        "the effect still plays: {after:?}"
    );
    assert_eq!(mixer.active_streams(), 1, "the faded streams are dropped");
}

#[test]
fn a_zero_second_master_fade_stops_every_stream_at_once() {
    let s = streamed(0.5);
    let mut mixer = Mixer::new(RATE);
    mixer.play_music_stream(s.decoder(true).unwrap(), 1.0);
    mixer.play_stream(s.decoder(false).unwrap(), on(Bus::Sfx));
    mixer.fade_bus(Bus::Sfx, 0.0);
    assert_eq!(mixer.active_streams(), 1);
    mixer.fade_bus(Bus::Master, 0.0);
    assert_eq!(mixer.active_streams(), 0);
    assert!(peaks(&mut mixer, 100).iter().all(|p| *p == 0.0));
}

#[test]
fn stopping_a_streamed_sound_stops_its_voices_and_its_music_only() {
    let (a, b) = (streamed(0.5), streamed(0.25));
    let mut mixer = Mixer::new(RATE);
    mixer.play_stream(a.decoder(false).unwrap(), on(Bus::Sfx));
    mixer.play_stream(a.decoder(false).unwrap(), on(Bus::Sfx));
    mixer.play_stream(b.decoder(false).unwrap(), on(Bus::Sfx));
    mixer.play_music_stream(a.decoder(true).unwrap(), 1.0);
    assert_eq!(mixer.active_streams(), 4);
    mixer.stop_stream(&a);
    assert_eq!(mixer.active_streams(), 1);
    mixer.stop_stream(&streamed(0.5));
    assert_eq!(
        mixer.active_streams(),
        1,
        "another sound's data is not stopped"
    );
}

#[test]
fn streamed_and_decoded_music_crossfade_into_each_other() {
    let tune = streamed(0.6);
    let decoded = Arc::new(SoundData::from_mono(RATE, vec![0.2; RATE as usize * 4]).unwrap());
    let mut mixer = Mixer::new(RATE);
    mixer.play_music_stream(tune.decoder(true).unwrap(), 1.0);
    mixer.crossfade_music(Arc::clone(&decoded), 1.0, 0.5);
    assert_eq!(
        mixer.active_voices(),
        2,
        "the streamed music fades out beside the new"
    );
    let out = peaks(&mut mixer, 4_400);
    assert!(out[0] > 0.3 && out[9] < 0.2, "{out:?}");
    assert_eq!(mixer.active_streams(), 0);
    mixer.crossfade_music_stream(tune.decoder(true).unwrap(), 1.0, 0.5);
    assert_eq!(
        mixer.active_voices(),
        2,
        "the decoded music fades out beside the stream"
    );
    let out = peaks(&mut mixer, 4_400);
    assert!(out[0] < 0.2 && out[9] > 0.3, "the stream fades in: {out:?}");
    assert_eq!(mixer.active_voices(), 1);
    mixer.crossfade_music_stream(streamed(0.1).decoder(true).unwrap(), 1.0, 0.0);
    assert_eq!(
        mixer.active_streams(),
        1,
        "a zero-second crossfade switches at once"
    );
}

#[test]
fn a_fading_music_stream_counts_against_the_stream_limit() {
    let s = streamed(0.5);
    let mut mixer = Mixer::new(RATE);
    for _ in 0..MAX_STREAMS {
        mixer.play_stream(s.decoder(false).unwrap(), on(Bus::Sfx));
    }
    mixer.play_music_stream(s.decoder(true).unwrap(), 1.0);
    mixer.fade_bus(Bus::Music, 1.0);
    assert_eq!(mixer.active_streams(), MAX_STREAMS);
}

fn event(kind: &'static str) -> Event {
    Event {
        kind,
        id: 0,
        value: 0,
    }
}

#[test]
fn the_player_stops_and_crossfades_streamed_sounds() {
    let config = AudioConfig::from_json(
        r#"{
  "sounds": { "theme": "t.ogg", "caves": "c.ogg", "hum": "h.ogg" },
  "music": { "sound": "theme" },
  "music_events": { "enter_caves": { "sound": "caves", "volume": 0.5, "fade": 2 } },
  "stop_events": { "quiet": { "sound": "hum" } },
  "stream": { "longer_than": 1 }
}"#,
    )
    .unwrap();
    let mut player = AudioPlayer::new(NullBackend::recording(), config);
    for name in ["theme", "caves", "hum"] {
        player
            .load_sound_bytes(name, &ogg(0.5, RATE as usize * 2))
            .unwrap();
        assert!(player.is_streamed(name));
    }
    player.start_configured_music();
    player.handle_events(&[event("enter_caves"), event("quiet")], 0.0, 10.0);
    assert_eq!(player.backend().music_playing(), Some("caves"));
    let last = player.backend().recorded().last().unwrap().clone();
    assert_eq!((last.sound.as_str(), last.bus), ("caves", Bus::Music));
    assert!(last.looping && (last.volume - 0.5).abs() < 1e-6);
    assert_eq!(
        player.backend().commands(),
        [
            AudioCommand::CrossfadeMusic {
                sound: "caves".into(),
                seconds: 2.0
            },
            AudioCommand::StopSound {
                sound: "hum".into()
            }
        ]
    );
    player.stop_sound("caves");
    assert_eq!(player.backend().music_playing(), None);
}
