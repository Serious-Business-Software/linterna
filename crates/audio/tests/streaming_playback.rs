//! The mixer plays streamed Ogg Vorbis sounds exactly as it plays decoded ones, and the player streams the sounds
//! its config picks while game events still decide what plays.

use audio::{
    AudioBackend, AudioConfig, AudioPlayer, Bus, MAX_STREAMS, Mixer, NullBackend, PlayParams,
    SoundData, StreamedSound, decode_ogg,
};
use game::Event;
use std::num::{NonZeroU8, NonZeroU32};
use std::sync::Arc;

fn ogg(rate: u32, channels: usize, frames: usize) -> Vec<u8> {
    let planar: Vec<Vec<f32>> = (0..channels)
        .map(|c| {
            (0..frames)
                .map(|i| 0.4 * (i as f32 * 0.031 * (c + 1) as f32).sin())
                .collect()
        })
        .collect();
    let mut enc = vorbis_enc::EncoderBuilder::new(
        NonZeroU32::new(rate).unwrap(),
        NonZeroU8::new(channels as u8).unwrap(),
        Vec::new(),
    )
    .stream_serial(3)
    .build()
    .unwrap();
    enc.encode_audio_block(&planar).unwrap();
    enc.finish().unwrap()
}

fn ev(kind: &'static str) -> Event {
    Event {
        kind,
        id: 0,
        value: 0,
    }
}

fn params(looping: bool) -> PlayParams {
    PlayParams {
        bus: Bus::Sfx,
        volume: 0.8,
        pan: -0.3,
        looping,
    }
}

fn render(m: &mut Mixer, frames: usize) -> Vec<f32> {
    let mut out = vec![0.0; frames * 2];
    for chunk in out.chunks_mut(512) {
        m.render_stereo(chunk);
    }
    out
}

fn assert_close(a: &[f32], b: &[f32]) {
    assert_eq!(a.len(), b.len());
    for (i, (x, y)) in a.iter().zip(b).enumerate() {
        assert!((x - y).abs() < 1e-4, "sample {i}: {x} vs {y}");
    }
}

#[test]
fn a_streamed_one_shot_sounds_like_the_decoded_sound() {
    for channels in [1, 2] {
        let bytes = ogg(22_050, channels, 9_000);
        let pcm = Arc::new(decode_ogg(&bytes).unwrap());
        let sound = Arc::new(StreamedSound::from_ogg(bytes).unwrap());
        let (mut decoded, mut streamed) = (Mixer::new(48_000), Mixer::new(48_000));
        decoded.play_one_shot(pcm, params(false));
        streamed.play_stream(sound.decoder(false).unwrap(), params(false));
        assert_eq!(streamed.active_streams(), 1);
        assert_eq!(streamed.active_voices(), 1);
        let frames = 9_000 * 48_000 / 22_050 + 600;
        assert_close(
            &render(&mut streamed, frames),
            &render(&mut decoded, frames),
        );
        assert_eq!(
            streamed.active_streams(),
            0,
            "the stream ends with the sound"
        );
    }
}

#[test]
fn streamed_music_loops_like_decoded_music_and_stops() {
    let bytes = ogg(44_100, 2, 6_000);
    let pcm = Arc::new(decode_ogg(&bytes).unwrap());
    let sound = Arc::new(StreamedSound::from_ogg(bytes).unwrap());
    let (mut decoded, mut streamed) = (Mixer::new(44_100), Mixer::new(44_100));
    decoded.play_music(pcm.clone(), 0.7);
    streamed.play_music_stream(sound.decoder(true).unwrap(), 0.7);
    assert_close(
        &render(&mut streamed, 6_000 * 4),
        &render(&mut decoded, 6_000 * 4),
    );
    assert_eq!(streamed.active_streams(), 1);
    streamed.play_music(pcm, 0.7);
    assert_eq!(
        streamed.active_streams(),
        0,
        "decoded music replaces streamed music"
    );
    streamed.play_music_stream(sound.decoder(true).unwrap(), 0.7);
    streamed.stop_music();
    assert_eq!(streamed.active_voices(), 0);
}

#[test]
fn the_mixer_holds_a_bounded_number_of_streams() {
    let sound = Arc::new(StreamedSound::from_ogg(ogg(22_050, 1, 30_000)).unwrap());
    let mut m = Mixer::new(48_000);
    for _ in 0..MAX_STREAMS * 2 {
        m.play_stream(sound.decoder(false).unwrap(), params(false));
    }
    assert_eq!(m.active_streams(), MAX_STREAMS);
    render(&mut m, 4_800);
    assert_eq!(m.active_streams(), MAX_STREAMS);
}

fn config(stream: &str) -> AudioConfig {
    AudioConfig::from_json(&format!(
        r#"{{"sounds":{{"short":"s.ogg","long":"l.ogg","named":"n.ogg","wave":"w.wav"}},
        "music":{{"sound":"long","volume":0.5}},
        "events":{{"hit":{{"sound":"named","bus":"music"}},"pop":{{"sound":"short"}}}},
        "stream":{stream}}}"#
    ))
    .unwrap()
}

fn wav(frames: usize) -> Vec<u8> {
    let spec = hound::WavSpec {
        channels: 1,
        sample_rate: 22_050,
        bits_per_sample: 16,
        sample_format: hound::SampleFormat::Int,
    };
    let mut cursor = std::io::Cursor::new(Vec::new());
    let mut w = hound::WavWriter::new(&mut cursor, spec).unwrap();
    for i in 0..frames {
        w.write_sample((i % 200) as i16 * 50).unwrap();
    }
    w.finalize().unwrap();
    cursor.into_inner()
}

fn loaded<B: AudioBackend>(backend: B) -> AudioPlayer<B> {
    let mut p = AudioPlayer::new(backend, config(r#"{"sounds":["named"],"longer_than":1.5}"#));
    p.load_sound_bytes("short", &ogg(22_050, 1, 22_050))
        .unwrap();
    p.load_sound_bytes("long", &ogg(22_050, 1, 44_100)).unwrap();
    p.load_sound_bytes("named", &ogg(22_050, 1, 2_000)).unwrap();
    p.load_sound_bytes("wave", &wav(22_050 * 3)).unwrap();
    p
}

#[test]
fn the_config_picks_which_sounds_stream() {
    let mut p = loaded(NullBackend::recording());
    assert!(p.is_streamed("named"), "named in stream.sounds");
    assert!(p.is_streamed("long"), "longer than stream.longer_than");
    assert!(!p.is_streamed("short"));
    assert!(!p.is_streamed("wave"), "WAV is always decoded");
    assert!(p.backend().recorded().is_empty());
    p.start_configured_music();
    assert_eq!(p.backend().music_playing(), Some("long"));
    p.handle_events(&[ev("hit"), ev("pop")], 0.0, 10.0);
    let played = p.backend().recorded();
    let names: Vec<&str> = played.iter().map(|c| c.sound.as_str()).collect();
    assert_eq!(names, ["long", "named", "short"]);
    assert_eq!(played[1].bus, Bus::Music);
    assert!(!played[1].looping && played[0].looping);
}

#[test]
fn defaults_stream_only_long_sounds_and_are_not_written_out() {
    let cfg = AudioConfig::from_json(r#"{"sounds":{"a":"a.ogg"}}"#).unwrap();
    assert!(cfg.stream.sounds.is_empty());
    assert_eq!(cfg.stream.longer_than, 10.0);
    assert!(!serde_json::to_string(&cfg).unwrap().contains("stream"));
    for bad in [
        r#"{"sounds":{"a":"a.ogg"},"stream":{"sounds":["b"]}}"#,
        r#"{"sounds":{"a":"a.ogg"},"stream":{"longer_than":-1}}"#,
        r#"{"sounds":{"a":"a.ogg"},"stream":{"loop":true}}"#,
    ] {
        assert!(AudioConfig::from_json(bad).is_err(), "{bad}");
    }
}

/// A backend that knows nothing of streams: it only keeps what it was asked to play.
#[derive(Default)]
struct Plain {
    one_shots: Vec<(String, usize)>,
    music: Vec<(String, usize)>,
}

impl AudioBackend for Plain {
    fn play_one_shot(&mut self, name: &str, sound: &Arc<SoundData>, _: PlayParams) {
        self.one_shots.push((name.into(), sound.frames()));
    }
    fn play_music(&mut self, name: &str, sound: &Arc<SoundData>, _: f32) {
        self.music.push((name.into(), sound.frames()));
    }
    fn stop_music(&mut self) {}
    fn set_volume(&mut self, _: Bus, _: f32) {}
    fn volume(&self, _: Bus) -> f32 {
        1.0
    }
}

#[test]
fn a_backend_that_cannot_stream_gets_the_whole_sound() {
    let mut p = loaded(Plain::default());
    p.start_configured_music();
    p.handle_events(&[ev("hit")], 0.0, 10.0);
    assert_eq!(p.backend().music, [("long".to_string(), 44_100)]);
    assert_eq!(p.backend().one_shots, [("named".to_string(), 2_000)]);
    let mut boxed: Box<dyn AudioBackend> = Box::new(NullBackend::recording());
    let sound = Arc::new(StreamedSound::from_ogg(ogg(22_050, 1, 500)).unwrap());
    boxed.play_stream("x", &sound, params(false));
    boxed.play_music_stream("y", &sound, 1.0);
}
