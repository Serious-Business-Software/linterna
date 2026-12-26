//! A game with leaderboards gets Game Center in its Mac project (GS-15), for the Mac App Store only, with the
//! connections Apple asks a sandboxed game to allow. A game without it keeps the project and entitlements it had.

use build_apple::{Mac, Tools};
use builders::{Builder, GameInfo, conformance};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};

fn game(settings: &str) -> GameInfo {
    static CALLS: AtomicU32 = AtomicU32::new(0);
    let n = CALLS.fetch_add(1, Ordering::SeqCst);
    let dir: PathBuf =
        std::env::temp_dir().join(format!("mac-game-center-{}-{n}", std::process::id()));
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

fn entitlements(game: &GameInfo) -> PathBuf {
    game.root.join("mac/CoinRush/Config/CoinRush.entitlements")
}

#[test]
fn an_app_store_game_with_leaderboards_has_the_class_and_the_entitlements() {
    let game = game(
        "services = [\"social\"]\ngame_center = { friends = \"Shows how your friends did.\" }\n",
    );
    let yml = prepared(&game);
    assert!(yml.contains("      - target: LinternaServices\n        embed: true\n"));
    assert!(yml.contains(
        "        NSHighResolutionCapable: true\n        NSGKFriendListUsageDescription: \"Shows how your friends did.\"\n"
    ));
    let folder = game.root.join("mac/CoinRush/LinternaServices");
    assert!(folder.join("LinternaGameCenter.swift").is_file());
    assert!(!folder.join("LinternaServices.swift").exists());
    let rights = std::fs::read_to_string(entitlements(&game)).unwrap();
    for key in [
        "com.apple.security.app-sandbox",
        "com.apple.security.network.server",
        "com.apple.developer.game-center",
    ] {
        assert!(rights.contains(&format!("<key>{key}</key>")), "{rights}");
    }
}

#[test]
fn a_direct_download_or_a_game_without_leaderboards_has_none() {
    for settings in [
        "services = [\"social\"]\nmac_distribution = \"direct\"\n",
        "",
    ] {
        let game = game(settings);
        let yml = prepared(&game);
        assert!(
            !yml.contains("LinternaServices") && !yml.contains("FRIENDS"),
            "{yml}"
        );
        let rights = std::fs::read_to_string(entitlements(&game)).unwrap();
        assert!(!rights.contains("game-center") && !rights.contains("network.server"));
    }
}
