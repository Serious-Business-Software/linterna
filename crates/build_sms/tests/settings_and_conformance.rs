//! `[package.metadata.linterna]` settings and `builders::conformance::check` tests for `build_sms`.

use build_sms::rom::SmsRegion;
use build_sms::{Settings, Sms, Tools};
use builders::{Builder, GameInfo, Need};
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};

fn temp_dir(tag: &str) -> PathBuf {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let n = NEXT.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!(
        "linterna-build-sms-{tag}-{}-{n}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn sms_builder_passes_platform_builders_conformance_kit() {
    let dir = temp_dir("conformance");
    let game = builders::conformance::sample_game(&dir).unwrap();
    let builder = Sms::default();
    assert_eq!(builder.platform(), "sms");
    builders::conformance::check(&builder, &game).unwrap();
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn settings_parse_defaults_overrides_and_reject_invalid_metadata() {
    let dir = temp_dir("settings");
    let game = builders::conformance::sample_game(&dir).unwrap();
    let defaults = Settings::of(&game).unwrap();
    assert_eq!(defaults.title, "Coin Rush");
    assert_eq!(defaults.region, SmsRegion::Export);
    assert_eq!(defaults.game_type, "CoinRush");
    assert!(defaults.features.is_empty());

    let manifest = dir.join("crates/coin_rush/Cargo.toml");
    let base = fs::read_to_string(&manifest).unwrap();
    fs::write(
        &manifest,
        format!(
            "{base}\n[package.metadata.linterna]\nsms_title = \"Alex Run\"\nsms_region = \"japan\"\nsms_game = \"modes::Arcade\"\nsms_features = [\"pal\"]\n"
        ),
    )
    .unwrap();
    let custom = Settings::of(&GameInfo::load(&dir, "coin_rush").unwrap()).unwrap();
    assert_eq!(custom.title, "Alex Run");
    assert_eq!(custom.region, SmsRegion::Japan);
    assert_eq!(custom.game_type, "modes::Arcade");
    assert_eq!(custom.features, vec!["pal".to_string()]);

    // Invalid region is reported both by Settings::of and as a Need without modifying files.
    fs::write(
        &manifest,
        format!("{base}\n[package.metadata.linterna]\nsms_region = \"mars\"\n"),
    )
    .unwrap();
    let bad_game = GameInfo::load(&dir, "coin_rush").unwrap();
    assert!(Settings::of(&bad_game).is_err());
    let release = bad_game.release(false).unwrap();
    let needs = Sms::default().needs(&bad_game, &release);
    assert!(needs.iter().any(|n| n.what.contains("sms_region")));

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn missing_wasm_target_is_reported_by_needs() {
    let dir = temp_dir("missing-target");
    let game = builders::conformance::sample_game(&dir).unwrap();
    let release = game.release(false).unwrap();
    let builder = Sms::with_tools(Tools {
        check_target: |_| {
            Some(Need::new(
                "The Rust target wasm32-unknown-unknown",
                "Run `rustup target add wasm32-unknown-unknown`.",
            ))
        },
    });
    let needs = builder.needs(&game, &release);
    assert_eq!(needs.len(), 1);
    assert!(needs[0].what.contains("wasm32-unknown-unknown"));
    let _ = fs::remove_dir_all(&dir);
}
