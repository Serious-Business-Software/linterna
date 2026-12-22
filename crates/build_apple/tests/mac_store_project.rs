//! A game that sells gets the `LinternaServices` framework in its Mac project, for the Mac App Store only: a direct
//! download cannot use StoreKit (HS-14b).

use build_apple::{Mac, Tools};
use builders::{Builder, GameInfo, conformance};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};

fn game(settings: &str) -> GameInfo {
    static CALLS: AtomicU32 = AtomicU32::new(0);
    let n = CALLS.fetch_add(1, Ordering::SeqCst);
    let dir: PathBuf = std::env::temp_dir().join(format!("mac-store-{}-{n}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let game = conformance::sample_game(&dir).unwrap();
    let manifest = game.dir.join("Cargo.toml");
    let mut text = std::fs::read_to_string(&manifest).unwrap();
    text += "\n[package.metadata.linterna]\n";
    text += settings;
    std::fs::write(&manifest, text).unwrap();
    GameInfo::load(&dir, "coin_rush").unwrap()
}

/// Prepares the Mac project with `true` standing in for `xcodegen`, and returns `project.yml`.
fn prepared(game: &GameInfo) -> String {
    let mac = Mac::with_tools(Tools {
        mac: true,
        xcodegen: "true".into(),
        ..Tools::default()
    });
    mac.prepare(game, &game.release(false).unwrap()).unwrap();
    std::fs::read_to_string(game.root.join("mac/CoinRush/project.yml")).unwrap()
}

fn swift(game: &GameInfo) -> PathBuf {
    game.root
        .join("mac/CoinRush/LinternaServices/LinternaServices.swift")
}

#[test]
fn an_app_store_game_that_sells_embeds_the_framework() {
    let game = game("services = [\"store\"]\n");
    let yml = prepared(&game);
    assert!(yml.contains("      - target: LinternaServices\n        embed: true\n"));
    assert!(yml.contains("  LinternaServices:\n    type: framework\n    platform: macOS\n"));
    assert!(yml.contains("    deploymentTarget: \"13.0\"\n    sources: [LinternaServices]\n"));
    let version = format!(
        "MARKETING_VERSION: \"{}\"",
        game.release(false).unwrap().version
    );
    assert_eq!(yml.matches(&version).count(), 2, "{yml}");
    assert!(swift(&game).is_file());
}

#[test]
fn a_direct_download_or_a_game_without_the_store_has_none() {
    for settings in [
        "services = [\"store\"]\nmac_distribution = \"direct\"\n",
        "",
    ] {
        let game = game(settings);
        let yml = prepared(&game);
        assert!(!yml.contains("LinternaServices"), "{yml}");
        assert!(yml.contains("    scheme: {}\n"));
        assert!(!swift(&game).exists());
    }
}
