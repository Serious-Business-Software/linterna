//! Fading music out moves it among the one-shot voices; that path keeps the `MAX_VOICES` cap like any other one-shot
//! (QW2-4b, from the MX-7 review), dropping the oldest voice rather than growing.

use audio::{Bus, MAX_VOICES, Mixer, PlayParams, SoundData};
use std::sync::Arc;

fn sound() -> Arc<SoundData> {
    Arc::new(SoundData::from_mono(48_000, vec![0.25; 4_800]).unwrap())
}

fn full_mixer() -> Mixer {
    let mut mixer = Mixer::new(48_000);
    for _ in 0..MAX_VOICES {
        mixer.play_one_shot(
            sound(),
            PlayParams {
                bus: Bus::Sfx,
                volume: 1.0,
                pan: 0.0,
                looping: true,
            },
        );
    }
    assert_eq!(mixer.active_voices(), MAX_VOICES);
    mixer
}

#[test]
fn fade_music_keeps_the_cap() {
    let mut mixer = full_mixer();
    mixer.play_music(sound(), 1.0);
    mixer.fade_music(1.0);
    assert_eq!(mixer.active_voices(), MAX_VOICES);
    mixer.crossfade_music(sound(), 1.0, 1.0);
    mixer.crossfade_music(sound(), 1.0, 1.0);
    assert_eq!(
        mixer.active_voices(),
        MAX_VOICES + 1,
        "the one-shots stay capped beside the new music, which `active_voices` counts"
    );
}

#[test]
fn fade_sound_on_the_music_keeps_the_cap() {
    let mut mixer = full_mixer();
    let music = sound();
    mixer.play_music(music.clone(), 1.0);
    mixer.fade_sound(&music, 1.0);
    assert_eq!(mixer.active_voices(), MAX_VOICES);
}

#[test]
fn the_faded_music_is_the_newest_voice_so_it_is_stolen_last() {
    let mut mixer = full_mixer();
    let music = sound();
    mixer.play_music(music.clone(), 1.0);
    mixer.fade_music(1.0);
    // Every voice but one is replaced by a new one-shot; the faded music, pushed last, is the one that stays.
    for _ in 0..MAX_VOICES - 1 {
        mixer.play_one_shot(
            sound(),
            PlayParams {
                bus: Bus::Sfx,
                volume: 1.0,
                pan: 0.0,
                looping: true,
            },
        );
    }
    mixer.stop_sound(&music);
    assert_eq!(mixer.active_voices(), MAX_VOICES - 1);
}
