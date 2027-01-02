//! `cargo xtask release --platform gameboy` registers the Game Boy builder by name only.

use builders::{Builder, GameInfo};
use std::path::Path;
use xtask::platform_builders;

fn game(name: &str) -> GameInfo {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    GameInfo::load(root, name).unwrap()
}

#[test]
fn gameboy_is_registered_by_name_without_altering_default_release_platforms() {
    let all = platform_builders();
    let names = |selected: &[String]| -> Vec<String> {
        let chosen = all.choose(selected).unwrap();
        chosen.iter().map(|b| b.platform().to_string()).collect()
    };
    assert_eq!(names(&["gameboy".to_string()]), ["gameboy"]);
    assert!(!names(&[]).contains(&"gameboy".to_string()));
}

#[test]
fn pocket_coin_prepares_for_gameboy_and_settings_parse_cleanly() {
    let builder = build_gameboy::Gameboy;
    let info = game("pocket_coin");
    let release = info.release(false).unwrap();
    builder.prepare(&info, &release).unwrap();
    let settings = build_gameboy::Settings::of(&info).unwrap();
    assert_eq!(settings.title, "POCKET COIN");
    assert_eq!(settings.game_type, "PocketCoin");
}
