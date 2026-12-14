//! Edge-case tests for WebBackend non-destructive migration, mid-crossfade ramp preservation, +inf frame consistency, and Effect::is_finite.

use audio::{Bus, Effect, Mixer, PlayParams, SoundData, web_migration_frame};
use std::path::Path;
use std::sync::Arc;

const RATE: u32 = 48_000;

#[test]
fn effect_is_finite_distinguishes_active_and_bypass_effects() {
    assert!(Effect::LowPass { cutoff_hz: 500.0 }.is_finite());
    assert!(Effect::HighPass { cutoff_hz: 200.0 }.is_finite());
    assert!(
        Effect::Echo {
            delay_ms: 100.0,
            feedback: 0.5,
            mix: 0.4,
        }
        .is_finite()
    );
    assert!(
        Effect::Reverb {
            room: 0.6,
            damping: 0.3,
            mix: 0.5,
        }
        .is_finite()
    );

    assert!(
        !Effect::LowPass {
            cutoff_hz: f32::NAN
        }
        .is_finite()
    );
    assert!(
        !Effect::HighPass {
            cutoff_hz: f32::INFINITY
        }
        .is_finite()
    );
    assert!(
        !Effect::Echo {
            delay_ms: 100.0,
            feedback: f32::NEG_INFINITY,
            mix: 0.5,
        }
        .is_finite()
    );
    assert!(
        !Effect::Reverb {
            room: 0.5,
            damping: 0.5,
            mix: f32::NAN,
        }
        .is_finite()
    );
}

#[test]
fn positive_infinity_matches_finite_overflow_in_migration_and_play_at() {
    // Non-looping: both +inf and f64::MAX indicate the sound has ended.
    assert_eq!(
        web_migration_frame(f64::INFINITY, RATE, 48_000, false),
        None
    );
    assert_eq!(web_migration_frame(f64::MAX, RATE, 48_000, false), None);
    // Looping: both +inf and f64::MAX safely wrap to 0.0 without NaN.
    assert_eq!(
        web_migration_frame(f64::INFINITY, RATE, 48_000, true),
        Some(0.0)
    );
    assert_eq!(web_migration_frame(f64::MAX, RATE, 48_000, true), Some(0.0));

    let sound = Arc::new(SoundData {
        sample_rate: RATE,
        channels: 2,
        samples: Arc::from(vec![1.0f32; 64 * 2]),
    });
    let mut non_loop = Mixer::new(RATE);
    non_loop.play_one_shot_at(
        Arc::clone(&sound),
        PlayParams {
            bus: Bus::Sfx,
            volume: 1.0,
            pan: 0.0,
            looping: false,
        },
        f64::INFINITY,
    );
    assert_eq!(non_loop.active_voices(), 0);

    let mut looping = Mixer::new(RATE);
    looping.play_music_at(sound, 1.0, f64::INFINITY);
    assert_eq!(looping.active_voices(), 1);
}

#[test]
fn play_music_fading_at_preserves_remaining_fade_in_ramp() {
    let dc = Arc::new(SoundData {
        sample_rate: RATE,
        channels: 2,
        samples: Arc::from(vec![1.0f32; 100 * 2]),
    });
    let mut mixer = Mixer::new(RATE);
    // Resume halfway through a 0.2 s fade-in (gain = 0.5, 0.1 s = 4800 frames left).
    mixer.play_music_fading_at(Arc::clone(&dc), 1.0, 20.0, 0.5, 0.1);
    let mut out = vec![0.0f32; 6_000 * 2];
    mixer.render_stereo(&mut out);

    assert!(
        (out[0] - 0.5).abs() < 1e-4,
        "frame 0 should start at gain 0.5, got {}",
        out[0]
    );
    assert!(
        (out[2_400 * 2] - 0.75).abs() < 1e-3,
        "midpoint should be ~0.75, got {}",
        out[2_400 * 2]
    );
    assert!(
        (out[4_800 * 2] - 1.0).abs() < 1e-4,
        "end of ramp should reach 1.0, got {}",
        out[4_800 * 2]
    );
    assert!(
        (out[5_999 * 2] - 1.0).abs() < 1e-4,
        "post-ramp should hold at 1.0, got {}",
        out[5_999 * 2]
    );

    // Non-positive remaining duration or gain >= 1.0 plays at full volume immediately.
    let mut instant = Mixer::new(RATE);
    instant.play_music_fading_at(dc, 0.8, 0.0, 0.5, 0.0);
    let mut buf = vec![0.0f32; 8];
    instant.render_stereo(&mut buf);
    assert!((buf[0] - 0.8).abs() < 1e-5, "got {}", buf[0]);
}

#[test]
fn web_backend_checks_mixer_before_stopping_and_skips_inactive_chains() {
    let web_src = std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("src/web.rs"))
        .expect("read audio/src/web.rs");

    let migrate_idx = web_src
        .find("fn migrate_to_mixer")
        .expect("migrate_to_mixer present");
    let migrate_body = &web_src[migrate_idx..migrate_idx + 1800];
    let mixer_pos = migrate_body
        .find("self.stream_mixer()")
        .expect("stream_mixer call in migrate_to_mixer");
    let take_pos = migrate_body
        .find("self.music_src.take()")
        .expect("music_src.take in migrate_to_mixer");
    let drain_pos = migrate_body
        .find("self.playing.drain(..)")
        .expect("playing.drain in migrate_to_mixer");
    assert!(
        mixer_pos < take_pos && mixer_pos < drain_pos,
        "WebBackend::migrate_to_mixer must obtain stream_mixer() before stopping native sources"
    );
    assert!(
        web_src.contains("has_active") && web_src.contains("any_active_for"),
        "WebBackend must ignore all-non-finite effect chains so they do not wake Streams"
    );
    assert!(
        web_src.contains("play_music_fading_at") && web_src.contains("fade_in_ends"),
        "WebBackend must preserve remaining fade-in ramp when migrating crossfading music"
    );
}
