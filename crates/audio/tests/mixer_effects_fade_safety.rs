//! Tests that music fade-in ramps never stall on f32 ULP rounding or huge/non-finite durations, and that WebBackend sanitizes fade durations.

use audio::{Mixer, SoundData};
use std::path::Path;
use std::sync::Arc;

const RATE: u32 = 48_000;

#[test]
fn play_music_fading_at_does_not_stall_on_ulp_or_huge_duration() {
    let dc = Arc::new(SoundData {
        sample_rate: RATE,
        channels: 2,
        samples: Arc::from(vec![1.0f32; 64 * 2]),
    });

    // Normal 10-second ramp from 0.99 to 1.0 at 48 kHz: f32 ULP at 0.99 would stall without f64 Fade state.
    let mut slow = Mixer::new(RATE);
    slow.play_music_fading_at(Arc::clone(&dc), 1.0, 0.0, 0.99, 10.0);
    let mut chunk = vec![0.0f32; 4_800 * 2];
    for _ in 0..101 {
        slow.render_stereo(&mut chunk);
    }
    assert!(
        (chunk[chunk.len() - 2] - 1.0).abs() < 1e-5,
        "10 s ramp from 0.99 stalled at {}",
        chunk[chunk.len() - 2]
    );

    // f32::MAX remaining duration must not overflow to step == 0.0 and permanently mute music.
    let mut huge = Mixer::new(RATE);
    huge.play_music_fading_at(Arc::clone(&dc), 1.0, 0.0, 0.0, f32::MAX);
    let mut out = vec![0.0f32; 16];
    huge.render_stereo(&mut out);
    assert!(
        (out[0] - 1.0).abs() < 1e-5,
        "f32::MAX duration stalled music at {}",
        out[0]
    );

    // Non-finite durations play at full volume immediately without stalling.
    for bad in [f32::INFINITY, f32::NEG_INFINITY, f32::NAN] {
        let mut m = Mixer::new(RATE);
        m.play_music_fading_at(Arc::clone(&dc), 0.75, 0.0, 0.2, bad);
        let mut buf = vec![0.0f32; 8];
        m.render_stereo(&mut buf);
        assert!(
            (buf[0] - 0.75).abs() < 1e-5,
            "duration {bad} produced {}",
            buf[0]
        );
    }
}

#[test]
fn web_backend_sanitizes_non_finite_fade_seconds() {
    let web_src = std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("src/web.rs"))
        .expect("read audio/src/web.rs");
    assert!(
        web_src.contains("fn finite_fade_seconds"),
        "WebBackend must define finite_fade_seconds to prevent non-finite Web Audio timestamps"
    );
    let fade_out_idx = web_src.find("fn fade_out").expect("fade_out present");
    let fade_out_body = &web_src[fade_out_idx..fade_out_idx + 400];
    assert!(
        fade_out_body.contains("finite_fade_seconds"),
        "Playing::fade_out must sanitize seconds before scheduling Web Audio stop/ramp"
    );
    let crossfade_idx = web_src
        .find("fn crossfade_music(")
        .expect("crossfade_music present");
    let crossfade_body = &web_src[crossfade_idx..crossfade_idx + 500];
    assert!(
        crossfade_body.contains("finite_fade_seconds"),
        "WebBackend::crossfade_music must sanitize seconds before scheduling Web Audio ramp"
    );
}
