//! `cargo xtask release` registers the Atari 2600 builder by name only so default multi-platform
//! releases stay unchanged while `--platform atari2600` builds `.a26` cartridges.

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
    assert_eq!(names(&["atari2600".to_string()]), ["atari2600"]);
    assert!(!names(&[]).contains(&"atari2600".to_string()));
}

#[test]
fn star_vault_fits_and_pong_does_not() {
    let builder = build_atari2600::Atari2600::default();
    let against = |name: &str| {
        let game = game(name);
        let release = game.release(false).unwrap();
        builder
            .prepare(&game, &release)
            .err()
            .map(|why| why.to_string())
    };
    assert_eq!(against("star_vault"), None);
    let pong = against("pong").unwrap();
    assert!(pong.contains("no_std"), "{pong}");
    let settings = build_atari2600::Settings::of(&game("star_vault")).unwrap();
    assert_eq!(settings.game_type, "StarVault");
    assert_eq!(settings.tv, "ntsc");
}
