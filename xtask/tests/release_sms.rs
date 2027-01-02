//! `cargo xtask release` registers the Sega Master System (`sms`) builder by name only.

use builders::{Builder, GameInfo};
use std::path::Path;
use xtask::platform_builders;

fn workspace_game(name: &str) -> GameInfo {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    GameInfo::load(root, name).unwrap()
}

#[test]
fn sms_is_registered_by_name_without_changing_default_platforms() {
    let all = platform_builders();
    let names = |selected: &[String]| -> Vec<String> {
        let chosen = all.choose(selected).unwrap();
        chosen.iter().map(|b| b.platform().to_string()).collect()
    };
    assert_eq!(names(&["sms".to_string()]), ["sms"]);
    assert!(!names(&[]).contains(&"sms".to_string()));
}

#[test]
fn emerald_run_prepares_cleanly_for_sega_master_system() {
    let game = workspace_game("emerald_run");
    let release = game.release(false).unwrap();
    let builder = build_sms::Sms::default();
    builder.prepare(&game, &release).unwrap();
    let settings = build_sms::Settings::of(&game).unwrap();
    assert_eq!(settings.title, "Emerald Run");
    assert_eq!(settings.region, build_sms::rom::SmsRegion::Export);
}
