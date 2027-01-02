use audio::{
    SoundData,
    score::{Score, ScorePlayer},
};
#[test]
fn silent_stem_keeps_phase() {
    let score:Score=serde_json::from_str(r#"{"bpm":60,"beats_per_bar":1,"fade_seconds":0.25,"start":"a","sections":{"a":{"bars":1,"layers":[{"sound":"bed"},{"sound":"rise","gain":[0,1]}]}}}"#).unwrap();
    let bank = [
        (
            "bed".into(),
            SoundData::from_mono(4, vec![0.1; 4]).unwrap().into(),
        ),
        (
            "rise".into(),
            SoundData::from_mono(8, (0..8).map(|i| i as f32 / 10.).collect())
                .unwrap()
                .into(),
        ),
    ]
    .into();
    let mut p = ScorePlayer::new(&score, &bank).unwrap();
    let mut out = [0.; 8];
    p.mix(&mut out, 8, 1.);
    assert_eq!(out, [0.1; 8]);
    p.set_intensity(1.);
    let mut out = [0.; 12];
    p.mix(&mut out, 8, 1.);
    for (pair, want) in out.chunks_exact(2).zip([0.1, 0.35, 0.7, 0.8, 0.1, 0.2]) {
        assert!((pair[0] - want).abs() < 1e-5 && pair[0] == pair[1]);
    }
}
