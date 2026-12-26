//! The release command covers the engine's seven platforms, and a new game comes with what its web build needs.

use builders::GameInfo;
use xtask::platform_builders;

#[test]
fn web_ios_mac_and_android_are_released_together_by_default() {
    let all = platform_builders();
    let names: Vec<&str> = all
        .choose(&[])
        .unwrap()
        .iter()
        .map(|b| b.platform())
        .collect();
    assert_eq!(
        names,
        [
            "web", "ios", "mac", "android", "linux", "windows", "playdate"
        ]
    );
}

#[test]
fn a_new_game_keeps_its_saves_in_the_browser_and_is_ready_to_number() {
    let dir = std::env::temp_dir().join(format!("xtask-release-new-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let repo = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    xtask::new_game::create(&repo, "coin_rush", Some(&dir)).unwrap();
    let game = GameInfo::load(&dir, "coin_rush").unwrap();
    assert_eq!(game.setting("web_player").unwrap(), "saves");
    let release = game.release(true).unwrap();
    assert_eq!((release.version.as_str(), release.build), ("0.1.0", 1));
    let _ = std::fs::remove_dir_all(&dir);
}
