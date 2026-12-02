//! Verifies oldest-voice stealing at the `MAX_VOICES` cap across consecutive steals and completions.

use audio::{Bus, MAX_VOICES, Mixer, PlayParams, SoundData};
use std::sync::Arc;

const RATE: u32 = 48_000;
const PULSE: f32 = 0.5;

fn sfx_params() -> PlayParams {
    PlayParams {
        bus: Bus::Sfx,
        volume: 1.0,
        pan: 0.0,
        looping: false,
    }
}

/// Stereo sound with a single-frame marker pulse at `pulse_frame` and silence elsewhere.
fn marker_sound(total_frames: usize, pulse_frame: usize) -> Arc<SoundData> {
    let mut samples = vec![0.0f32; total_frames * 2];
    samples[pulse_frame * 2] = PULSE;
    samples[pulse_frame * 2 + 1] = PULSE;
    Arc::new(SoundData {
        sample_rate: RATE,
        channels: 2,
        samples: Arc::from(samples),
    })
}

fn silent_sound(total_frames: usize) -> Arc<SoundData> {
    Arc::new(SoundData {
        sample_rate: RATE,
        channels: 2,
        samples: Arc::from(vec![0.0f32; total_frames * 2]),
    })
}

fn assert_voice_present(rendered: &[f32], voice_id: usize, expected_present: bool) {
    let left = rendered[voice_id * 2];
    if expected_present {
        assert!(
            (left - PULSE).abs() < 1e-5,
            "voice {voice_id} should still be active (expected {PULSE}, got {left})"
        );
    } else {
        assert!(
            left.abs() < 1e-5,
            "voice {voice_id} should have been stolen or completed (expected 0.0, got {left})"
        );
    }
}

#[test]
fn steals_oldest_voice_in_start_order_including_after_earlier_steals() {
    let total_voices = MAX_VOICES + 6;
    let mut mixer = Mixer::new(RATE);
    let initial_cap = mixer.voice_capacity();
    assert!(initial_cap >= MAX_VOICES);

    for id in 0..total_voices {
        mixer.play_one_shot(marker_sound(total_voices + 4, id), sfx_params());
    }

    assert_eq!(mixer.active_voices(), MAX_VOICES);
    assert_eq!(mixer.voice_capacity(), initial_cap);

    let mut out = vec![0.0f32; total_voices * 2];
    mixer.render_stereo(&mut out);

    // Voices 0..6 are the 6 oldest and must be the ones evicted; voices 6..70 must all survive.
    for id in 0..total_voices {
        assert_voice_present(&out, id, id >= 6);
    }
}

#[test]
fn steals_oldest_surviving_voice_after_completions_and_earlier_steals() {
    let mut mixer = Mixer::new(RATE);
    let initial_cap = mixer.voice_capacity();
    let pre_render_frames = 2usize;
    let total_voices = MAX_VOICES + 5; // 69 voices: 0..64 initial, 64..66 refill, 66..69 trigger 3 steals.

    // Start 64 voices. Voices 0 and 5 finish after 2 frames, causing `swap_remove` to move the
    // newest voices (63 and 62) into indices 0 and 5.
    for id in 0..MAX_VOICES {
        let sound = if id == 0 || id == 5 {
            silent_sound(pre_render_frames)
        } else {
            marker_sound(pre_render_frames + total_voices + 4, pre_render_frames + id)
        };
        mixer.play_one_shot(sound, sfx_params());
    }
    assert_eq!(mixer.active_voices(), MAX_VOICES);

    let mut step = vec![0.0f32; pre_render_frames * 2];
    mixer.render_stereo(&mut step);
    assert_eq!(mixer.active_voices(), MAX_VOICES - 2);
    assert_eq!(mixer.voice_capacity(), initial_cap);

    // Start 2 voices to refill to 64, then 3 more to trigger 3 steals.
    // The 3 oldest surviving voices are 1, 2, and 3 (never 62 or 63 that moved into low indices).
    for id in MAX_VOICES..total_voices {
        mixer.play_one_shot(marker_sound(total_voices + 4, id), sfx_params());
    }
    assert_eq!(mixer.active_voices(), MAX_VOICES);
    assert_eq!(mixer.voice_capacity(), initial_cap);

    let mut out = vec![0.0f32; total_voices * 2];
    mixer.render_stereo(&mut out);

    for id in 0..total_voices {
        let should_survive = !matches!(id, 0 | 1 | 2 | 3 | 5);
        assert_voice_present(&out, id, should_survive);
    }
}
