//! A game whose sounds sit behind a feature of its own says so with `web_features`, since the browser build turns the
//! game's default features off.

use build_web::wrapper::write;
use builders::{GameInfo, conformance};

/// The wrapper's dependency on a game with `settings`, or why there is none.
fn dependency(name: &str, settings: &str) -> anyhow::Result<String> {
    let dir = std::env::temp_dir().join(format!("build-web-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let game = conformance::sample_game(&dir)?;
    std::fs::write(game.dir.join("coin_rush.json"), "{}")?;
    let manifest = game.dir.join("Cargo.toml");
    let text = std::fs::read_to_string(&manifest)?
        + "\n[features]\nwindow = []\naudio = []\nmusic = []\n\n[package.metadata.linterna]\n"
        + settings
        + "\n[dependencies]\nlinterna = { path = \"../linterna\" }\n";
    std::fs::write(&manifest, text)?;
    let game = GameInfo::load(&dir, "coin_rush")?;
    let web = dir.join("web/CoinRush");
    let written = write(&game, &web.join("rust"), &web.join("page"));
    let manifest = std::fs::read_to_string(web.join("rust/Cargo.toml"));
    let _ = std::fs::remove_dir_all(&dir);
    written?;
    let manifest = manifest?;
    let line = manifest.lines().find(|l| l.starts_with("coin_rush = "));
    Ok(line.unwrap_or_default().to_string())
}

#[test]
fn the_games_web_features_are_on_and_its_defaults_stay_off() {
    let line = dependency(
        "features",
        "web_features = [\"audio\", \"music\"]\nweb_sounds = \"sounds::sounds\"\n",
    );
    assert_eq!(
        line.unwrap(),
        "coin_rush = { path = \"../../../crates/coin_rush\", default-features = false, features = [\"audio\", \"music\"] }"
    );
}

#[test]
fn web_features_that_are_not_a_list_of_names_are_refused() {
    for (name, bad) in [
        ("features-text", "web_features = \"audio\"\n"),
        ("features-number", "web_features = [3]\n"),
        ("features-odd", "web_features = [\"a b\"]\n"),
    ] {
        let e = dependency(name, bad).unwrap_err().to_string();
        assert!(e.contains("web_features"), "{bad}: {e}");
    }
}
