//! Hardening tests for mixer effects: low/high sample rates, true Schroeder all-pass headroom, post-effect bus faders, stereo echo isolation, and edge buffers.

use audio::{
    AudioBackend, AudioConfig, AudioPlayer, Bus, Effect, MAX_BUS_EFFECTS, Mixer, NullBackend,
    PlayParams, SoundData, StreamedSound,
};
use std::f32::consts::TAU;
use std::num::{NonZeroU8, NonZeroU32};
use std::sync::Arc;

const RATE: u32 = 48_000;

fn stereo_impulse(sample_rate: u32, left: f32, right: f32) -> Arc<SoundData> {
    Arc::new(SoundData {
        sample_rate,
        channels: 2,
        samples: Arc::from([left, right]),
    })
}

fn stereo_dc(sample_rate: u32, frames: usize, value: f32) -> Arc<SoundData> {
    Arc::new(SoundData {
        sample_rate,
        channels: 2,
        samples: Arc::from(vec![value; frames * 2]),
    })
}

fn stereo_sine(sample_rate: u32, freq_hz: f32, frames: usize, amp: f32) -> Arc<SoundData> {
    let mut samples = Vec::with_capacity(frames * 2);
    for i in 0..frames {
        let s = amp * (TAU * freq_hz * i as f32 / sample_rate as f32).sin();
        samples.push(s);
        samples.push(s);
    }
    Arc::new(SoundData {
        sample_rate,
        channels: 2,
        samples: Arc::from(samples),
    })
}

fn frame_energy(interleaved: &[f32], start_frame: usize, end_frame: usize) -> f64 {
    let mut sum = 0.0f64;
    for frame in interleaved[start_frame * 2..end_frame * 2].chunks_exact(2) {
        let (l, r) = (f64::from(frame[0]), f64::from(frame[1]));
        sum += l * l + r * r;
    }
    sum
}

#[test]
fn low_sample_rates_keep_biquad_stable_and_correctly_oriented() {
    for rate in [0u32, 1, 2] {
        let effective_rate = rate.max(1);
        let dc = stereo_dc(effective_rate, 64, 0.5);

        let mut lp = Mixer::new(rate);
        lp.set_effects(Bus::Sfx, &[Effect::LowPass { cutoff_hz: 100.0 }]);
        lp.play_one_shot(
            Arc::clone(&dc),
            PlayParams {
                bus: Bus::Sfx,
                volume: 1.0,
                pan: 0.0,
                looping: false,
            },
        );
        let mut lp_out = vec![0.0f32; 64 * 2];
        lp.render_stereo(&mut lp_out);
        assert!(lp_out.iter().all(|s| s.is_finite()));
        assert!(
            lp_out[63 * 2] > 0.45,
            "rate {rate}: low-pass should pass DC, got {}",
            lp_out[63 * 2]
        );

        let mut hp = Mixer::new(rate);
        hp.set_effects(Bus::Sfx, &[Effect::HighPass { cutoff_hz: 100.0 }]);
        hp.play_one_shot(
            dc,
            PlayParams {
                bus: Bus::Sfx,
                volume: 1.0,
                pan: 0.0,
                looping: false,
            },
        );
        let mut hp_out = vec![0.0f32; 64 * 2];
        hp.render_stereo(&mut hp_out);
        assert!(hp_out.iter().all(|s| s.is_finite()));
        assert!(
            hp_out[63 * 2].abs() < 0.05,
            "rate {rate}: high-pass should block DC, got {}",
            hp_out[63 * 2]
        );
    }
}

#[test]
fn reverb_schroeder_allpass_preserves_headroom_and_controls_decay() {
    // Deterministic -6 dBFS noise for 1 second at max room, zero damping, 100% wet.
    let frames = RATE as usize;
    let mut state = 0x1234_5678u32;
    let mut noise = Vec::with_capacity(frames * 2);
    for _ in 0..(frames * 2) {
        state ^= state << 13;
        state ^= state >> 17;
        state ^= state << 5;
        let unit = (state as f32 / u32::MAX as f32) * 2.0 - 1.0;
        noise.push(unit * 0.5);
    }
    let sound = Arc::new(SoundData {
        sample_rate: RATE,
        channels: 2,
        samples: Arc::from(noise),
    });
    let mut mixer = Mixer::new(RATE);
    mixer.set_effects(
        Bus::Sfx,
        &[Effect::Reverb {
            room: 1.0,
            damping: 0.0,
            mix: 1.0,
        }],
    );
    mixer.play_one_shot(
        sound,
        PlayParams {
            bus: Bus::Sfx,
            volume: 1.0,
            pan: 0.0,
            looping: false,
        },
    );
    let mut out = vec![0.0f32; frames * 2];
    mixer.render_stereo(&mut out);
    assert!(out.iter().all(|s| s.is_finite()));
    let peak = out.iter().fold(0.0f32, |m, &s| m.max(s.abs()));
    assert!(
        peak < 0.95,
        "reverb should not clip -6 dBFS noise at max room, got peak {peak}"
    );

    // Extreme clamped room/damping/mix over a full 2 s render (> 60 comb cycles) must stay finite and decay.
    let mut extreme = Mixer::new(RATE);
    extreme.set_effects(
        Bus::Sfx,
        &[Effect::Reverb {
            room: 1.5,
            damping: -0.5,
            mix: 2.0,
        }],
    );
    extreme.play_one_shot(
        stereo_impulse(RATE, 1.0, 1.0),
        PlayParams {
            bus: Bus::Sfx,
            volume: 1.0,
            pan: 0.0,
            looping: false,
        },
    );
    let mut long_out = vec![0.0f32; frames * 2 * 2];
    extreme.render_stereo(&mut long_out);
    assert!(long_out.iter().all(|s| s.is_finite()));
    let win = (RATE / 10) as usize;
    assert!(
        frame_energy(&long_out, frames * 2 - win, frames * 2) < frame_energy(&long_out, 0, win)
    );

    // Stereo spread (L != R) and room/damping parameter response.
    let render_reverb = |room: f32, damping: f32| {
        let mut m = Mixer::new(RATE);
        m.set_effects(
            Bus::Sfx,
            &[Effect::Reverb {
                room,
                damping,
                mix: 1.0,
            }],
        );
        m.play_one_shot(
            stereo_impulse(RATE, 1.0, 1.0),
            PlayParams {
                bus: Bus::Sfx,
                volume: 1.0,
                pan: 0.0,
                looping: false,
            },
        );
        let mut buf = vec![0.0f32; frames * 2];
        m.render_stereo(&mut buf);
        buf
    };
    let small_room = render_reverb(0.1, 0.2);
    let large_room = render_reverb(0.9, 0.2);
    let damped = render_reverb(0.7, 1.0);
    let bright = render_reverb(0.7, 0.0);

    let has_stereo_diff = large_room
        .chunks_exact(2)
        .any(|f| (f[0] - f[1]).abs() > 1e-4);
    assert!(
        has_stereo_diff,
        "reverb should produce stereo spread (L != R)"
    );
    assert!(
        frame_energy(&large_room, frames / 2, frames)
            > frame_energy(&small_room, frames / 2, frames) * 10.0,
        "larger room should decay slower"
    );
    assert!(
        frame_energy(&damped, frames / 4, frames) < frame_energy(&bright, frames / 4, frames),
        "higher damping should absorb more tail energy"
    );
}

#[test]
fn post_effect_bus_volumes_silence_music_and_sfx_tails_immediately() {
    let tail_chain = [
        Effect::Echo {
            delay_ms: 50.0,
            feedback: 0.9,
            mix: 0.8,
        },
        Effect::Reverb {
            room: 0.9,
            damping: 0.2,
            mix: 0.8,
        },
    ];
    for bus in [Bus::Music, Bus::Sfx] {
        let mut mixer = Mixer::new(RATE);
        mixer.set_effects(bus, &tail_chain);
        mixer.play_one_shot(
            stereo_impulse(RATE, 1.0, 1.0),
            PlayParams {
                bus,
                volume: 1.0,
                pan: 0.0,
                looping: false,
            },
        );
        let mut active = vec![0.0f32; (RATE / 10) as usize * 2];
        mixer.render_stereo(&mut active);
        assert!(frame_energy(&active, 0, active.len() / 2) > 1e-3);

        mixer.set_volume(bus, 0.0);
        let mut muted = vec![0.0f32; (RATE / 5) as usize * 2];
        mixer.render_stereo(&mut muted);
        assert!(
            muted.iter().all(|&s| s == 0.0),
            "setting {bus:?} volume to 0.0 must immediately silence its echo/reverb tail"
        );
    }
}

#[test]
fn huge_sample_rates_clamp_delay_buffer_sizing() {
    // 1 ms at capped 384 kHz is 384 frames, not 4.29M frames.
    let mut echo = Mixer::new(u32::MAX);
    echo.set_effects(
        Bus::Sfx,
        &[Effect::Echo {
            delay_ms: 1.0,
            feedback: 0.5,
            mix: 0.5,
        }],
    );
    echo.play_one_shot(
        stereo_impulse(u32::MAX, 1.0, 1.0),
        PlayParams {
            bus: Bus::Sfx,
            volume: 1.0,
            pan: 0.0,
            looping: false,
        },
    );
    let mut out = vec![0.0f32; 512 * 2];
    echo.render_stereo(&mut out);
    assert!(
        (out[384 * 2] - 0.5).abs() < 1e-5,
        "expected capped 1 ms echo at frame 384, got {}",
        out[384 * 2]
    );

    // Reverb at 1 MHz should size identically to 384 kHz.
    let render_reverb_at = |rate: u32| {
        let mut m = Mixer::new(rate);
        m.set_effects(
            Bus::Sfx,
            &[Effect::Reverb {
                room: 0.7,
                damping: 0.3,
                mix: 1.0,
            }],
        );
        m.play_one_shot(
            stereo_impulse(rate, 1.0, 1.0),
            PlayParams {
                bus: Bus::Sfx,
                volume: 1.0,
                pan: 0.0,
                looping: false,
            },
        );
        let mut buf = vec![0.0f32; 16_384 * 2];
        m.render_stereo(&mut buf);
        buf
    };
    let at_cap = render_reverb_at(384_000);
    let above_cap = render_reverb_at(1_000_000);
    for (i, (&a, &b)) in at_cap.iter().zip(above_cap.iter()).enumerate() {
        assert_eq!(a.to_bits(), b.to_bits(), "reverb cap mismatch at {i}");
    }
}

#[test]
fn echo_preserves_stereo_isolation_and_clamps_all_bounds() {
    // Left-only impulse must never leak into right channel.
    let mut iso = Mixer::new(RATE);
    iso.set_effects(
        Bus::Sfx,
        &[Effect::Echo {
            delay_ms: 50.0,
            feedback: 0.5,
            mix: 0.5,
        }],
    );
    iso.play_one_shot(
        stereo_impulse(RATE, 1.0, 0.0),
        PlayParams {
            bus: Bus::Sfx,
            volume: 1.0,
            pan: 0.0,
            looping: false,
        },
    );
    let mut out = vec![0.0f32; 6_000 * 2];
    iso.render_stereo(&mut out);
    assert!((out[2_400 * 2] - 0.5).abs() < 1e-5);
    assert!((out[4_800 * 2] - 0.25).abs() < 1e-5);
    assert!(
        out.chunks_exact(2).all(|f| f[1] == 0.0),
        "left-only echo leaked into right channel"
    );

    // feedback < 0 clamps to 0 (no second repeat); mix > 1 clamps to 1 (zero dry at frame 0).
    let mut clamped = Mixer::new(RATE);
    clamped.set_effects(
        Bus::Sfx,
        &[Effect::Echo {
            delay_ms: 10.0,
            feedback: -1.0,
            mix: 2.0,
        }],
    );
    clamped.play_one_shot(
        stereo_impulse(RATE, 1.0, 1.0),
        PlayParams {
            bus: Bus::Sfx,
            volume: 1.0,
            pan: 0.0,
            looping: false,
        },
    );
    let mut cbuf = vec![0.0f32; 1_200 * 2];
    clamped.render_stereo(&mut cbuf);
    assert_eq!(cbuf[0], 0.0, "mix=2.0 clamped to 1.0 must have zero dry");
    assert!((cbuf[480 * 2] - 1.0).abs() < 1e-5);
    assert_eq!(
        cbuf[960 * 2],
        0.0,
        "feedback=-1.0 clamped to 0.0 must have no second repeat"
    );

    // delay_ms > 2000 clamps to 2000 ms (96,000 frames at 48 kHz).
    let mut long_delay = Mixer::new(RATE);
    long_delay.set_effects(
        Bus::Sfx,
        &[Effect::Echo {
            delay_ms: 5_000.0,
            feedback: 0.0,
            mix: 0.5,
        }],
    );
    long_delay.play_one_shot(
        stereo_impulse(RATE, 1.0, 1.0),
        PlayParams {
            bus: Bus::Sfx,
            volume: 1.0,
            pan: 0.0,
            looping: false,
        },
    );
    let mut lbuf = vec![0.0f32; 96_010 * 2];
    long_delay.render_stereo(&mut lbuf);
    assert_eq!(lbuf[95_999 * 2], 0.0);
    assert!((lbuf[96_000 * 2] - 0.5).abs() < 1e-5);
}

#[test]
fn combined_bus_chains_streams_edge_buffers_and_player_clamping() {
    // Combine Music filter + Sfx filter + Master filter + direct Master voice together.
    let frames = 16_000;
    let hi = stereo_sine(RATE, 5_000.0, frames, 0.4);
    let lo = stereo_sine(RATE, 100.0, frames, 0.4);

    let mut mixer = Mixer::new(RATE);
    mixer.set_effects(Bus::Music, &[Effect::LowPass { cutoff_hz: 500.0 }]);
    mixer.set_effects(Bus::Sfx, &[Effect::HighPass { cutoff_hz: 2_000.0 }]);
    mixer.set_effects(
        Bus::Master,
        &[
            Effect::LowPass {
                cutoff_hz: f32::NAN,
            },
            Effect::LowPass { cutoff_hz: 8_000.0 },
        ],
    );
    mixer.play_one_shot(
        Arc::clone(&hi),
        PlayParams {
            bus: Bus::Music,
            volume: 1.0,
            pan: -1.0,
            looping: false,
        },
    );
    mixer.play_one_shot(
        Arc::clone(&lo),
        PlayParams {
            bus: Bus::Sfx,
            volume: 1.0,
            pan: 1.0,
            looping: false,
        },
    );
    mixer.play_one_shot(
        stereo_impulse(RATE, 0.5, 0.5),
        PlayParams {
            bus: Bus::Master,
            volume: 1.0,
            pan: 0.0,
            looping: false,
        },
    );
    let mut out = vec![0.0f32; frames * 2];
    mixer.render_stereo(&mut out);
    assert!(out.iter().all(|s| s.is_finite()));
    // Both Music 5 kHz (cut by Music LPF) and Sfx 100 Hz (cut by Sfx HPF) should be heavily attenuated.
    let settle_energy = frame_energy(&out, frames / 2, frames);
    assert!(
        settle_energy < 20.0,
        "expected combined Music LPF and Sfx HPF attenuation, got energy {settle_energy}"
    );

    // StreamVoice routes through bus effects.
    let tone: Vec<f32> = (0..RATE as usize)
        .map(|i| 0.5 * (TAU * 5_000.0 * i as f32 / RATE as f32).sin())
        .collect();
    let mut enc = vorbis_enc::EncoderBuilder::new(
        NonZeroU32::new(RATE).unwrap(),
        NonZeroU8::new(1).unwrap(),
        Vec::new(),
    )
    .bitrate_management_strategy(vorbis_enc::BitrateManagementStrategy::QualityVbr {
        target_quality: 0.5,
    })
    .stream_serial(11)
    .build()
    .unwrap();
    enc.encode_audio_block(&[tone]).unwrap();
    let ogg = enc.finish().unwrap();
    let streamed = Arc::new(StreamedSound::from_ogg(ogg).unwrap());

    let mut dry_s = Mixer::new(RATE);
    dry_s.play_music_stream(streamed.decoder(true).unwrap(), 1.0);
    let mut dry_buf = vec![0.0f32; 24_000 * 2];
    dry_s.render_stereo(&mut dry_buf);

    let mut filt_s = Mixer::new(RATE);
    filt_s.set_effects(Bus::Music, &[Effect::LowPass { cutoff_hz: 500.0 }]);
    filt_s.play_music_stream(streamed.decoder(true).unwrap(), 1.0);
    let mut filt_buf = vec![0.0f32; 24_000 * 2];
    filt_s.render_stereo(&mut filt_buf);
    assert!(
        frame_energy(&filt_buf, 12_000, 24_000) < frame_energy(&dry_buf, 12_000, 24_000) * 0.02,
        "streamed music did not pass through Bus::Music low-pass filter"
    );

    // 0-length, 1-length, and odd-length buffers on effects path must not panic and zero trailing sample.
    let mut edge = Mixer::new(RATE);
    edge.set_effects(Bus::Master, &[Effect::LowPass { cutoff_hz: 1_000.0 }]);
    edge.play_one_shot(
        stereo_impulse(RATE, 0.5, 0.5),
        PlayParams {
            bus: Bus::Sfx,
            volume: 1.0,
            pan: 0.0,
            looping: false,
        },
    );
    edge.render_stereo(&mut []);
    let mut one = [9.0f32];
    edge.render_stereo(&mut one);
    assert_eq!(one[0], 0.0);
    let mut odd = [9.0f32; 17];
    edge.render_stereo(&mut odd);
    assert_eq!(odd[16], 0.0);
    assert!(odd.iter().all(|s| s.is_finite()));

    // AudioPlayer clamps chains longer than MAX_BUS_EFFECTS.
    let mut player = AudioPlayer::new(NullBackend::recording(), AudioConfig::default());
    let too_many = [Effect::LowPass { cutoff_hz: 500.0 }; MAX_BUS_EFFECTS + 3];
    player.set_effects(Bus::Sfx, &too_many);
    assert_eq!(player.effects(Bus::Sfx).len(), MAX_BUS_EFFECTS);
    assert_eq!(player.backend().effects(Bus::Sfx).len(), MAX_BUS_EFFECTS);
}
