use audio::{SoundData, score::ScorePlayer};
fn player() -> ScorePlayer {
    let score=serde_json::from_str(r#"{"bpm":120,"beats_per_bar":4,"start":"a","sections":{"a":{"bars":1,"layers":[{"sound":"loop"}]}}}"#).unwrap();
    let samples = (0..96000)
        .map(|i| if i % 2 == 0 { 0.75 } else { 0. })
        .collect();
    ScorePlayer::new(
        &score,
        &[(
            "loop".into(),
            SoundData::from_mono(48000, samples).unwrap().into(),
        )]
        .into(),
    )
    .unwrap()
}
#[test]
fn aligned_loop_keeps_exact_silences_across_irregular_blocks() {
    let mut p = player();
    let mut out = vec![0.; 192004];
    for chunk in out.chunks_mut(514) {
        p.mix(chunk, 48000, 1.);
    }
    for (i, frame) in out.chunks_exact(2).enumerate() {
        let sample = if i % 2 == 0 { 0.75 } else { 0. };
        assert_eq!(frame, [sample; 2], "frame {i}");
    }
}
#[test]
fn muted_time_counts_and_mixing_is_additive() {
    let mut p = player();
    let mut silence = vec![0.25; 48002];
    p.mix(&mut silence, 48000, 0.);
    assert!(silence.iter().all(|&s| s == 0.25));
    let mut out = [0.125; 5];
    p.mix(&mut out, 48000, 1.);
    assert_eq!(out, [0.125, 0.125, 0.875, 0.875, 0.125]);
}
