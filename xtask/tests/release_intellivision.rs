//! `cargo xtask release` registers the Mattel Intellivision builder by name only, without changing default platforms.

use builders::{Builder, GameInfo};
use std::path::Path;
use xtask::platform_builders;

fn game(name: &str) -> GameInfo {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    GameInfo::load(root, name).unwrap()
}

#[test]
fn it_is_there_by_name_only() {
    let all = platform_builders();
    let names = |names: &[String]| -> Vec<String> {
        let chosen = all.choose(names).unwrap();
        chosen.iter().map(|b| b.platform().to_string()).collect()
    };
    assert_eq!(names(&["intellivision".to_string()]), ["intellivision"]);
    assert!(!names(&[]).contains(&"intellivision".to_string()));
}

#[test]
fn astro_disc_fits_and_pong_does_not() {
    let builder = build_intellivision::Intellivision::default();
    let against = |name: &str| {
        let game = game(name);
        let release = game.release(false).unwrap();
        builder
            .prepare(&game, &release)
            .err()
            .map(|why| why.to_string())
    };
    assert_eq!(against("astro_disc"), None);
    let pong = against("pong").unwrap();
    assert!(
        pong.contains("needs the standard library"),
        "unexpected pong diagnostic: {pong}"
    );
    let settings = build_intellivision::Settings::of(&game("astro_disc")).unwrap();
    assert_eq!(settings.title, "ASTRO DISC");
    assert_eq!(settings.year, 2026);
}
