use audio::{
    SoundData,
    score::{Score, ScorePlayer},
};
fn player(bpm: u16) -> ScorePlayer {
    let mut score:Score=serde_json::from_str(r#"{"bpm":60,"beats_per_bar":2,"start":"a","sections":{
"a":{"bars":2,"layers":[{"sound":"a"}]},
"b":{"bars":1,"layers":[{"sound":"b"}]},
"link":{"bars":1,"layers":[{"sound":"link"}]}},
"cues":{"beat":{"section":"b"},"bar":{"section":"b","when":"bar","bridge":"link","stinger":"hit"},"end":{"section":"b","when":"end"}}}"#).unwrap();
    score.bpm = bpm;
    let bank = [("a", 0.1), ("b", 0.2), ("link", 0.3), ("hit", 0.5)]
        .into_iter()
        .map(|(name, x)| {
            (
                name.to_owned(),
                SoundData::from_mono(10, vec![x]).unwrap().into(),
            )
        })
        .collect();
    ScorePlayer::new(&score, &bank).unwrap()
}
#[test]
fn boundaries_inside_irregular_buffers() {
    for cue in ["beat", "bar", "end"] {
        let mut p = player(60);
        p.mix(&mut [0.; 6], 10, 1.);
        p.cue(cue);
        let mut out = [0.; 146];
        for chunk in out.chunks_mut(14) {
            p.mix(chunk, 10, 1.);
        }
        for (i, pair) in out.chunks_exact(2).enumerate() {
            let f = i + 3;
            let expected = match cue {
                "beat" if f >= 10 => 0.2,
                "bar" if f == 10 => 0.6,
                "bar" if (20..40).contains(&f) => 0.3,
                _ if f >= 40 => 0.2,
                _ => 0.1,
            };
            assert_eq!(pair, [expected; 2], "{cue} frame {f}");
        }
    }
}
#[test]
fn fractional_frames_do_not_accumulate() {
    let mut p = player(137);
    p.mix(&mut vec![0.; 12000], 10, 1.);
    p.cue("beat");
    let mut out = [0.; 12];
    p.mix(&mut out, 10, 1.);
    assert_eq!(out[..10], [0.1; 10]);
    assert_eq!(out[10], 0.2);
}
