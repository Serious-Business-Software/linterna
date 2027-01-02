//! TDD tests for `build_snes::Snes` builder conformance, settings parsing, and `#![no_std]` fit diagnostics.

use build_snes::{Region, Settings, Snes};
use builders::{Builder, GameInfo, conformance};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

static NEXT_DIR: AtomicU32 = AtomicU32::new(0);

fn temp_folder(tag: &str) -> PathBuf {
    let n = NEXT_DIR.fetch_add(1, Ordering::SeqCst);
    let pid = std::process::id();
    let dir = std::env::temp_dir().join(format!("build-snes-{tag}-{pid}-{n}"));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::canonicalize(&dir).unwrap()
}

fn workspace_game(name: &str) -> GameInfo {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .parent()
        .unwrap();
    GameInfo::load(root, name).unwrap()
}

#[test]
fn snes_builder_passes_builders_conformance_contract() {
    let dir = temp_folder("conformance");
    let sample = conformance::sample_game(&dir).unwrap();
    let builder = Snes::default();
    assert_eq!(builder.platform(), "snes");
    conformance::check(&builder, &sample).unwrap();
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn settings_parse_defaults_custom_metadata_and_reject_invalid_values() {
    let dir = temp_folder("settings");
    let sample = conformance::sample_game(&dir).unwrap();
    let defaults = Settings::of(&sample).unwrap();
    assert_eq!(defaults.title_bytes(), *b"COIN RUSH            ");
    assert_eq!(defaults.region, Region::NorthAmerica);
    assert_eq!(defaults.game_type, "CoinRush");
    assert!(defaults.features.is_empty());

    let manifest = dir.join("crates/coin_rush/Cargo.toml");
    let base = std::fs::read_to_string(&manifest).unwrap();
    let custom = format!(
        "{base}\n[package.metadata.linterna]\nsnes_title = \"SUPER COIN\"\nsnes_region = \"jp\"\nsnes_game = \"play::HeroGame\"\nsnes_features = [\"arcade\"]\n"
    );
    std::fs::write(&manifest, custom).unwrap();
    let loaded = GameInfo::load(&dir, "coin_rush").unwrap();
    let parsed = Settings::of(&loaded).unwrap();
    assert_eq!(parsed.title_bytes(), *b"SUPER COIN           ");
    assert_eq!(parsed.region, Region::Japan);
    assert_eq!(parsed.region.country_code(), 0x00);
    assert_eq!(parsed.game_type, "play::HeroGame");
    assert_eq!(parsed.features, vec![String::from("arcade")]);

    // Too-long (> 21 chars) title or unknown region is rejected with a clear message.
    let bad_title = format!(
        "{base}\n[package.metadata.linterna]\nsnes_title = \"THIS TITLE IS LONGER THAN TWENTY ONE\"\n"
    );
    std::fs::write(&manifest, bad_title).unwrap();
    let err = Settings::of(&GameInfo::load(&dir, "coin_rush").unwrap())
        .unwrap_err()
        .to_string();
    assert!(err.contains("snes_title"), "{err}");

    let bad_region = format!("{base}\n[package.metadata.linterna]\nsnes_region = \"mars\"\n");
    std::fs::write(&manifest, bad_region).unwrap();
    let err = Settings::of(&GameInfo::load(&dir, "coin_rush").unwrap())
        .unwrap_err()
        .to_string();
    assert!(err.contains("snes_region"), "{err}");

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn sounds_and_memory_are_settings_that_are_checked() {
    let dir = temp_folder("sounds-and-memory");
    let sample = conformance::sample_game(&dir).unwrap();
    let manifest = sample.dir.join("Cargo.toml");
    let base = std::fs::read_to_string(&manifest).unwrap();
    let settings = |lines: &str| {
        let text = format!("{base}\n[package.metadata.linterna]\n{lines}\n");
        std::fs::write(&manifest, text).unwrap();
        Settings::of(&GameInfo::load(&dir, "coin_rush").unwrap())
    };
    let plain = settings("").unwrap();
    assert_eq!((plain.sounds, plain.memory), (None, 64 * 1024));
    let both = settings("snes_sounds = \"audio::sounds\"\nsnes_memory = 120").unwrap();
    assert_eq!(both.sounds.as_deref(), Some("audio::sounds"));
    assert_eq!(both.memory, 120 * 1024);
    for (line, key) in [
        ("snes_sounds = \"sounds()\"", "snes_sounds"),
        ("snes_memory = 128", "snes_memory"),
        ("snes_memory = \"64\"", "snes_memory"),
    ] {
        let why = settings(line).unwrap_err().to_string();
        assert!(why.contains(key), "{line}: {why}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn fit_check_accepts_no_std_star_knight_and_flags_std_pong() {
    let builder = Snes::default();

    let star = workspace_game("star_knight");
    let star_rel = star.release(false).unwrap();
    builder.prepare(&star, &star_rel).unwrap();

    let pong = workspace_game("pong");
    let pong_rel = pong.release(false).unwrap();
    let err = builder.prepare(&pong, &pong_rel).unwrap_err().to_string();
    assert!(
        err.contains("needs the standard library"),
        "expected std diagnostic for pong, got: {err}"
    );
}
