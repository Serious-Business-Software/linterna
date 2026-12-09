//! Stopping and fading: a playing sound can be stopped, a bus faded to silence (the music bus with its music), and
//! the music crossfaded to another track. Backends that cannot fade fall back to stopping or switching at once.

use audio::{AudioBackend, AudioCommand, Bus, Mixer, NullBackend, PlayParams, SoundData};
use std::sync::Arc;

const RATE: u32 = 1000;

fn tone(level: f32) -> Arc<SoundData> {
    Arc::new(SoundData::from_mono(RATE, vec![level; 4000]).unwrap())
}

fn on(bus: Bus) -> PlayParams {
    PlayParams {
        bus,
        volume: 1.0,
        pan: 0.0,
        looping: false,
    }
}

/// Renders `frames` stereo frames and returns the left channel.
fn left(mixer: &mut Mixer, frames: usize) -> Vec<f32> {
    let mut buf = vec![0.0; frames * 2];
    mixer.render_stereo(&mut buf);
    buf.chunks(2).map(|f| f[0]).collect()
}

#[test]
fn a_stopped_sound_falls_silent_and_others_keep_playing() {
    let (a, b) = (tone(0.5), tone(0.25));
    let mut mixer = Mixer::new(RATE);
    mixer.play_one_shot(Arc::clone(&a), on(Bus::Sfx));
    mixer.play_one_shot(Arc::clone(&a), on(Bus::Sfx));
    mixer.play_one_shot(Arc::clone(&b), on(Bus::Sfx));
    assert_eq!(mixer.active_voices(), 3);
    mixer.stop_sound(&a);
    assert_eq!(mixer.active_voices(), 1);
    let out = left(&mut mixer, 10);
    let only_b = 0.25 * std::f32::consts::FRAC_1_SQRT_2;
    assert!(out.iter().all(|s| (s - only_b).abs() < 1e-4), "{out:?}");
}

#[test]
fn fading_a_bus_ramps_it_to_silence_and_leaves_the_other_bus() {
    let mut mixer = Mixer::new(RATE);
    mixer.play_one_shot(tone(1.0), on(Bus::Music));
    mixer.play_music(tone(1.0), 1.0);
    mixer.play_one_shot(tone(0.1), on(Bus::Sfx));
    mixer.fade_bus(Bus::Music, 0.1);
    let out = left(&mut mixer, 200);
    assert!(out[0] > out[50] && out[50] > out[90], "{:?}", &out[..100]);
    let sfx = 0.1 * std::f32::consts::FRAC_1_SQRT_2;
    assert!(out[150..].iter().all(|s| (s - sfx).abs() < 1e-4));
    assert_eq!(mixer.active_voices(), 1, "the faded voices are dropped");
    mixer.play_one_shot(tone(1.0), on(Bus::Music));
    assert!(
        left(&mut mixer, 1)[0] > 0.7,
        "a later sound plays at full volume"
    );
}

#[test]
fn a_zero_second_fade_stops_at_once_and_master_fades_everything() {
    let mut mixer = Mixer::new(RATE);
    mixer.play_music(tone(1.0), 1.0);
    mixer.play_one_shot(tone(1.0), on(Bus::Sfx));
    mixer.fade_bus(Bus::Sfx, 0.0);
    assert_eq!(mixer.active_voices(), 1);
    mixer.fade_bus(Bus::Master, 0.0);
    assert_eq!(mixer.active_voices(), 0);
    assert!(left(&mut mixer, 4).iter().all(|s| *s == 0.0));
}

#[test]
fn a_crossfade_trades_the_old_music_for_the_new() {
    let (old, new) = (tone(1.0), tone(0.5));
    let mut mixer = Mixer::new(RATE);
    mixer.play_music(Arc::clone(&old), 1.0);
    left(&mut mixer, 10);
    mixer.crossfade_music(Arc::clone(&new), 1.0, 0.1);
    assert_eq!(mixer.active_voices(), 2);
    let out = left(&mut mixer, 300);
    assert!(out[1] > out[60], "the old tune fades: {:?}", &out[..100]);
    let settled = 0.5 * std::f32::consts::FRAC_1_SQRT_2;
    assert!(out[200..].iter().all(|s| (s - settled).abs() < 1e-4));
    assert_eq!(mixer.active_voices(), 1);
    mixer.stop_sound(&new);
    assert_eq!(
        mixer.active_voices(),
        0,
        "stopping the music's sound stops the music"
    );
}

#[test]
fn a_recording_backend_keeps_stops_and_fades() {
    let mut backend = NullBackend::recording();
    let sound = tone(1.0);
    backend.play_music("title", &sound, 1.0);
    backend.crossfade_music("woods", &sound, 0.8, 1.5);
    assert_eq!(backend.music_playing(), Some("woods"));
    backend.fade_bus(Bus::Music, 0.5);
    assert_eq!(backend.music_playing(), None);
    backend.stop_sound("hum", &sound);
    assert_eq!(
        backend.commands(),
        [
            AudioCommand::CrossfadeMusic {
                sound: "woods".into(),
                seconds: 1.5
            },
            AudioCommand::FadeBus {
                bus: Bus::Music,
                seconds: 0.5
            },
            AudioCommand::StopSound {
                sound: "hum".into()
            },
        ]
    );
    let mut boxed: Box<dyn AudioBackend> = Box::new(NullBackend::recording());
    boxed.fade_bus(Bus::Sfx, 0.0);
}
