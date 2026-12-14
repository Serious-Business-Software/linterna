//! Tests for offset voice playback, WebBackend live-effect migration parity, and direct Bus::Master routing.

use audio::{Bus, Effect, Mixer, PlayParams, SoundData, web_migration_frame};
use std::f32::consts::TAU;
use std::path::Path;
use std::sync::Arc;

const RATE: u32 = 48_000;

fn rms_channel(interleaved: &[f32], channel: usize, start_frame: usize) -> f32 {
    let mut sum = 0.0f64;
    let mut count = 0usize;
    for frame in interleaved.chunks_exact(2).skip(start_frame) {
        let s = f64::from(frame[channel]);
        sum += s * s;
        count += 1;
    }
    (sum / count.max(1) as f64).sqrt() as f32
}

#[test]
fn play_at_starts_one_shots_and_music_at_elapsed_frame_offset() {
    let ramp: Vec<f32> = (0..100).map(|i| i as f32 / 100.0).collect();
    let stereo: Vec<f32> = ramp.iter().flat_map(|&s| [s, s]).collect();
    let sound = Arc::new(SoundData {
        sample_rate: RATE,
        channels: 2,
        samples: Arc::from(stereo),
    });

    // Non-looping one-shot starting at frame 40 outputs sample 40 first.
    let mut m = Mixer::new(RATE);
    m.play_one_shot_at(
        Arc::clone(&sound),
        PlayParams {
            bus: Bus::Sfx,
            volume: 1.0,
            pan: 0.0,
            looping: false,
        },
        40.0,
    );
    let mut out = vec![0.0f32; 8];
    m.render_stereo(&mut out);
    assert!((out[0] - 0.40).abs() < 1e-5, "got {}", out[0]);
    assert!((out[2] - 0.41).abs() < 1e-5, "got {}", out[2]);

    // Non-looping one-shot past end does not start.
    let mut ended = Mixer::new(RATE);
    ended.play_one_shot_at(
        Arc::clone(&sound),
        PlayParams {
            bus: Bus::Sfx,
            volume: 1.0,
            pan: 0.0,
            looping: false,
        },
        100.0,
    );
    assert_eq!(ended.active_voices(), 0);

    // Looping music wraps start_frame modulo sound.frames().
    let mut music = Mixer::new(RATE);
    music.play_music_at(Arc::clone(&sound), 1.0, 275.0);
    let mut mout = vec![0.0f32; 4];
    music.render_stereo(&mut mout);
    assert!((mout[0] - 0.75).abs() < 1e-5, "got {}", mout[0]);

    // Non-finite or negative start_frame clamps to 0.
    let mut neg = Mixer::new(RATE);
    neg.play_music_at(sound, 1.0, f64::NAN);
    let mut nout = vec![0.0f32; 4];
    neg.render_stereo(&mut nout);
    assert!((nout[0] - 0.0).abs() < 1e-5);
    assert!((nout[2] - 0.01).abs() < 1e-5);
}

#[test]
fn web_migration_frame_handles_elapsed_time_looping_and_end_of_sound() {
    assert_eq!(
        web_migration_frame(0.5, 48_000, 48_000, false),
        Some(24_000.0)
    );
    assert_eq!(web_migration_frame(1.0, 48_000, 48_000, false), None);
    assert_eq!(web_migration_frame(1.5, 48_000, 48_000, false), None);
    assert_eq!(
        web_migration_frame(1.25, 48_000, 48_000, true),
        Some(12_000.0)
    );
    assert_eq!(web_migration_frame(-2.0, 48_000, 48_000, false), Some(0.0));
    assert_eq!(
        web_migration_frame(f64::NAN, 48_000, 48_000, true),
        Some(0.0)
    );
    assert_eq!(web_migration_frame(0.1, 48_000, 0, true), None);

    let web_src = std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("src/web.rs"))
        .expect("read audio/src/web.rs");
    assert!(
        web_src.contains("web_migration_frame")
            && web_src.contains("play_music_at")
            && web_src.contains("play_one_shot_at"),
        "WebBackend::set_effects must migrate active native voices into Streams.mixer"
    );
    assert!(
        web_src.contains("ctx.destination()") && !web_src.contains("bus != Bus::Master"),
        "WebBackend Streams must apply Bus::Master volume inside Mixer before clamping"
    );
}

#[test]
fn master_bus_voice_bypasses_music_and_sfx_chains_and_preserves_headroom() {
    let frames = 24_000;
    let settle = frames / 2;
    let samples: Vec<f32> = (0..frames)
        .flat_map(|i| {
            let s = 0.5 * (TAU * 5_000.0 * i as f32 / RATE as f32).sin();
            [s, s]
        })
        .collect();
    let tone = Arc::new(SoundData {
        sample_rate: RATE,
        channels: 2,
        samples: Arc::from(samples),
    });

    // Reference dry Master voice.
    let mut dry_m = Mixer::new(RATE);
    dry_m.play_one_shot(
        Arc::clone(&tone),
        PlayParams {
            bus: Bus::Master,
            volume: 1.0,
            pan: 0.0,
            looping: false,
        },
    );
    let mut dry = vec![0.0f32; frames * 2];
    dry_m.render_stereo(&mut dry);
    let dry_rms = rms_channel(&dry, 0, settle);

    // Aggressive low-pass on Music and Sfx must leave a direct Bus::Master voice unaffected.
    let mut bus_filtered = Mixer::new(RATE);
    bus_filtered.set_effects(Bus::Music, &[Effect::LowPass { cutoff_hz: 200.0 }]);
    bus_filtered.set_effects(Bus::Sfx, &[Effect::LowPass { cutoff_hz: 200.0 }]);
    bus_filtered.play_one_shot(
        Arc::clone(&tone),
        PlayParams {
            bus: Bus::Master,
            volume: 1.0,
            pan: 0.0,
            looping: false,
        },
    );
    let mut unaffected = vec![0.0f32; frames * 2];
    bus_filtered.render_stereo(&mut unaffected);
    let ratio_db = 20.0 * (rms_channel(&unaffected, 0, settle) / dry_rms).log10();
    assert!(
        ratio_db.abs() < 0.05,
        "Bus::Master voice should bypass Music/Sfx filters, got {ratio_db:.2} dB"
    );

    // Master low-pass must filter the direct Bus::Master voice.
    let mut master_filtered = Mixer::new(RATE);
    master_filtered.set_effects(Bus::Master, &[Effect::LowPass { cutoff_hz: 500.0 }]);
    master_filtered.play_one_shot(
        tone,
        PlayParams {
            bus: Bus::Master,
            volume: 1.0,
            pan: 0.0,
            looping: false,
        },
    );
    let mut cut = vec![0.0f32; frames * 2];
    master_filtered.render_stereo(&mut cut);
    let cut_db = 20.0 * (rms_channel(&cut, 0, settle) / dry_rms).log10();
    assert!(
        cut_db <= -20.0,
        "Bus::Master filter must cut 5 kHz Master voice, got {cut_db:.2} dB"
    );

    // Scaling by master_gain = 0.5 happens before clamping, so two 0.8 voices sum to 1.6 -> 0.8 (not 0.5).
    let dc = Arc::new(SoundData {
        sample_rate: RATE,
        channels: 2,
        samples: Arc::from(vec![0.8f32; 128 * 2]),
    });
    let mut headroom = Mixer::new(RATE);
    headroom.set_volume(Bus::Master, 0.5);
    headroom.set_effects(
        Bus::Master,
        &[Effect::LowPass {
            cutoff_hz: 20_000.0,
        }],
    );
    for _ in 0..2 {
        headroom.play_one_shot(
            Arc::clone(&dc),
            PlayParams {
                bus: Bus::Sfx,
                volume: 1.0,
                pan: 0.0,
                looping: false,
            },
        );
    }
    let mut hbuf = vec![0.0f32; 128 * 2];
    headroom.render_stereo(&mut hbuf);
    assert!(
        (hbuf[127 * 2] - 0.8).abs() < 1e-3,
        "expected unclipped 0.8 after master_gain=0.5, got {}",
        hbuf[127 * 2]
    );
}
