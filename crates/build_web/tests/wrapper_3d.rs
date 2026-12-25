//! A game that draws in 3D gets the web player with the 3D renderer; a 2D game's wasm stays without it.

use build_web::wrapper::write;
use builders::{GameInfo, conformance};

/// The wrapper's dependency on the web player, for a game with `features` and `settings` that takes `linterna` with
/// `with`.
fn player(name: &str, features: &str, settings: &str, with: &str) -> anyhow::Result<String> {
    let dir = std::env::temp_dir().join(format!("build-web-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let game = conformance::sample_game(&dir)?;
    std::fs::write(game.dir.join("coin_rush.json"), "{}")?;
    let engine = dir.join("crates/linterna/Cargo.toml");
    let text = std::fs::read_to_string(&engine)?;
    let has = "\n[features]\naudio = []\nd3 = []\nskel3d = [\"d3\"]\n";
    std::fs::write(&engine, text + has)?;
    let manifest = game.dir.join("Cargo.toml");
    let text = std::fs::read_to_string(&manifest)?
        + &format!("\n[features]\n{features}\n[package.metadata.linterna]\n{settings}\n")
        + &format!(
            "[dependencies]\nlinterna = {{ path = \"../linterna\", features = [{with}] }}\n"
        );
    std::fs::write(&manifest, text)?;
    let game = GameInfo::load(&dir, "coin_rush")?;
    let web = dir.join("web/CoinRush");
    let written = write(&game, &web.join("rust"), &web.join("page"));
    let manifest = std::fs::read_to_string(web.join("rust/Cargo.toml"));
    let _ = std::fs::remove_dir_all(&dir);
    written?;
    let manifest = manifest?;
    let line = manifest.lines().find(|l| l.starts_with("web = "));
    Ok(line.unwrap_or_default().to_string())
}

const FLAT: &str = "web = { path = \"../../../crates/web\", default-features = false }";
const DEEP: &str =
    "web = { path = \"../../../crates/web\", default-features = false, features = [\"d3\"] }";

#[test]
fn a_game_that_takes_the_engine_with_3d_gets_the_3d_player() {
    for (name, with) in [("d3", "\"d3\""), ("skel3d", "\"audio\", \"skel3d\"")] {
        assert_eq!(player(name, "", "", with).unwrap(), DEEP, "{with}");
    }
}

#[test]
fn a_web_feature_of_the_game_that_turns_3d_on_counts() {
    let features = "deep = [\"linterna/d3\"]\n";
    let on = player("own-on", features, "web_features = [\"deep\"]\n", "");
    assert_eq!(on.unwrap(), DEEP);
    let off = player("own-off", features, "", "");
    assert_eq!(off.unwrap(), FLAT);
}

#[test]
fn a_2d_game_gets_the_player_without_3d() {
    assert_eq!(player("flat", "", "", "\"audio\"").unwrap(), FLAT);
}
