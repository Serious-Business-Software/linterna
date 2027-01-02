use audio::{SoundData, score::ScorePlayer};
fn score() -> ScorePlayer {
    let config=serde_json::from_str(r#"{"bpm":60,"beats_per_bar":1,"start":"a","sections":{"a":{"bars":1,"layers":[{"sound":"silent"}]},"b":{"bars":1,"layers":[{"sound":"tone"}]}},"cues":{"switch":{"section":"b"},"hit":{"stinger":"tone"}}}"#).unwrap();
    let bank = [
        (
            "silent".into(),
            SoundData::from_mono(1, vec![0.]).unwrap().into(),
        ),
        (
            "tone".into(),
            SoundData::from_mono(1, vec![0.5]).unwrap().into(),
        ),
    ]
    .into();
    ScorePlayer::new(&config, &bank).unwrap()
}
#[test]
fn round_trip_device_rate_keeps_downbeat() {
    let mut p = score();
    p.cue("switch");
    p.mix(&mut [0.; 2], 44100, 1.);
    p.mix(&mut vec![0.; 48000], 48000, 1.);
    p.mix(&mut vec![0.; 44098], 44100, 1.);
    let mut out = [0.; 2];
    p.mix(&mut out, 44100, 1.);
    assert_eq!(out, [0.5; 2]);
}
#[test]
fn resampling_does_not_extend_stinger() {
    let mut p = score();
    p.cue("hit");
    let mut out = [0.; 42];
    p.mix(&mut out, 10, 1.);
    assert_eq!(out[20..40], [0.5; 20]);
    assert_eq!(out[40..], [0.; 2]);
}
