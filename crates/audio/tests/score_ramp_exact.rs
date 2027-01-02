use audio::{Mixer, SoundData, score::ScorePlayer};
fn mixer() -> Mixer {
    let score=serde_json::from_str(r#"{"bpm":75,"beats_per_bar":1,"fade_seconds":0.25,"start":"a","sections":{"a":{"bars":1,"layers":[{"sound":"loop","gain":[0.5,1]}]}}}"#).unwrap();
    let samples = (0..38400)
        .flat_map(|i| if i % 2 == 0 { [0.75, 0.] } else { [0., 0.25] })
        .collect();
    let bank = [(
        "loop".into(),
        SoundData {
            sample_rate: 48000,
            channels: 2,
            samples,
        }
        .into(),
    )]
    .into();
    let mut m = Mixer::new(48000);
    m.start_score(ScorePlayer::new(&score, &bank).unwrap());
    m
}
#[test]
fn ramp_preserves_zero_crossings_and_stereo_alignment() {
    let mut m = mixer();
    m.score_event("", Some(1.));
    let mut out = vec![0.; 24002];
    m.render_stereo(&mut out);
    for (i, f) in out.chunks_exact(2).enumerate() {
        assert_eq!(f[1 - i % 2], 0., "frame {i}");
        let expected = if i % 2 == 0 { 0.75 } else { 0.25 };
        assert!((f[i % 2] - expected * (0.5 + 0.5 * i as f32 / 12000.)).abs() < 0.0001);
    }
}
#[test]
fn fading_is_invariant_to_callback_size() {
    let render = |width| {
        let mut m = mixer();
        m.fade_music(0.25);
        let mut out = vec![0.; 25000];
        for chunk in out.chunks_mut(width) {
            m.render_stereo(chunk);
        }
        out
    };
    let a = render(1024);
    assert_eq!(a, render(126));
    assert!(a[24002..].iter().all(|&s| s == 0.));
    assert_eq!(a[14], 0.);
}
