//! Platform audio backend opening and fallback verification.

use audio::{Bus, PlayParams, SoundData, open_default_backend};
use std::sync::Arc;

#[test]
fn open_default_backend_works_with_or_without_audio_device() {
    let mut backend = open_default_backend();
    backend.set_volume(Bus::Master, 0.8);
    backend.set_volume(Bus::Music, 0.5);
    backend.set_volume(Bus::Sfx, 0.75);

    assert!((backend.volume(Bus::Master) - 0.8).abs() < 1e-5);
    assert!((backend.volume(Bus::Music) - 0.5).abs() < 1e-5);
    assert!((backend.volume(Bus::Sfx) - 0.75).abs() < 1e-5);

    let sound = Arc::new(SoundData::from_mono(22_050, vec![0.0; 256]).unwrap());
    backend.unlock();
    backend.play_one_shot(
        "click",
        &sound,
        PlayParams {
            bus: Bus::Sfx,
            volume: 0.5,
            pan: -0.25,
            looping: false,
        },
    );
    backend.play_music("theme", &sound, 0.25);
    backend.stop_music();
}
