//! The config files the agent registry loads match each game's `Default` config (F-80).

#[test]
fn dodge_json_matches_the_default() {
    let file: samples::dodge::DodgeConfig =
        serde_json::from_str(include_str!("../dodge.json")).unwrap();
    let default = samples::dodge::DodgeConfig::default();
    assert_eq!(
        serde_json::to_value(file).unwrap(),
        serde_json::to_value(default).unwrap()
    );
}

#[test]
fn platformer_json_matches_the_default() {
    let file: samples::platformer::PlatformerConfig =
        serde_json::from_str(include_str!("../platformer.json")).unwrap();
    let default = samples::platformer::PlatformerConfig::default();
    assert_eq!(
        serde_json::to_value(file).unwrap(),
        serde_json::to_value(default).unwrap()
    );
}
