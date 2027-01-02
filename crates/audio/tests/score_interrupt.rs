use audio::{Mixer, SoundData, score::ScorePlayer};
use std::sync::Arc;
fn setup() -> (Mixer, Arc<SoundData>) {
    let config=serde_json::from_str(r#"{"bpm":60,"beats_per_bar":1,"start":"a","sections":{
"a":{"bars":1,"layers":[{"sound":"a"},{"sound":"b"}]},
"b":{"bars":1,"layers":[{"sound":"b"}]},
"link":{"bars":1,"layers":[{"sound":"c"}]}},
"cues":{"go":{"section":"b","bridge":"link","stinger":"b"},"back":{"section":"a"},"skip":{"section":"b"}}}"#).unwrap();
    let bank: std::collections::BTreeMap<String, Arc<SoundData>> =
        [("a", 0.25), ("b", 0.125), ("c", 0.5)]
            .into_iter()
            .map(|(name, x)| {
                (
                    name.into(),
                    SoundData::from_mono(4, vec![x]).unwrap().into(),
                )
            })
            .collect();
    let mut m = Mixer::new(4);
    m.start_score(ScorePlayer::new(&config, &bank).unwrap());
    (m, bank["a"].clone())
}
#[test]
fn exit_cancels_queued_stinger_and_change() {
    let (mut m, _) = setup();
    m.score_event("go", None);
    m.render_stereo(&mut [0.; 6]);
    m.fade_music(1.);
    let mut out = [0.; 8];
    m.render_stereo(&mut out);
    assert_eq!(out[2], 0.375 * 0.75);
}
#[test]
fn stopping_a_stem_only_applies_to_this_play() {
    let (mut m, a) = setup();
    m.stop_sound(&a);
    m.score_event("skip", None);
    m.render_stereo(&mut [0.; 8]);
    m.score_event("back", None);
    let mut out = [0.; 10];
    m.render_stereo(&mut out);
    assert_eq!(out[8], 0.375);
}
#[test]
fn interrupting_a_bridge_supersedes_its_destination() {
    let (mut m, _) = setup();
    m.score_event("go", None);
    m.render_stereo(&mut [0.; 8]);
    m.score_event("back", None);
    let mut out = [0.; 20];
    m.render_stereo(&mut out);
    assert_eq!(out[2], 0.5);
    assert_eq!(out[8..], [0.375; 12]);
}
#[test]
fn interrupting_a_crossfade_never_jumps_to_full_volume() {
    let mut m = Mixer::new(4);
    let sound = Arc::new(SoundData::from_mono(4, vec![0.5]).unwrap());
    m.crossfade_music(sound.clone(), 1., 1.);
    m.render_stereo(&mut [0.; 2]);
    m.crossfade_music(sound, 1., 1.);
    let mut out = [0.; 2];
    m.render_stereo(&mut out);
    assert!(out[0] > 0. && out[0] <= 0.125);
}
