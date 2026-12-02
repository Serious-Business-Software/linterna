//! Real-time mixer guarantees: preallocated voices, stereo balance law, and fixed-size callback rendering.

use audio::desktop::{render_callback_buffer, scratch_len_for_config};
use audio::{Bus, MAX_VOICES, Mixer, PlayParams, SoundData, pan_gains, stereo_balance_gains};
use std::sync::{Arc, Mutex};

fn stereo_sound(sample_rate: u32, frames: usize, left: f32, right: f32) -> Arc<SoundData> {
    let mut samples = Vec::with_capacity(frames * 2);
    for _ in 0..frames {
        samples.push(left);
        samples.push(right);
    }
    Arc::new(SoundData {
        sample_rate,
        channels: 2,
        samples: Arc::from(samples),
    })
}

#[test]
fn voices_are_preallocated_and_capped_without_growing() {
    let mut mixer = Mixer::new(48_000);
    let initial_cap = mixer.voice_capacity();
    assert!(
        initial_cap >= MAX_VOICES,
        "expected capacity >= {MAX_VOICES}, got {initial_cap}"
    );

    let short = Arc::new(SoundData::from_mono(48_000, vec![0.05; 4]).unwrap());
    let long = Arc::new(SoundData::from_mono(48_000, vec![0.05; 32]).unwrap());
    let params = PlayParams {
        bus: Bus::Sfx,
        volume: 1.0,
        pan: 0.0,
        looping: false,
    };

    for i in 0..(MAX_VOICES + 20) {
        let s = if i % 2 == 0 { &short } else { &long };
        mixer.play_one_shot(Arc::clone(s), params);
    }
    assert_eq!(mixer.active_voices(), MAX_VOICES);
    assert_eq!(mixer.voice_capacity(), initial_cap);

    let mut buf = vec![0.0f32; 16];
    mixer.render_stereo(&mut buf);
    assert!(mixer.active_voices() < MAX_VOICES);
    assert_eq!(mixer.voice_capacity(), initial_cap);

    let mut rest = vec![0.0f32; 128];
    mixer.render_stereo(&mut rest);
    assert_eq!(mixer.active_voices(), 0);
    assert_eq!(mixer.voice_capacity(), initial_cap);
}

#[test]
fn stereo_sources_use_balance_law_while_mono_uses_equal_power() {
    assert_eq!(stereo_balance_gains(0.0), [1.0, 1.0]);
    assert_eq!(stereo_balance_gains(-1.0), [1.0, 0.0]);
    assert_eq!(stereo_balance_gains(1.0), [0.0, 1.0]);
    assert_eq!(stereo_balance_gains(-0.5), [1.0, 0.5]);
    assert_eq!(stereo_balance_gains(0.5), [0.5, 1.0]);

    let mut mixer = Mixer::new(48_000);
    let st = stereo_sound(48_000, 8, 0.6, 0.8);
    mixer.play_one_shot(
        Arc::clone(&st),
        PlayParams {
            bus: Bus::Sfx,
            volume: 1.0,
            pan: 0.0,
            looping: false,
        },
    );
    let mut centered = vec![0.0f32; 16];
    mixer.render_stereo(&mut centered);
    for frame in centered.chunks_exact(2) {
        assert!((frame[0] - 0.6).abs() < 1e-5, "{frame:?}");
        assert!((frame[1] - 0.8).abs() < 1e-5, "{frame:?}");
    }

    mixer.play_one_shot(
        st,
        PlayParams {
            bus: Bus::Sfx,
            volume: 1.0,
            pan: -0.5,
            looping: false,
        },
    );
    let mut left_biased = vec![0.0f32; 16];
    mixer.render_stereo(&mut left_biased);
    for frame in left_biased.chunks_exact(2) {
        assert!((frame[0] - 0.6).abs() < 1e-5, "{frame:?}");
        assert!((frame[1] - 0.4).abs() < 1e-5, "{frame:?}");
    }

    let mono_center = pan_gains(0.0);
    assert!((mono_center[0] - std::f32::consts::FRAC_1_SQRT_2).abs() < 1e-4);
    assert!((mono_center[1] - std::f32::consts::FRAC_1_SQRT_2).abs() < 1e-4);
}

#[test]
fn callback_scratch_is_sized_from_config_and_chunks_without_growing() {
    let fixed_cfg = cpal::StreamConfig {
        channels: 2,
        sample_rate: 48_000,
        buffer_size: cpal::BufferSize::Fixed(256),
    };
    assert_eq!(scratch_len_for_config(&fixed_cfg), 512);

    let default_cfg = cpal::StreamConfig {
        channels: 2,
        sample_rate: 48_000,
        buffer_size: cpal::BufferSize::Default,
    };
    assert!(scratch_len_for_config(&default_cfg) >= 2048);

    let mut mixer = Mixer::new(48_000);
    let st = stereo_sound(48_000, 16, 0.5, -0.25);
    mixer.play_one_shot(
        st,
        PlayParams {
            bus: Bus::Sfx,
            volume: 1.0,
            pan: 0.0,
            looping: false,
        },
    );
    let mixer = Mutex::new(mixer);
    // Deliberately tiny fixed scratch slice (4 stereo frames = 8 floats) for a 16-frame callback.
    let mut scratch = [0.0f32; 8];
    let mut out = vec![0.0f32; 32];
    render_callback_buffer(&mixer, &mut scratch, 2, &mut out);
    for frame in out.chunks_exact(2) {
        assert!((frame[0] - 0.5).abs() < 1e-5, "{frame:?}");
        assert!((frame[1] + 0.25).abs() < 1e-5, "{frame:?}");
    }
}
