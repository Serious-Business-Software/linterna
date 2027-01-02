use audio::AudioConfig;
#[test]
fn validates_score() {
    let json = r#"{"sounds":{"a":"a.wav"},"score":{"bpm":120,"beats_per_bar":4,"start":"loop","sections":{"loop":{"bars":2,"layers":[{"sound":"a","gain":[0,1]}]}},"cues":{"win":{"section":"loop","when":"bar","bridge":"loop","stinger":"a"}}}}"#;
    let cfg = AudioConfig::from_json(json).unwrap();
    assert_eq!(cfg.score.as_ref().unwrap().bpm, 120);
    assert_eq!(
        AudioConfig::from_json(&serde_json::to_string(&cfg).unwrap()).unwrap(),
        cfg
    );
    for (from, to) in [
        ("120", "0"),
        (":4", ":0"),
        (":2", ":0"),
        ("0,1", "0,2"),
        ("a\"}", "bad\"}"),
        ("\"bar\"", "\"later\""),
        ("\"bridge\":\"loop\"", "\"bridge\":\"missing\""),
    ] {
        assert!(
            AudioConfig::from_json(&json.replace(from, to)).is_err(),
            "{from}"
        );
    }
}
