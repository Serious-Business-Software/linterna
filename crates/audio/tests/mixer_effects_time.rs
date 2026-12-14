//! Echo (delay) and Freeverb-style reverb tests: timing, decay, clamping, reset, and determinism.

use audio::{Bus, Effect, Mixer, PlayParams, SoundData};
use std::sync::Arc;

const RATE: u32 = 48_000;

fn stereo_impulse(sample_rate: u32) -> Arc<SoundData> {
    Arc::new(SoundData {
        sample_rate,
        channels: 2,
        samples: Arc::from([1.0f32, 1.0f32]),
    })
}

fn play_impulse(mixer: &mut Mixer, bus: Bus, sample_rate: u32) {
    mixer.play_one_shot(
        stereo_impulse(sample_rate),
        PlayParams {
            bus,
            volume: 1.0,
            pan: 0.0,
            looping: false,
        },
    );
}

fn frame_energy(interleaved: &[f32], start_frame: usize, end_frame: usize) -> f64 {
    let mut sum = 0.0f64;
    for frame in &interleaved.chunks_exact(2).collect::<Vec<_>>()[start_frame..end_frame] {
        let l = f64::from(frame[0]);
        let r = f64::from(frame[1]);
        sum += l * l + r * r;
    }
    sum
}

#[test]
fn echo_impulse_repeats_at_expected_delay_and_scaling() {
    let mut mixer = Mixer::new(RATE);
    let (feedback, mix) = (0.5f32, 0.4f32);
    mixer.set_effects(
        Bus::Sfx,
        &[Effect::Echo {
            delay_ms: 100.0,
            feedback,
            mix,
        }],
    );
    play_impulse(&mut mixer, Bus::Sfx, RATE);

    let frames = 16_000;
    let mut out = vec![0.0f32; frames * 2];
    mixer.render_stereo(&mut out);

    let check = |frame: usize, expected: f32| {
        let (l, r) = (out[frame * 2], out[frame * 2 + 1]);
        assert!(
            (l - expected).abs() < 1e-5 && (r - expected).abs() < 1e-5,
            "frame {frame}: got ({l}, {r}), expected {expected}"
        );
    };
    check(0, 1.0 - mix);
    check(4_800, mix);
    check(9_600, mix * feedback);
    check(14_400, mix * feedback * feedback);

    for f in 1..4_800 {
        assert_eq!(
            out[f * 2],
            0.0,
            "unexpected sample before first echo at {f}"
        );
        assert_eq!(
            out[f * 2 + 1],
            0.0,
            "unexpected right sample before first echo at {f}"
        );
    }
}

#[test]
fn echo_clamps_parameters_and_treats_non_finite_as_bypass() {
    let mut clamped = Mixer::new(RATE);
    clamped.set_effects(
        Bus::Sfx,
        &[Effect::Echo {
            delay_ms: 0.0,
            feedback: 2.0,
            mix: 0.5,
        }],
    );
    play_impulse(&mut clamped, Bus::Sfx, RATE);
    let mut out = vec![0.0f32; 512 * 2];
    clamped.render_stereo(&mut out);
    assert!(
        out.iter()
            .all(|s| s.is_finite() && (-1.0..=1.0).contains(s))
    );
    // delay_ms = 0.0 clamps to 1.0 ms (48 frames at 48 kHz); feedback = 2.0 clamps to 0.95.
    assert!(
        (out[48 * 2] - 0.5).abs() < 1e-5,
        "first repeat: {}",
        out[48 * 2]
    );
    assert!(
        (out[96 * 2] - 0.5 * 0.95).abs() < 1e-5,
        "second repeat: {}",
        out[96 * 2]
    );

    let bad_cases = [
        Effect::Echo {
            delay_ms: f32::NAN,
            feedback: 0.5,
            mix: 0.5,
        },
        Effect::Echo {
            delay_ms: 100.0,
            feedback: f32::INFINITY,
            mix: 0.5,
        },
        Effect::Echo {
            delay_ms: 100.0,
            feedback: 0.5,
            mix: f32::NEG_INFINITY,
        },
        Effect::Echo {
            delay_ms: 5_000.0,
            feedback: -1.0,
            mix: 2.0,
        },
    ];
    for effect in bad_cases {
        let mut m = Mixer::new(RATE);
        m.set_effects(Bus::Master, &[effect]);
        play_impulse(&mut m, Bus::Sfx, RATE);
        let mut buf = vec![0.0f32; 1024];
        m.render_stereo(&mut buf);
        assert!(
            buf.iter()
                .all(|s| s.is_finite() && (-1.0..=1.0).contains(s)),
            "non-finite echo output for {effect:?}"
        );
    }

    let mut dry = Mixer::new(RATE);
    play_impulse(&mut dry, Bus::Sfx, RATE);
    let mut dry_buf = vec![0.0f32; 512];
    dry.render_stereo(&mut dry_buf);

    let mut nan_echo = Mixer::new(RATE);
    nan_echo.set_effects(
        Bus::Sfx,
        &[Effect::Echo {
            delay_ms: f32::NAN,
            feedback: 0.5,
            mix: 0.5,
        }],
    );
    play_impulse(&mut nan_echo, Bus::Sfx, RATE);
    let mut nan_buf = vec![0.0f32; 512];
    nan_echo.render_stereo(&mut nan_buf);
    for (i, (&a, &b)) in dry_buf.iter().zip(nan_buf.iter()).enumerate() {
        assert_eq!(a.to_bits(), b.to_bits(), "NaN echo bypass mismatch at {i}");
    }
}

#[test]
fn reverb_tail_decays_and_stays_finite() {
    let total_frames = (RATE * 2) as usize;
    let window = (RATE / 10) as usize; // 100 ms

    for mix in [0.6f32, 1.0f32] {
        let mut mixer = Mixer::new(RATE);
        mixer.set_effects(
            Bus::Sfx,
            &[Effect::Reverb {
                room: 0.7,
                damping: 0.3,
                mix,
            }],
        );
        play_impulse(&mut mixer, Bus::Sfx, RATE);

        let mut out = vec![0.0f32; total_frames * 2];
        mixer.render_stereo(&mut out);
        assert!(
            out.iter()
                .all(|s| s.is_finite() && (-1.0..=1.0).contains(s)),
            "non-finite reverb sample for mix={mix}"
        );

        let first_100ms = frame_energy(&out, 0, window);
        let last_100ms = frame_energy(&out, total_frames - window, total_frames);
        assert!(
            first_100ms > 1e-4,
            "expected audible reverb energy in first 100 ms for mix={mix}, got {first_100ms}"
        );
        assert!(
            last_100ms < first_100ms,
            "expected reverb tail to decay for mix={mix}: first={first_100ms}, last={last_100ms}"
        );
    }

    let extreme = [
        Effect::Reverb {
            room: 1.5,
            damping: -0.5,
            mix: 2.0,
        },
        Effect::Reverb {
            room: f32::NAN,
            damping: 0.5,
            mix: 0.5,
        },
        Effect::Reverb {
            room: 0.5,
            damping: f32::INFINITY,
            mix: 0.5,
        },
    ];
    for effect in extreme {
        let mut m = Mixer::new(RATE);
        m.set_effects(Bus::Master, &[effect]);
        play_impulse(&mut m, Bus::Sfx, RATE);
        let mut buf = vec![0.0f32; 4096];
        m.render_stereo(&mut buf);
        assert!(
            buf.iter()
                .all(|s| s.is_finite() && (-1.0..=1.0).contains(s)),
            "non-finite reverb output for {effect:?}"
        );
    }
}

#[test]
fn setting_chain_twice_resets_state_to_identical_output() {
    let chain = [
        Effect::LowPass { cutoff_hz: 2_000.0 },
        Effect::Echo {
            delay_ms: 50.0,
            feedback: 0.6,
            mix: 0.5,
        },
        Effect::Reverb {
            room: 0.6,
            damping: 0.4,
            mix: 0.5,
        },
    ];
    let mut mixer = Mixer::new(RATE);
    mixer.set_effects(Bus::Master, &chain);
    play_impulse(&mut mixer, Bus::Sfx, RATE);
    let mut first = vec![0.0f32; 12_000 * 2];
    mixer.render_stereo(&mut first);

    mixer.set_effects(Bus::Master, &chain);
    play_impulse(&mut mixer, Bus::Sfx, RATE);
    let mut second = vec![0.0f32; 12_000 * 2];
    mixer.render_stereo(&mut second);

    for (i, (&a, &b)) in first.iter().zip(second.iter()).enumerate() {
        assert_eq!(a.to_bits(), b.to_bits(), "reset mismatch at sample {i}");
    }
}

#[test]
fn echo_resizes_delay_line_on_sample_rate_change_and_is_block_size_independent() {
    let mut resampled = Mixer::new(RATE);
    resampled.set_effects(
        Bus::Sfx,
        &[Effect::Echo {
            delay_ms: 100.0,
            feedback: 0.5,
            mix: 0.5,
        }],
    );
    resampled.set_sample_rate(24_000);
    play_impulse(&mut resampled, Bus::Sfx, 24_000);
    let mut out = vec![0.0f32; 3_000 * 2];
    resampled.render_stereo(&mut out);
    assert!(
        (out[2_400 * 2] - 0.5).abs() < 1e-5,
        "expected 100 ms echo at sample 2400 for 24 kHz, got {}",
        out[2_400 * 2]
    );

    let chain = [
        Effect::Echo {
            delay_ms: 40.0,
            feedback: 0.5,
            mix: 0.4,
        },
        Effect::Reverb {
            room: 0.5,
            damping: 0.5,
            mix: 0.4,
        },
    ];
    let mut whole_mixer = Mixer::new(RATE);
    whole_mixer.set_effects(Bus::Sfx, &chain);
    play_impulse(&mut whole_mixer, Bus::Sfx, RATE);
    let mut whole = vec![0.0f32; 8_192 * 2];
    whole_mixer.render_stereo(&mut whole);

    let mut chunked_mixer = Mixer::new(RATE);
    chunked_mixer.set_effects(Bus::Sfx, &chain);
    play_impulse(&mut chunked_mixer, Bus::Sfx, RATE);
    let mut chunked = vec![0.0f32; 8_192 * 2];
    for block in chunked.chunks_mut(128 * 2) {
        chunked_mixer.render_stereo(block);
    }

    for (i, (&a, &b)) in whole.iter().zip(chunked.iter()).enumerate() {
        assert_eq!(a.to_bits(), b.to_bits(), "block-size mismatch at {i}");
    }
}
