use audio::{Bus, Mixer, PlayParams, SoundData};
use std::sync::Arc;

fn overlap() -> Mixer {
    let mut m = Mixer::new(48000);
    let sample = Arc::new(SoundData::from_mono(48000, vec![0.25; 32]).unwrap());
    m.play_one_shot(
        sample.clone(),
        PlayParams {
            bus: Bus::Music,
            volume: 1.,
            pan: 0.,
            looping: true,
        },
    );
    m.play_music(sample.clone(), 1.);
    for _ in 0..2 {
        m.crossfade_music(sample.clone(), 1., 0.125);
        m.render_stereo(&mut [0.; 1024]);
    }
    m
}
#[test]
fn stop_music_reaches_every_outgoing_track() {
    let mut m = overlap();
    m.stop_music();
    let mut out = [0.; 8];
    m.render_stereo(&mut out);
    assert_eq!(m.active_voices(), 1);
    assert!(
        out.iter()
            .all(|s| (*s - 0.25 * std::f32::consts::FRAC_1_SQRT_2).abs() < 1e-6)
    );
}
#[test]
fn immediate_switch_discards_previous_crossfades() {
    let mut m = overlap();
    m.crossfade_music(
        Arc::new(SoundData::from_mono(48000, vec![0.]).unwrap()),
        1.,
        0.,
    );
    assert_eq!(m.active_voices(), 2);
}
