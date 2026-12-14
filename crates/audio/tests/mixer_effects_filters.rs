//! Biquad filter effects, bus routing, bit-identical bypass, and backend plumbing tests.

use audio::{
    AudioBackend, AudioConfig, AudioPlayer, Bus, Effect, MAX_BUS_EFFECTS, Mixer, NullBackend,
    PlayParams, SoundData,
};
use std::f32::consts::TAU;
use std::sync::Arc;

const RATE: u32 = 48_000;
const FRAMES: usize = 24_000;

fn sine_mono(freq_hz: f32, frames: usize, amp: f32) -> Arc<SoundData> {
    let samples = (0..frames)
        .map(|i| amp * (TAU * freq_hz * i as f32 / RATE as f32).sin())
        .collect();
    Arc::new(SoundData::from_mono(RATE, samples).unwrap())
}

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

fn db_ratio(filtered: f32, reference: f32) -> f32 {
    20.0 * (filtered / reference).log10()
}

fn render_tone(freq_hz: f32, bus: Bus, effects: &[Effect]) -> Vec<f32> {
    let sound = sine_mono(freq_hz, FRAMES, 0.5);
    let mut mixer = Mixer::new(RATE);
    mixer.set_effects(bus, effects);
    mixer.play_one_shot(
        sound,
        PlayParams {
            bus,
            volume: 1.0,
            pan: 0.0,
            looping: false,
        },
    );
    let mut out = vec![0.0f32; FRAMES * 2];
    mixer.render_stereo(&mut out);
    out
}

#[test]
fn low_pass_keeps_passband_and_cuts_stopband() {
    let settle = FRAMES / 2;
    let dry_100 = rms_channel(&render_tone(100.0, Bus::Sfx, &[]), 0, settle);
    let dry_5k = rms_channel(&render_tone(5_000.0, Bus::Sfx, &[]), 0, settle);

    let chain = [Effect::LowPass { cutoff_hz: 500.0 }];
    let lp_100 = rms_channel(&render_tone(100.0, Bus::Sfx, &chain), 0, settle);
    let lp_5k = rms_channel(&render_tone(5_000.0, Bus::Sfx, &chain), 0, settle);

    let pass_db = db_ratio(lp_100, dry_100);
    let stop_db = db_ratio(lp_5k, dry_5k);
    assert!(
        pass_db.abs() <= 1.0,
        "100 Hz through 500 Hz low-pass changed by {pass_db:.2} dB"
    );
    assert!(
        stop_db <= -20.0,
        "5 kHz through 500 Hz low-pass only changed by {stop_db:.2} dB"
    );
}

#[test]
fn high_pass_keeps_passband_and_cuts_stopband() {
    let settle = FRAMES / 2;
    let dry_100 = rms_channel(&render_tone(100.0, Bus::Sfx, &[]), 0, settle);
    let dry_5k = rms_channel(&render_tone(5_000.0, Bus::Sfx, &[]), 0, settle);

    let chain = [Effect::HighPass { cutoff_hz: 500.0 }];
    let hp_100 = rms_channel(&render_tone(100.0, Bus::Sfx, &chain), 0, settle);
    let hp_5k = rms_channel(&render_tone(5_000.0, Bus::Sfx, &chain), 0, settle);

    let pass_db = db_ratio(hp_5k, dry_5k);
    let stop_db = db_ratio(hp_100, dry_100);
    assert!(
        pass_db.abs() <= 1.0,
        "5 kHz through 500 Hz high-pass changed by {pass_db:.2} dB"
    );
    assert!(
        stop_db <= -20.0,
        "100 Hz through 500 Hz high-pass only changed by {stop_db:.2} dB"
    );
}

#[test]
fn empty_chain_is_bit_identical_to_default_mixer() {
    let music = sine_mono(220.0, 2048, 0.4);
    let sfx = sine_mono(880.0, 2048, 0.3);

    let render_with = |configure: &dyn Fn(&mut Mixer)| {
        let mut mixer = Mixer::new(RATE);
        mixer.set_volume(Bus::Master, 0.8);
        mixer.set_volume(Bus::Music, 0.7);
        mixer.set_volume(Bus::Sfx, 0.6);
        configure(&mut mixer);
        mixer.play_music(Arc::clone(&music), 1.0);
        mixer.play_one_shot(
            Arc::clone(&sfx),
            PlayParams {
                bus: Bus::Sfx,
                volume: 0.9,
                pan: -0.3,
                looping: false,
            },
        );
        let mut out = vec![0.0f32; 4096];
        mixer.render_stereo(&mut out);
        out
    };

    let baseline = render_with(&|_| {});
    let explicit_empty = render_with(&|m| {
        m.set_effects(Bus::Master, &[]);
        m.set_effects(Bus::Music, &[]);
        m.set_effects(Bus::Sfx, &[]);
    });
    let set_then_cleared = render_with(&|m| {
        m.set_effects(Bus::Sfx, &[Effect::LowPass { cutoff_hz: 400.0 }]);
        m.set_effects(Bus::Master, &[Effect::HighPass { cutoff_hz: 1_000.0 }]);
        m.set_effects(Bus::Sfx, &[]);
        m.set_effects(Bus::Master, &[]);
    });

    for (i, (&a, &b)) in baseline.iter().zip(explicit_empty.iter()).enumerate() {
        assert_eq!(a.to_bits(), b.to_bits(), "mismatch at sample {i}");
    }
    for (i, (&a, &b)) in baseline.iter().zip(set_then_cleared.iter()).enumerate() {
        assert_eq!(a.to_bits(), b.to_bits(), "cleared mismatch at sample {i}");
    }
}

#[test]
fn extreme_and_non_finite_cutoffs_stay_finite_and_chain_is_clamped() {
    let cases = [
        Effect::LowPass {
            cutoff_hz: f32::NAN,
        },
        Effect::HighPass {
            cutoff_hz: f32::NAN,
        },
        Effect::LowPass {
            cutoff_hz: f32::INFINITY,
        },
        Effect::HighPass {
            cutoff_hz: f32::NEG_INFINITY,
        },
        Effect::LowPass { cutoff_hz: -500.0 },
        Effect::LowPass { cutoff_hz: 0.0 },
        Effect::HighPass {
            cutoff_hz: 1_000_000.0,
        },
    ];
    for effect in cases {
        let out = render_tone(440.0, Bus::Master, &[effect]);
        assert!(
            out.iter()
                .all(|s| s.is_finite() && (-1.0..=1.0).contains(s)),
            "non-finite output for {effect:?}"
        );
    }

    let dry = render_tone(440.0, Bus::Sfx, &[]);
    let nan_lp = render_tone(
        440.0,
        Bus::Sfx,
        &[Effect::LowPass {
            cutoff_hz: f32::NAN,
        }],
    );
    for (i, (&a, &b)) in dry.iter().zip(nan_lp.iter()).enumerate() {
        assert_eq!(a.to_bits(), b.to_bits(), "NaN bypass mismatch at {i}");
    }

    let mut mixer = Mixer::new(RATE);
    let too_many = [Effect::LowPass { cutoff_hz: 1_000.0 }; MAX_BUS_EFFECTS + 2];
    mixer.set_effects(Bus::Sfx, &too_many);
    assert_eq!(mixer.effects(Bus::Sfx).len(), MAX_BUS_EFFECTS);
}

#[test]
fn bus_routing_runs_music_and_sfx_before_master() {
    let settle = FRAMES / 2;
    let tone = sine_mono(5_000.0, FRAMES, 0.5);

    let mut dry_mixer = Mixer::new(RATE);
    dry_mixer.play_one_shot(
        Arc::clone(&tone),
        PlayParams {
            bus: Bus::Music,
            volume: 1.0,
            pan: -1.0,
            looping: false,
        },
    );
    dry_mixer.play_one_shot(
        Arc::clone(&tone),
        PlayParams {
            bus: Bus::Sfx,
            volume: 1.0,
            pan: 1.0,
            looping: false,
        },
    );
    let mut dry = vec![0.0f32; FRAMES * 2];
    dry_mixer.render_stereo(&mut dry);
    let dry_l = rms_channel(&dry, 0, settle);
    let dry_r = rms_channel(&dry, 1, settle);

    let mut music_only = Mixer::new(RATE);
    music_only.set_effects(Bus::Music, &[Effect::LowPass { cutoff_hz: 500.0 }]);
    music_only.play_one_shot(
        Arc::clone(&tone),
        PlayParams {
            bus: Bus::Music,
            volume: 1.0,
            pan: -1.0,
            looping: false,
        },
    );
    music_only.play_one_shot(
        Arc::clone(&tone),
        PlayParams {
            bus: Bus::Sfx,
            volume: 1.0,
            pan: 1.0,
            looping: false,
        },
    );
    let mut out = vec![0.0f32; FRAMES * 2];
    music_only.render_stereo(&mut out);
    assert!(db_ratio(rms_channel(&out, 0, settle), dry_l) <= -20.0);
    assert!(db_ratio(rms_channel(&out, 1, settle), dry_r).abs() <= 0.1);

    let mut master_only = Mixer::new(RATE);
    master_only.set_effects(Bus::Master, &[Effect::LowPass { cutoff_hz: 500.0 }]);
    master_only.play_one_shot(
        Arc::clone(&tone),
        PlayParams {
            bus: Bus::Music,
            volume: 1.0,
            pan: -1.0,
            looping: false,
        },
    );
    master_only.play_one_shot(
        tone,
        PlayParams {
            bus: Bus::Sfx,
            volume: 1.0,
            pan: 1.0,
            looping: false,
        },
    );
    let mut master_out = vec![0.0f32; FRAMES * 2];
    master_only.render_stereo(&mut master_out);
    assert!(db_ratio(rms_channel(&master_out, 0, settle), dry_l) <= -20.0);
    assert!(db_ratio(rms_channel(&master_out, 1, settle), dry_r) <= -20.0);
}

#[test]
fn stereo_channels_keep_independent_filter_state() {
    let settle = FRAMES / 2;
    let mut samples = Vec::with_capacity(FRAMES * 2);
    for i in 0..FRAMES {
        let t = i as f32 / RATE as f32;
        samples.push(0.5 * (TAU * 5_000.0 * t).sin());
        samples.push(0.5 * (TAU * 100.0 * t).sin());
    }
    let sound = Arc::new(SoundData {
        sample_rate: RATE,
        channels: 2,
        samples: Arc::from(samples),
    });
    let mut dry_mixer = Mixer::new(RATE);
    dry_mixer.play_one_shot(
        Arc::clone(&sound),
        PlayParams {
            bus: Bus::Sfx,
            volume: 1.0,
            pan: 0.0,
            looping: false,
        },
    );
    let mut dry = vec![0.0f32; FRAMES * 2];
    dry_mixer.render_stereo(&mut dry);

    let mut mixer = Mixer::new(RATE);
    mixer.set_effects(Bus::Sfx, &[Effect::LowPass { cutoff_hz: 500.0 }]);
    mixer.play_one_shot(
        sound,
        PlayParams {
            bus: Bus::Sfx,
            volume: 1.0,
            pan: 0.0,
            looping: false,
        },
    );
    let mut filtered = vec![0.0f32; FRAMES * 2];
    mixer.render_stereo(&mut filtered);

    assert!(
        db_ratio(
            rms_channel(&filtered, 0, settle),
            rms_channel(&dry, 0, settle)
        ) <= -20.0
    );
    assert!(
        db_ratio(
            rms_channel(&filtered, 1, settle),
            rms_channel(&dry, 1, settle)
        )
        .abs()
            <= 1.0
    );
}

#[test]
fn player_and_boxed_backend_forward_set_effects() {
    let chain = [
        Effect::LowPass { cutoff_hz: 800.0 },
        Effect::HighPass { cutoff_hz: 80.0 },
    ];
    let mut player = AudioPlayer::new(NullBackend::recording(), AudioConfig::default());
    player.set_effects(Bus::Music, &chain);
    assert_eq!(player.effects(Bus::Music), &chain);
    assert_eq!(player.backend().effects(Bus::Music), &chain);
    assert!(player.effects(Bus::Sfx).is_empty());

    let mut boxed: Box<dyn AudioBackend> = Box::new(NullBackend::silent());
    boxed.set_effects(Bus::Master, &chain[..1]);
    assert_eq!(boxed.effects(Bus::Master), &chain[..1]);
}
