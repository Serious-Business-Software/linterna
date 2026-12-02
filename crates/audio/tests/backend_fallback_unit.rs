//! Unit tests for audio backend fallback, `LINTERNA_NO_DEVICES` parsing, and `NullBackend` with no real devices.

use audio::{
    AudioBackend, AudioError, Bus, NullBackend, PlayParams, SoundData, backend_or_silent,
    devices_disabled_value,
};
use std::sync::Arc;

#[test]
fn devices_disabled_value_parses_env_values() {
    assert!(!devices_disabled_value(None));
    assert!(!devices_disabled_value(Some("")));
    assert!(!devices_disabled_value(Some("0")));
    assert!(devices_disabled_value(Some("1")));
    assert!(devices_disabled_value(Some("true")));
}

#[test]
fn backend_or_silent_keeps_ok_and_falls_back_on_err() {
    let mut kept = backend_or_silent(Ok(Box::new(NullBackend::recording())));
    kept.set_volume(Bus::Master, 0.7);
    assert!((kept.volume(Bus::Master) - 0.7).abs() < 1e-5);

    let mut fallback = backend_or_silent(Err(AudioError::Device("no hardware".into())));
    fallback.set_volume(Bus::Master, 0.6);
    fallback.set_volume(Bus::Music, 0.4);
    fallback.set_volume(Bus::Sfx, 0.8);
    assert!((fallback.volume(Bus::Master) - 0.6).abs() < 1e-5);
    assert!((fallback.volume(Bus::Music) - 0.4).abs() < 1e-5);
    assert!((fallback.volume(Bus::Sfx) - 0.8).abs() < 1e-5);

    let sound = Arc::new(SoundData::from_mono(22_050, vec![0.0; 64]).unwrap());
    fallback.unlock();
    fallback.play_one_shot(
        "beep",
        &sound,
        PlayParams {
            bus: Bus::Sfx,
            volume: 0.5,
            pan: 0.25,
            looping: false,
        },
    );
    fallback.play_music("theme", &sound, 0.3);
    fallback.stop_music();
}

#[test]
fn null_backend_silent_and_recording_behave_deterministically() {
    let sound = Arc::new(SoundData::from_mono(22_050, vec![0.25; 32]).unwrap());

    let mut silent = NullBackend::silent();
    silent.play_one_shot(
        "hit",
        &sound,
        PlayParams {
            bus: Bus::Sfx,
            volume: 0.9,
            pan: -0.5,
            looping: false,
        },
    );
    silent.play_music("bgm", &sound, 0.5);
    assert!(silent.recorded().is_empty());
    assert_eq!(silent.music_playing(), None);

    let mut rec = NullBackend::recording();
    rec.play_one_shot(
        "hit",
        &sound,
        PlayParams {
            bus: Bus::Sfx,
            volume: 0.9,
            pan: -0.5,
            looping: false,
        },
    );
    rec.play_music("bgm", &sound, 0.5);
    assert_eq!(rec.recorded().len(), 2);
    assert_eq!(rec.music_playing(), Some("bgm"));
    rec.stop_music();
    assert_eq!(rec.music_playing(), None);
    rec.clear_recorded();
    assert!(rec.recorded().is_empty());
}
