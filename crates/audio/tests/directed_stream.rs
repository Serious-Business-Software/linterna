//! Directed voices in the `Mixer`: bus volumes and effects, resampling, pause, seek, loop, stop, underrun
//! and the fifth-voice eviction.

use audio::{Bus, DirectedCmd, Effect, Mixer, PcmSource, PlayParams};
use std::f32::consts::TAU;

fn params(bus: Bus, volume: f32, looping: bool) -> PlayParams {
    PlayParams {
        bus,
        volume,
        pan: 0.0,
        looping,
    }
}

/// A source at `rate` Hz holding `frames` stereo frames of one constant sample value, all pushed up front.
fn constant(rate: u32, frames: usize, value: f32) -> PcmSource {
    with_samples(rate, frames, &vec![value; frames * 2])
}

/// A source whose whole ring content is `samples`, pushed in one go.
fn with_samples(rate: u32, frames: usize, samples: &[f32]) -> PcmSource {
    assert!(
        samples.len() <= 2 * audio::stream::MAX_DIRECTED_FRAMES,
        "the test fits"
    );
    let source = PcmSource::new(rate, frames as u64);
    assert_eq!(source.push(samples), samples.len(), "the whole block fits");
    source
}

fn rms(out: &[f32]) -> f32 {
    (out.iter().map(|s| s * s).sum::<f32>() / out.len() as f32).sqrt()
}

fn peak(out: &[f32]) -> f32 {
    out.iter().fold(0.0f32, |m, s| m.max(s.abs()))
}

#[test]
fn bus_volumes_scale_a_directed_voice() {
    let mut mixer = Mixer::new(48_000);
    mixer.set_volume(Bus::Master, 0.5);
    mixer.set_volume(Bus::Music, 0.5);
    assert_eq!(Mixer::MAX_DIRECTED, 4);
    mixer.play_directed(
        1,
        constant(48_000, 4_800, 0.5),
        params(Bus::Music, 0.5, false),
    );
    assert_eq!(mixer.active_directed(), 1);
    let mut out = vec![0.0f32; 256];
    mixer.render_stereo(&mut out);
    for s in &out {
        assert!(
            (s - 0.0625).abs() < 1e-6,
            "0.5 sample * 0.5 volume * 0.25 bus: {s}"
        );
    }
}

#[test]
fn music_volume_leaves_an_sfx_directed_voice_alone() {
    let mut mixer = Mixer::new(48_000);
    mixer.set_volume(Bus::Music, 0.0);
    mixer.play_directed(
        1,
        constant(48_000, 4_800, 0.5),
        params(Bus::Sfx, 1.0, false),
    );
    let mut out = vec![0.0f32; 256];
    mixer.render_stereo(&mut out);
    for s in &out {
        assert!((s - 0.5).abs() < 1e-6, "the Sfx bus is not faded: {s}");
    }
    let mut mixer = Mixer::new(48_000);
    mixer.set_volume(Bus::Music, 0.0);
    mixer.play_directed(
        1,
        constant(48_000, 4_800, 0.5),
        params(Bus::Music, 1.0, false),
    );
    mixer.render_stereo(&mut out);
    assert!(
        peak(&out) < 1e-6,
        "the music bus at zero silences its voice"
    );
}

#[test]
fn a_bus_effect_changes_the_directed_output() {
    // A 5 kHz stereo tone on the music bus: a 500 Hz low-pass must cut it hard.
    let tone = || {
        let samples: Vec<f32> = (0..9_600)
            .map(|i| 0.5 * (TAU * 5_000.0 * (i / 2) as f32 / 48_000.0).sin())
            .collect();
        with_samples(48_000, 4_800, &samples)
    };
    let mut plain = Mixer::new(48_000);
    plain.play_directed(1, tone(), params(Bus::Music, 1.0, false));
    let mut dry = vec![0.0f32; 1024];
    plain.render_stereo(&mut dry);
    let mut filtered = Mixer::new(48_000);
    filtered.set_effects(Bus::Music, &[Effect::LowPass { cutoff_hz: 500.0 }]);
    filtered.play_directed(1, tone(), params(Bus::Music, 1.0, false));
    let mut wet = vec![0.0f32; 1024];
    filtered.render_stereo(&mut wet);
    assert!(
        rms(&dry) > 0.3,
        "the dry tone keeps its level: {}",
        rms(&dry)
    );
    assert!(
        rms(&wet) < 0.05,
        "the low-pass cuts the tone: {}",
        rms(&wet)
    );
}

/// Upward zero crossings of a mono-summed buffer, one per cycle of a periodic signal.
fn zero_crossings(out: &[f32]) -> usize {
    let mono: Vec<f32> = out.chunks_exact(2).map(|c| c[0]).collect();
    mono.windows(2)
        .filter(|w| w[0] <= 0.0 && w[1] > 0.0)
        .count()
}

fn tone_source(rate: u32, frames: usize, hz: f32) -> PcmSource {
    let samples: Vec<f32> = (0..frames)
        .flat_map(|i| {
            let s = 0.5 * (TAU * hz * i as f32 / rate as f32).sin();
            [s, s]
        })
        .collect();
    with_samples(rate, frames, &samples)
}

#[test]
fn resampling_keeps_the_pitch_at_48k_and_at_44_1k_output() {
    let source_frames = 4_000usize;
    let expected = 1_000.0 * source_frames as f32 / 48_000.0;
    for out_rate in [48_000u32, 44_100] {
        let mut mixer = Mixer::new(out_rate);
        mixer.play_directed(
            1,
            tone_source(48_000, source_frames, 1_000.0),
            params(Bus::Music, 1.0, false),
        );
        let out_frames = (out_rate as usize * source_frames) / 48_000;
        let mut out = vec![0.0f32; out_frames * 2];
        mixer.render_stereo(&mut out);
        let crossings = zero_crossings(&out) as f32;
        assert!(
            (crossings - expected).abs() <= 3.0,
            "{out_rate} Hz output: {crossings} zero crossings, expected about {expected}"
        );
    }
}

#[test]
fn pause_silences_without_consuming_and_resume_continues() {
    let source = constant(48_000, 4_800, 0.75);
    let mut mixer = Mixer::new(48_000);
    mixer.play_directed(1, source.clone(), params(Bus::Sfx, 1.0, false));
    let mut out = vec![0.0f32; 128];
    mixer.render_stereo(&mut out);
    assert!((out[0] - 0.75).abs() < 1e-6, "{}", out[0]);
    let before = source.position();
    mixer.control_directed(1, DirectedCmd::Pause);
    mixer.render_stereo(&mut out);
    assert!(peak(&out) < 1e-6, "a paused voice is silent");
    assert_eq!(source.position(), before, "a paused voice consumes nothing");
    assert_eq!(mixer.active_directed(), 1, "a paused voice stays active");
    mixer.control_directed(1, DirectedCmd::Resume);
    mixer.render_stereo(&mut out);
    assert!((out[0] - 0.75).abs() < 1e-6, "{}", out[0]);
    assert!(source.position() > before);
}

#[test]
fn seek_jumps_the_source_and_drops_the_interpolated_pair() {
    let source = constant(48_000, 4_800, 0.25);
    let mut mixer = Mixer::new(48_000);
    mixer.play_directed(1, source.clone(), params(Bus::Sfx, 1.0, false));
    let mut out = vec![0.0f32; 64];
    mixer.render_stereo(&mut out);
    assert!((out[0] - 0.25).abs() < 1e-6);
    mixer.control_directed(1, DirectedCmd::Seek(1_000));
    assert_eq!(
        source.origin_sample(),
        1_000,
        "the control seeks the source"
    );
    let samples = vec![0.9f32; 64];
    assert_eq!(source.push(&samples), 64);
    mixer.render_stereo(&mut out);
    assert!(
        (out[60] - 0.9).abs() < 1e-6,
        "the new origin's samples play, not the cached pair: {}",
        out[60]
    );
    assert!(source.position() > 1_000);
}

#[test]
fn loop_reaches_the_source_and_stop_removes_the_voice() {
    let source = constant(48_000, 4_800, 0.5);
    let mut mixer = Mixer::new(48_000);
    mixer.play_directed(1, source.clone(), params(Bus::Sfx, 1.0, true));
    assert!(
        source.looping(),
        "play_directed sets looping from the params"
    );
    mixer.control_directed(1, DirectedCmd::Loop(false));
    assert!(!source.looping());
    mixer.control_directed(1, DirectedCmd::Loop(true));
    assert!(source.looping());
    mixer.control_directed(
        1,
        DirectedCmd::Start {
            bus: Bus::Music,
            volume: 0.1,
            looping: false,
        },
    );
    assert_eq!(
        mixer.active_directed(),
        1,
        "Start is ignored by the mixer control"
    );
    let mut out = vec![0.0f32; 64];
    mixer.render_stereo(&mut out);
    assert!((out[0] - 0.5).abs() < 1e-6);
    mixer.control_directed(1, DirectedCmd::Stop);
    assert_eq!(mixer.active_directed(), 0);
    mixer.render_stereo(&mut out);
    assert!(peak(&out) < 1e-6, "a stopped voice is gone");
    mixer.control_directed(1, DirectedCmd::Pause);
    mixer.control_directed(9, DirectedCmd::Stop);
    assert_eq!(mixer.active_directed(), 0);
}

#[test]
fn an_underrun_plays_silence_and_the_voice_waits_for_samples() {
    let source = PcmSource::new(48_000, 4_800);
    let mut mixer = Mixer::new(48_000);
    mixer.play_directed(1, source.clone(), params(Bus::Sfx, 1.0, false));
    let mut out = vec![0.0f32; 128];
    mixer.render_stereo(&mut out);
    assert!(peak(&out) < 1e-6, "an empty ring is silent");
    assert_eq!(mixer.active_directed(), 1, "the voice waits for samples");
    assert!(
        source.position() > 0,
        "the ring's clock advances on underrun"
    );
    assert_eq!(source.push(&vec![0.6f32; 128]), 128);
    mixer.render_stereo(&mut out);
    assert!(
        (out[120] - 0.6).abs() < 1e-6,
        "pushed samples are heard once the ring fills: {}",
        out[120]
    );
    source.end();
    let mut drained = 0;
    for _ in 0..8 {
        mixer.render_stereo(&mut out);
        if mixer.active_directed() == 0 {
            drained += 1;
        }
    }
    assert_eq!(drained, 8, "an ended, drained source removes its voice");
}

#[test]
fn a_fifth_directed_voice_evicts_the_oldest() {
    let mut mixer = Mixer::new(48_000);
    for id in 1..=4u32 {
        let amplitude = id as f32 * 0.05;
        mixer.play_directed(
            id,
            constant(48_000, 4_800, amplitude),
            params(Bus::Sfx, 1.0, false),
        );
    }
    assert_eq!(mixer.active_directed(), 4);
    let mut out = vec![0.0f32; 64];
    mixer.render_stereo(&mut out);
    assert!(
        (out[0] - 0.5).abs() < 1e-5,
        "four voices sum to 0.50: {}",
        out[0]
    );
    mixer.play_directed(
        5,
        constant(48_000, 4_800, 0.25),
        params(Bus::Sfx, 1.0, false),
    );
    assert_eq!(
        mixer.active_directed(),
        4,
        "the fifth voice evicts the oldest"
    );
    mixer.render_stereo(&mut out);
    assert!(
        (out[0] - 0.7).abs() < 1e-5,
        "voices 2 to 5 sum to 0.70 after voice 1 is evicted: {}",
        out[0]
    );
    mixer.play_directed(
        3,
        constant(48_000, 4_800, 0.15),
        params(Bus::Sfx, 1.0, false),
    );
    assert_eq!(
        mixer.active_directed(),
        4,
        "replacing an id does not add a voice"
    );
    mixer.render_stereo(&mut out);
    assert!(
        (out[0] - 0.7).abs() < 1e-5,
        "the replaced voice keeps its level: {}",
        out[0]
    );
}
