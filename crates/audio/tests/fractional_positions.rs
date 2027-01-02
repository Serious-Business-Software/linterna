use audio::{SoundData, score::ScorePlayer};
fn render(frames: usize, bpm: u16, width: usize, len: usize) -> Vec<f32> {
    let cfg=serde_json::from_str(&format!(r#"{{"bpm":{bpm},"beats_per_bar":1,"start":"a","sections":{{"a":{{"bars":1,"layers":[{{"sound":"x"}},{{"sound":"x"}},{{"sound":"x"}},{{"sound":"x"}}]}}}}}}"#)).unwrap();
    let samples = (0..frames)
        .flat_map(|i| if i % 2 == 0 { [0.125, 0.] } else { [0., 0.125] })
        .collect();
    let mut p = ScorePlayer::new(
        &cfg,
        &[(
            "x".into(),
            SoundData {
                sample_rate: 24000,
                channels: 2,
                samples,
            }
            .into(),
        )]
        .into(),
    )
    .unwrap();
    let mut out = vec![0.; 2 * len];
    for block in out.chunks_mut(width) {
        p.mix(block, 48000, 1.);
    }
    out
}
#[test]
fn exact_half_speed_keeps_source_frames_and_midpoints() {
    for (i, pair) in render(19200, 75, 254, 76801).chunks_exact(2).enumerate() {
        assert_eq!(
            pair,
            match i % 4 {
                0 => [0.5, 0.],
                2 => [0., 0.5],
                _ => [0.25, 0.25],
            },
            "frame {i}"
        );
    }
}
#[test]
fn fractional_matches_linear_reference_including_wrap() {
    let out = render(18021, 137, 514, 96000);
    assert_eq!(out, render(18021, 137, 8192, 96000));
    for (i, pair) in out.chunks_exact(2).enumerate() {
        let phase = (i as u64 * 137 % 2880000) * 18021;
        let a = phase / 2880000;
        let frac = (phase % 2880000) as f32 / 2880000.;
        let x = if a.is_multiple_of(2) { 0.5 } else { 0. };
        let y = if a == 18020 { 0.5 } else { 0.5 - x };
        let want = x + (y - x) * frac;
        assert!((pair[0] - want).abs() < 1e-7 && (pair[1] - (0.5 - want)).abs() < 1e-7);
    }
}
