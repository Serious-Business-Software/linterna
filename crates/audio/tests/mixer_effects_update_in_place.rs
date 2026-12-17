//! `update_effects`, which backends apply a game's effects with, keeps DSP state where it can (QW2-4a, from the MX-7
//! review): setting the same chain again changes nothing, and moving only filter cutoffs keeps each biquad's
//! history, so a sweep does not click.

use audio::{Bus, Effect, Mixer, PlayParams, SoundData};
use std::f32::consts::TAU;
use std::sync::Arc;

const RATE: u32 = 48_000;

fn mixer_with_tone() -> Mixer {
    let samples = (0..RATE as usize)
        .map(|i| 0.5 * (TAU * 220.0 * i as f32 / RATE as f32).sin())
        .collect();
    let sound = Arc::new(SoundData::from_mono(RATE, samples).unwrap());
    let mut mixer = Mixer::new(RATE);
    mixer.play_one_shot(
        sound,
        PlayParams {
            bus: Bus::Sfx,
            volume: 1.0,
            pan: 0.0,
            looping: true,
        },
    );
    mixer
}

fn render(mixer: &mut Mixer, frames: usize) -> Vec<f32> {
    let mut out = vec![0.0; frames * 2];
    mixer.render_stereo(&mut out);
    out
}

fn chain(cutoff_hz: f32) -> Vec<Effect> {
    vec![
        Effect::LowPass { cutoff_hz },
        Effect::Echo {
            delay_ms: 30.0,
            feedback: 0.5,
            mix: 0.4,
        },
        Effect::HighPass { cutoff_hz: 40.0 },
    ]
}

#[test]
fn setting_the_same_chain_again_keeps_every_state() {
    let (mut kept, mut untouched) = (mixer_with_tone(), mixer_with_tone());
    for mixer in [&mut kept, &mut untouched] {
        mixer.set_effects(Bus::Sfx, &chain(800.0));
        render(mixer, 4_000);
    }
    kept.update_effects(Bus::Sfx, &chain(800.0));
    assert_eq!(
        render(&mut kept, 4_000),
        render(&mut untouched, 4_000),
        "the echo's delay line and the filters carry on as if nothing was set"
    );
}

#[test]
fn moving_only_cutoffs_keeps_filter_and_echo_history() {
    let (mut swept, mut reset) = (mixer_with_tone(), mixer_with_tone());
    for mixer in [&mut swept, &mut reset] {
        mixer.set_effects(Bus::Sfx, &chain(800.0));
        render(mixer, 4_000);
    }
    swept.update_effects(Bus::Sfx, &chain(1_600.0));
    reset.set_effects(Bus::Sfx, &[]);
    reset.set_effects(Bus::Sfx, &chain(1_600.0));
    assert_eq!(swept.effects(Bus::Sfx), chain(1_600.0).as_slice());
    let (a, b) = (render(&mut swept, 4_000), render(&mut reset, 4_000));
    assert_ne!(a[..64], b[..64], "a cutoff move does not restart the chain");
    // From a kept history the first sample after the move follows on from the last one before it, where a reset
    // filter starts from silence.
    assert!(a[0].abs() > 1e-3, "{}", a[0]);
    assert!(b[0].abs() < a[0].abs(), "{} {}", a[0], b[0]);
}

#[test]
fn any_other_change_rebuilds_the_chain() {
    let (mut changed, mut fresh) = (mixer_with_tone(), mixer_with_tone());
    changed.set_effects(Bus::Sfx, &chain(800.0));
    render(&mut changed, 4_000);
    let mut other = chain(800.0);
    other[1] = Effect::Echo {
        delay_ms: 60.0,
        feedback: 0.5,
        mix: 0.4,
    };
    changed.update_effects(Bus::Sfx, &other);
    render(&mut fresh, 4_000);
    fresh.set_effects(Bus::Sfx, &other);
    assert_eq!(render(&mut changed, 4_000), render(&mut fresh, 4_000));
}
