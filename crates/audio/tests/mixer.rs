//! Pure-Rust stereo bus mixer, equal-power panning, and music looping tests.

use audio::{Bus, Mixer, PlayParams, SoundData, pan_from_world_x, pan_gains};
use std::sync::Arc;

#[test]
fn pan_from_world_x_and_equal_power_gains() {
    assert_eq!(pan_from_world_x(0.0, 0.0, 16.0), 0.0);
    assert_eq!(pan_from_world_x(-16.0, 0.0, 16.0), -1.0);
    assert_eq!(pan_from_world_x(32.0, 0.0, 16.0), 1.0);
    assert_eq!(pan_from_world_x(5.0, 0.0, 0.0), 0.0);
    assert_eq!(pan_from_world_x(f32::NAN, 0.0, 16.0), 0.0);

    let left = pan_gains(-1.0);
    assert!(
        (left[0] - 1.0).abs() < 1e-5 && left[1].abs() < 1e-5,
        "{left:?}"
    );

    let right = pan_gains(1.0);
    assert!(
        right[0].abs() < 1e-5 && (right[1] - 1.0).abs() < 1e-5,
        "{right:?}"
    );

    let center = pan_gains(0.0);
    let expected = std::f32::consts::FRAC_1_SQRT_2;
    assert!(
        (center[0] - expected).abs() < 1e-4 && (center[1] - expected).abs() < 1e-4,
        "{center:?}"
    );
}

#[test]
fn mixer_one_shot_finishes_and_pans_left_and_right() {
    let sound = Arc::new(SoundData::from_mono(48_000, vec![1.0; 8]).unwrap());
    let mut mixer = Mixer::new(48_000);

    mixer.play_one_shot(
        Arc::clone(&sound),
        PlayParams {
            bus: Bus::Sfx,
            volume: 1.0,
            pan: -1.0,
            looping: false,
        },
    );
    let mut buf = vec![0.0; 16];
    mixer.render_stereo(&mut buf);
    assert!(buf[0] > 0.9 && buf[1].abs() < 1e-5, "{:?}", &buf[..4]);
    assert_eq!(mixer.active_voices(), 0);

    let mut silence = vec![1.0; 8];
    mixer.render_stereo(&mut silence);
    assert!(silence.iter().all(|&s| s == 0.0), "{silence:?}");

    mixer.play_one_shot(
        sound,
        PlayParams {
            bus: Bus::Sfx,
            volume: 1.0,
            pan: 1.0,
            looping: false,
        },
    );
    let mut right_buf = vec![0.0; 16];
    mixer.render_stereo(&mut right_buf);
    assert!(
        right_buf[0].abs() < 1e-5 && right_buf[1] > 0.9,
        "{:?}",
        &right_buf[..4]
    );
    assert_eq!(mixer.active_voices(), 0);
}

#[test]
fn mixer_bus_volumes_scale_sfx_and_music_independently() {
    let sfx = Arc::new(SoundData::from_mono(48_000, vec![1.0; 16]).unwrap());
    let music = Arc::new(SoundData::from_mono(48_000, vec![1.0; 8]).unwrap());
    let mut mixer = Mixer::new(48_000);

    mixer.set_volume(Bus::Master, 0.5);
    mixer.set_volume(Bus::Sfx, 0.5);
    mixer.set_volume(Bus::Music, 0.0);

    mixer.play_music(Arc::clone(&music), 1.0);
    let mut music_only = vec![0.0; 16];
    mixer.render_stereo(&mut music_only);
    assert!(music_only.iter().all(|&s| s == 0.0), "{music_only:?}");

    mixer.play_one_shot(
        sfx,
        PlayParams {
            bus: Bus::Sfx,
            volume: 1.0,
            pan: -1.0,
            looping: false,
        },
    );
    let mut sfx_buf = vec![0.0; 32];
    mixer.render_stereo(&mut sfx_buf);
    assert!((sfx_buf[0] - 0.25).abs() < 1e-5, "{:?}", &sfx_buf[..4]);

    mixer.set_volume(Bus::Music, 1.0);
    let mut loop_buf = vec![0.0; 64]; // 32 frames > 3 * 8 frames
    mixer.render_stereo(&mut loop_buf);
    let expected = 0.5 * std::f32::consts::FRAC_1_SQRT_2;
    for frame in loop_buf.chunks_exact(2) {
        assert!((frame[0] - expected).abs() < 1e-4, "{frame:?}");
        assert!((frame[1] - expected).abs() < 1e-4, "{frame:?}");
    }

    mixer.stop_music();
    let mut after_stop = vec![1.0; 16];
    mixer.render_stereo(&mut after_stop);
    assert!(after_stop.iter().all(|&s| s == 0.0), "{after_stop:?}");
}
