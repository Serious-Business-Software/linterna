//! `cargo xtask release` has the Super NES builder, for the games that ask for it by name.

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
    assert_eq!(names(&["snes".to_string()]), ["snes"]);
    assert!(!names(&[]).contains(&"snes".to_string()));
}

#[test]
fn star_knight_fits_and_pong_does_not() {
    let builder = build_snes::Snes::default();
    let against = |name: &str| {
        let game = game(name);
        let release = game.release(true).unwrap();
        builder
            .prepare(&game, &release)
            .err()
            .map(|why| why.to_string())
    };
    assert_eq!(against("star_knight"), None);
    let pong = against("pong").unwrap();
    assert!(
        pong.starts_with("pong needs the standard library"),
        "{pong}"
    );
    let settings = build_snes::Settings::of(&game("star_knight")).unwrap();
    assert_eq!(settings.title, "STAR KNIGHT");
}
