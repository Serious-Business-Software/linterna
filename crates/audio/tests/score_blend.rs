use audio::{SoundData, score::ScorePlayer};
fn player(a: Vec<f32>, b: Vec<f32>) -> ScorePlayer {
    let score=serde_json::from_str(r#"{"bpm":120,"beats_per_bar":2,"start":"a","sections":{"a":{"bars":1,"layers":[{"sound":"a"}]},"b":{"bars":1,"layers":[{"sound":"b"}]},"c":{"bars":1,"layers":[{"sound":"c"}]}},"cues":{"go":{"section":"b"},"through":{"when":"bar","section":"a","bridge":"c"},"link":{"when":"end","section":"b","bridge":"c"}}}"#).unwrap();
    let bank = [("a", a), ("b", b), ("c", vec![0.5; 48000])]
        .into_iter()
        .map(|(k, v)| (k.into(), SoundData::from_mono(48000, v).unwrap().into()))
        .collect();
    ScorePlayer::new(&score, &bank).unwrap()
}
fn wave() -> Vec<f32> {
    (0..48000)
        .map(|i| (std::f64::consts::TAU * 250. * i as f64 / 48000.).cos() as f32 * 0.75)
        .collect()
}
#[test]
fn opposite_sines_join_without_a_click() {
    let a = wave();
    let max = a.windows(2).map(|w| (w[0] - w[1]).abs()).fold(0., f32::max);
    let mut p = player(a.clone(), a.iter().map(|x| -x).collect());
    p.cue("go");
    let mut out = vec![0.; 50000];
    for chunk in out.chunks_mut(94) {
        p.mix(chunk, 48000, 1.);
    }
    assert_eq!(out[47998], a[23999]);
    assert_eq!(out[48000], a[24000]);
    assert_eq!(out[48000 + 576], -a[288]);
    for i in 24000..24500 {
        assert!(
            (out[2 * i] - out[2 * i - 2]).abs() <= max + 1e-6,
            "frame {i}"
        );
    }
}
#[test]
fn both_bridge_edges_blend_and_new_audio_starts_on_time() {
    let mut p = player(
        vec![-0.5; 48000],
        (0..48000).map(|i| i as f32 / 48000.).collect(),
    );
    p.cue("link");
    let mut out = vec![0.; 194000];
    p.mix(&mut out, 48000, 1.);
    assert_eq!(out[96000], -0.5);
    assert!(out[96288].abs() < 1e-6);
    assert_eq!(out[96576], 0.5);
    assert_eq!(out[192000], 0.5);
    assert!((out[192576] - 288. / 48000.).abs() < 1e-7);
}
#[test]
fn blend_continues_across_callbacks() {
    let mut p = player(vec![0.5; 48000], vec![0.; 48000]);
    p.cue("go");
    p.mix(&mut vec![0.; 48020], 48000, 1.);
    let mut out = [0.; 2];
    p.mix(&mut out, 48000, 1.);
    assert!(out[0] > 0.4 && out[0] < 0.5);
}
