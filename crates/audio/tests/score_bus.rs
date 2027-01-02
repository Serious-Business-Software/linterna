use audio::{AudioBackend, Bus, Mixer, NullBackend, SoundData, score::ScorePlayer};
fn score() -> ScorePlayer {
    let score=serde_json::from_str(r#"{"bpm":60,"beats_per_bar":1,"start":"a","sections":{"a":{"bars":1,"layers":[{"sound":"bed"}]}}}"#).unwrap();
    ScorePlayer::new(
        &score,
        &[(
            "bed".into(),
            SoundData::from_mono(4, vec![0.5; 4]).unwrap().into(),
        )]
        .into(),
    )
    .unwrap()
}
#[test]
fn routes_and_fades() {
    let mut backend: Box<dyn AudioBackend> = Box::new(NullBackend::recording());
    assert!(!backend.start_score(score()));
    let mut m = Mixer::new(4);
    m.start_score(score());
    m.set_volume(Bus::Music, 0.5);
    let mut out = [0.; 6];
    m.render_stereo(&mut out);
    assert_eq!(out, [0.25; 6]);
    m.set_effects(Bus::Sfx, &[audio::Effect::LowPass { cutoff_hz: 100. }]);
    m.fade_bus(Bus::Music, 0.5);
    m.render_stereo(&mut out);
    assert_eq!(out, [0.25, 0.25, 0.125, 0.125, 0., 0.]);
    assert_eq!(m.active_voices(), 0);
    m.start_score(score());
    m.stop_music();
    m.render_stereo(&mut out);
    assert_eq!(out, [0.; 6]);
}
